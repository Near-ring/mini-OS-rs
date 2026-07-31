#![no_std]
#![no_main]

use core::panic::PanicInfo;

mod arch;
mod drivers;
mod memory;

#[macro_export]
macro_rules! printk {
    ($($arg:tt)*) => {{
        $crate::drivers::console::print(core::format_args!($($arg)*))
    }};
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    unsafe { memory::bss::initialize() };
    drivers::console::clear();
    printk!("Hello, Bare-Metal World! TC\n");
    printk!("printk supports formatted values: {}\n", 64);

    match drivers::nvme::Controller::initialize() {
        Ok(mut controller) => {
            let mut sector = [0; 512];
            match controller.read_sector(0, &mut sector) {
                Ok(()) => printk!("NVMe namespace 1 is ready; LBA 0 read successfully.\n"),
                Err(error) => printk!("NVMe read failed: {:?}\n", error),
            }
        }
        Err(error) => printk!("NVMe controller unavailable: {:?}\n", error),
    }

    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
