use core::{
    fmt::{self, Write},
    ptr::{read_volatile, write_volatile},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const VGA_BUFFER: *mut u8 = 0xb8000 as *mut u8;
const SCREEN_WIDTH: usize = 80;
const SCREEN_HEIGHT: usize = 25;
const SCREEN_CELLS: usize = SCREEN_WIDTH * SCREEN_HEIGHT;
const DEFAULT_COLOR: u8 = 0x0f;

static CONSOLE_LOCK: AtomicBool = AtomicBool::new(false);
static CURSOR: AtomicUsize = AtomicUsize::new(0);

pub fn clear() {
    with_console(|console| console.clear());
}

pub fn print(args: fmt::Arguments<'_>) {
    with_console(|console| {
        // Writing to the VGA buffer cannot fail, so formatting errors are impossible here.
        let _ = console.write_fmt(args);
    });
}

fn with_console(f: impl FnOnce(&mut Console)) {
    while CONSOLE_LOCK
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }

    let position = CURSOR.load(Ordering::Relaxed);
    let mut console = if position == SCREEN_CELLS {
        // Preserve the virtual column just beyond the bottom-right cell so the
        // next byte scrolls rather than writing past the VGA buffer.
        Console {
            column: SCREEN_WIDTH,
            row: SCREEN_HEIGHT - 1,
        }
    } else {
        Console {
            column: position % SCREEN_WIDTH,
            row: position / SCREEN_WIDTH,
        }
    };
    f(&mut console);
    CURSOR.store(
        console.row * SCREEN_WIDTH + console.column,
        Ordering::Relaxed,
    );

    CONSOLE_LOCK.store(false, Ordering::Release);
}

struct Console {
    column: usize,
    row: usize,
}

impl Console {
    fn clear(&mut self) {
        for cell in 0..SCREEN_CELLS {
            self.write_cell(cell, b' ', DEFAULT_COLOR);
        }
        self.column = 0;
        self.row = 0;
    }

    fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n' => self.new_line(),
            byte if byte.is_ascii_graphic() || byte == b' ' => {
                if self.column == SCREEN_WIDTH {
                    self.new_line();
                }
                self.write_cell(self.row * SCREEN_WIDTH + self.column, byte, DEFAULT_COLOR);
                self.column += 1;
            }
            _ => self.write_byte(0xfe),
        }
    }

    fn new_line(&mut self) {
        self.column = 0;
        self.row += 1;
        if self.row == SCREEN_HEIGHT {
            self.scroll();
            self.row = SCREEN_HEIGHT - 1;
        }
    }

    fn scroll(&mut self) {
        for row in 1..SCREEN_HEIGHT {
            for column in 0..SCREEN_WIDTH {
                let source = row * SCREEN_WIDTH + column;
                let destination = (row - 1) * SCREEN_WIDTH + column;
                let (character, color) = unsafe {
                    (
                        read_volatile(VGA_BUFFER.add(source * 2)),
                        read_volatile(VGA_BUFFER.add(source * 2 + 1)),
                    )
                };
                self.write_cell(destination, character, color);
            }
        }

        for column in 0..SCREEN_WIDTH {
            self.write_cell(
                (SCREEN_HEIGHT - 1) * SCREEN_WIDTH + column,
                b' ',
                DEFAULT_COLOR,
            );
        }
    }

    fn write_cell(&self, cell: usize, character: u8, color: u8) {
        unsafe {
            write_volatile(VGA_BUFFER.add(cell * 2), character);
            write_volatile(VGA_BUFFER.add(cell * 2 + 1), color);
        }
    }
}

impl Write for Console {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.write_byte(byte);
        }
        Ok(())
    }
}
