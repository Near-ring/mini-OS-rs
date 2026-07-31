unsafe extern "C" {
    static mut __bss_start: u8;
    static mut __bss_end: u8;
}

/// Clears the zero-initialized data section omitted from the flat kernel image.
///
/// # Safety
///
/// This must run exactly once, before any mutable BSS-backed state is used.
pub unsafe fn initialize() {
    let start = core::ptr::addr_of_mut!(__bss_start);
    let end = core::ptr::addr_of_mut!(__bss_end);
    let length = unsafe { end.offset_from(start) as usize };
    unsafe { core::ptr::write_bytes(start, 0, length) };
}
