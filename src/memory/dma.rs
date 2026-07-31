use core::ptr::write_bytes;

pub const PAGE_SIZE: usize = 4096;

/// A page-aligned DMA buffer in the kernel's identity-mapped low memory.
#[repr(C, align(4096))]
pub struct DmaPage([u8; PAGE_SIZE]);

impl DmaPage {
    pub const fn new() -> Self {
        Self([0; PAGE_SIZE])
    }
}

/// Returns the current identity-mapped physical address of a kernel object.
pub fn physical_address<T>(pointer: *const T) -> u64 {
    let address = pointer as u64;
    debug_assert!(address < (1u64 << 32));
    address
}

/// Clears one DMA page before handing it to a device.
///
/// # Safety
///
/// `page` must be a valid, exclusive pointer to a `DmaPage`.
pub unsafe fn clear_page(page: *mut DmaPage) {
    unsafe { write_bytes(page, 0, 1) };
}
