# Rust kernel with a NASM BIOS bootloader

This project builds a bootable x86_64 disk image for QEMU:

1. `boot.asm` is a 512-byte NASM BIOS boot sector.
2. The boot sector reads the Rust kernel from the disk sectors after itself.
3. It enters 64-bit long mode and jumps to the kernel's `_start` at `0x10000`.
4. `src/main.rs` is the Rust kernel. Its `printk!` macro writes formatted
   messages to the VGA text buffer.

## Requirements

On Debian/Ubuntu:

```sh
sudo apt install nasm qemu-system-x86 binutils
```

The included `rust-toolchain.toml` selects nightly Rust with the
`x86_64-unknown-none` target.

## Build and run

```sh
make run
```

A QEMU graphics window should display the kernel's `printk!` messages. Close
the window to stop the virtual machine.

To build without launching QEMU:

```sh
make build
```

This produces `os.img`. Start it manually with:

```sh
qemu-system-x86_64 -drive if=floppy,format=raw,file=os.img
```

## Console output

Use `printk!` for kernel messages. It accepts the same formatting arguments as
Rust's `format_args!` and handles newlines plus scrolling on the 80×25 VGA text
console:

```rust
printk!("kernel loaded at {:#x}\\n", 0x10000);
```

## Current stage-1 limit

The loader reads one BIOS track: at most 17 kernel sectors (8,704 bytes),
which is sufficient for this small release-mode kernel. A larger kernel needs
a stage-2 loader or BIOS LBA reads.
