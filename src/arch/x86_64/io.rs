use core::arch::asm;

/// Reads a 32-bit value from an x86 I/O port.
///
/// # Safety
///
/// The caller must ensure the port is valid and that reading it has no
/// unintended hardware side effects.
pub unsafe fn read_u32(port: u16) -> u32 {
    let value: u32;
    unsafe {
        asm!(
            "in eax, dx",
            in("dx") port,
            out("eax") value,
            options(nomem, nostack, preserves_flags)
        );
    }
    value
}

/// Writes a 32-bit value to an x86 I/O port.
///
/// # Safety
///
/// The caller must ensure the port is valid and that writing it cannot corrupt
/// device or platform state.
pub unsafe fn write_u32(port: u16, value: u32) {
    unsafe {
        asm!(
            "out dx, eax",
            in("dx") port,
            in("eax") value,
            options(nomem, nostack, preserves_flags)
        );
    }
}
