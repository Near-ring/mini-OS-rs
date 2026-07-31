use core::ptr::{read_volatile, write_volatile};

/// A mapped memory-mapped I/O register block.
#[derive(Clone, Copy)]
pub struct Mmio {
    base: *mut u8,
}

impl Mmio {
    /// Creates an MMIO accessor for an address already mapped by the page tables.
    ///
    /// # Safety
    ///
    /// `base` must refer to a valid mapped device register block for the
    /// lifetime of the accessor.
    pub const unsafe fn new(base: usize) -> Self {
        Self {
            base: base as *mut u8,
        }
    }

    /// Reads a 32-bit device register.
    ///
    /// # Safety
    ///
    /// `offset` must identify an aligned readable register in this MMIO block.
    pub unsafe fn read_u32(self, offset: usize) -> u32 {
        unsafe { read_volatile(self.base.add(offset) as *const u32) }
    }

    /// Reads a 64-bit device register.
    ///
    /// # Safety
    ///
    /// `offset` must identify an aligned readable register in this MMIO block.
    pub unsafe fn read_u64(self, offset: usize) -> u64 {
        unsafe { read_volatile(self.base.add(offset) as *const u64) }
    }

    /// Writes a 32-bit device register.
    ///
    /// # Safety
    ///
    /// `offset` must identify an aligned writable register in this MMIO block.
    pub unsafe fn write_u32(self, offset: usize, value: u32) {
        unsafe { write_volatile(self.base.add(offset) as *mut u32, value) };
    }

    /// Writes a 64-bit device register.
    ///
    /// # Safety
    ///
    /// `offset` must identify an aligned writable register in this MMIO block.
    pub unsafe fn write_u64(self, offset: usize, value: u64) {
        unsafe { write_volatile(self.base.add(offset) as *mut u64, value) };
    }
}
