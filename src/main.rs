#![no_std]
#![no_main]

use core::panic::PanicInfo;

mod console;

#[macro_export]
macro_rules! printk {
    ($($arg:tt)*) => {
        $crate::console::print(core::format_args!($($arg)*));
    };
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    console::clear();
    printk!("Hello, Bare-Metal World! TC\n");
    printk!("printk supports formatted values: {}\n", 64);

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
