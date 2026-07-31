# Rust kernel with a NASM BIOS bootloader

This project builds a bootable x86_64 disk image for QEMU:

1. `boot.asm` is a 512-byte NASM BIOS boot sector.
2. The boot sector reads the Rust kernel from the disk sectors after itself.
3. It enters 64-bit long mode and jumps to the linker-resolved kernel `_start`.
   The kernel image itself is loaded at `0x10000`.
4. `src/main.rs` is the Rust ABI entry point. Its `printk!` macro writes
   formatted messages to the VGA text buffer.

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

## Source layout

The kernel is organized around ownership boundaries so hardware-specific code
can evolve without leaking into kernel policy:

```text
src/main.rs             ABI entry point and startup orchestration
src/arch/x86_64/        CPU, I/O port, MMIO, and early paging primitives
src/memory/             BSS initialization and early DMA buffer helpers
src/drivers/            VGA console, PCI discovery, and device drivers
src/drivers/nvme/       NVMe protocol command/completion layouts
```

`main` coordinates initialization only. Device drivers depend on `arch` and
`memory`, while `arch` does not depend on drivers. This keeps future work such
as interrupts, allocators, block devices, or filesystems from coupling to the
boot path.

## Console output

Use `printk!` for kernel messages. It accepts the same formatting arguments as
Rust's `format_args!` and handles newlines plus scrolling on the 80×25 VGA text
console:

```rust
printk!("kernel loaded at {:#x}\\n", 0x10000);
```

## NVMe support

The boot sector uses the BIOS Enhanced Disk Drive (EDD) LBA interface for
hard-disk boot drives. Firmware that exposes an NVMe SSD as an EDD boot drive
can therefore load this kernel directly. The existing floppy workflow remains
available through its legacy single-track CHS fallback.

The kernel also includes an allocation-free, polling NVMe driver in
`src/drivers/nvme.rs`. It discovers PCI NVM Express controllers, enables memory and
bus-master access, maps the controller MMIO pages uncached, initializes admin
and I/O queues, identifies namespace 1, and reads one 512-byte logical block
at a time.

Test the native NVMe driver in QEMU with:

```sh
make run-nvme
```

This boots `os.img` as a floppy and attaches a separate 64 MiB `nvme.img` as
QEMU's NVMe namespace 1. It is the recommended bring-up command because the
kernel always starts, independently of firmware NVMe boot support. A successful
run reports that LBA 0 was read.

To test the BIOS EDD path that boots the image from the NVMe device itself,
use:

```sh
make boot-nvme
```

Whether this second command boots depends on the QEMU firmware build providing
NVMe boot support.

### Current NVMe constraints

- Namespace ID is fixed to `1`, and its selected format must use 512-byte
  logical blocks.
- The driver is synchronous and polling-only: it does not configure interrupts,
  multiple namespaces, writes, or filesystem support.
- DMA uses kernel-owned, page-aligned memory identity-mapped below 4 GiB. On
  physical systems with an enabled IOMMU, configure an identity DMA domain
  before using the driver.
- The loader's EDD path advances a real-mode segment per sector. A larger
  kernel or one approaching the fixed stack at `0x90000` needs a stage-2
  loader and a proper physical-memory manager.
