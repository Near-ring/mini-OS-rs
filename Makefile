.PHONY: all build run run-nvme boot-nvme clean

KERNEL_ELF := target/x86_64-unknown-none/release/tckernel
KERNEL_SOURCES := $(shell find src -type f -name '*.rs' -print)
NVME_IMAGE := nvme.img

all: build

build: os.img

$(KERNEL_ELF): Cargo.toml Cargo.lock $(KERNEL_SOURCES) linker.ld .cargo/config.toml
	cargo build --release

kernel.bin: $(KERNEL_ELF)
	objcopy -O binary $< $@

os.img: boot.asm kernel.bin
	@sectors=$$((($$(stat -c%s kernel.bin) + 511) / 512)); \
	entry=0x$$(nm -n $(KERNEL_ELF) | awk '$$3 == "_start" { print $$1 }'); \
	test $$sectors -le 17; \
	test "$$entry" != "0x"; \
	nasm -f bin -dKERNEL_SECTORS=$$sectors -dKERNEL_ENTRY=$$entry -o boot.bin boot.asm; \
	cat boot.bin kernel.bin > $@; \
	truncate -s $$((512 + sectors * 512)) $@

run: os.img
	qemu-system-x86_64 -drive if=floppy,format=raw,file=os.img

$(NVME_IMAGE): os.img
	truncate -s 64M $@
	dd if=os.img of=$@ conv=notrunc status=none

run-nvme: $(NVME_IMAGE) os.img
	qemu-system-x86_64 -machine q35 -boot order=a -drive if=floppy,format=raw,file=os.img -drive if=none,format=raw,file=$(NVME_IMAGE),id=nvme0 -device nvme,drive=nvme0,serial=tckernel-nvme

boot-nvme: $(NVME_IMAGE)
	qemu-system-x86_64 -machine q35 -drive if=none,format=raw,file=$(NVME_IMAGE),id=nvme0 -device nvme,drive=nvme0,serial=tckernel-nvme

clean:
	rm -f boot.bin kernel.bin os.img $(NVME_IMAGE)
	cargo clean
