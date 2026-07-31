.PHONY: all build run clean

KERNEL_ELF := target/x86_64-unknown-none/release/tckernel
KERNEL_SOURCES := $(wildcard src/*.rs)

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

clean:
	rm -f boot.bin kernel.bin os.img
	cargo clean
