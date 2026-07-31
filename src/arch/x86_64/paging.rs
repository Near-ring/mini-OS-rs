use core::{arch::asm, ptr::write_volatile};

use crate::memory::dma::{PAGE_SIZE, physical_address};

const LARGE_PAGE_SIZE: usize = 2 * 1024 * 1024;
const PAGE_PRESENT_WRITABLE: u64 = 0x003;
const PAGE_UNCACHED: u64 = 0x01b;
const BOOT_PAGE_DIRECTORY_BASE: usize = 0x3000;

#[repr(C, align(4096))]
struct PageTable([u64; 512]);

static mut MMIO_PAGE_TABLES: [PageTable; 2] = [PageTable([0; 512]), PageTable([0; 512])];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MapError {
    AddressOutOfRange,
    RangeTooLarge,
}

/// Replaces the bootloader's 2 MiB identity pages covering an MMIO range with
/// 4 KiB pages, marking just that range uncached.
///
/// The bootloader installs four contiguous page directories at physical
/// `0x3000`, identity-mapping the first 4 GiB. This mapper intentionally uses
/// that early-boot layout until a general virtual-memory manager exists.
///
/// # Safety
///
/// This must execute before concurrent page-table users exist. `address..len`
/// must identify a physical MMIO range below 4 GiB.
pub unsafe fn map_mmio_uncached(address: u64, length: usize) -> Result<(), MapError> {
    if address >= (1u64 << 32) || length == 0 {
        return Err(MapError::AddressOutOfRange);
    }
    let address = address as usize;
    let end_address = address
        .checked_add(length - 1)
        .ok_or(MapError::AddressOutOfRange)?;
    if end_address >= (1usize << 32) {
        return Err(MapError::AddressOutOfRange);
    }

    let first_region = address & !(LARGE_PAGE_SIZE - 1);
    let last_region = end_address & !(LARGE_PAGE_SIZE - 1);
    if last_region - first_region > LARGE_PAGE_SIZE {
        return Err(MapError::RangeTooLarge);
    }

    unsafe {
        for (table_index, region) in [first_region, last_region].into_iter().enumerate() {
            if table_index == 1 && region == first_region {
                continue;
            }

            let table = core::ptr::addr_of_mut!(MMIO_PAGE_TABLES[table_index]) as *mut u64;
            for index in 0..512 {
                write_volatile(
                    table.add(index),
                    (region + index * PAGE_SIZE) as u64 | PAGE_PRESENT_WRITABLE,
                );
            }

            let first_page = address.max(region) & !(PAGE_SIZE - 1);
            let region_end = end_address.saturating_add(1).min(region + LARGE_PAGE_SIZE);
            for page in (first_page..region_end).step_by(PAGE_SIZE) {
                write_volatile(
                    table.add((page - region) / PAGE_SIZE),
                    page as u64 | PAGE_UNCACHED,
                );
            }

            let directory_entry = BOOT_PAGE_DIRECTORY_BASE + (region >> 21) * 8;
            write_volatile(
                directory_entry as *mut u64,
                physical_address(table as *const u8) | PAGE_PRESENT_WRITABLE,
            );
        }

        flush_translation_cache();
    }
    Ok(())
}

unsafe fn flush_translation_cache() {
    let cr3: u64;
    unsafe {
        asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags));
        asm!("mov cr3, {}", in(reg) cr3, options(nostack, preserves_flags));
    }
}
