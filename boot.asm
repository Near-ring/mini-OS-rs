; Stage-1 BIOS bootloader for an x86_64 Rust kernel.
; The Makefile places the flat kernel binary immediately after this sector.

bits 16                                  ; Assemble the BIOS entry path as 16-bit real-mode code.
org 0x7c00                               ; Tell NASM that BIOS loads this sector at physical address 0x7c00.

%ifndef KERNEL_SECTORS
    %error "KERNEL_SECTORS must be provided by the build"
%endif

%ifndef KERNEL_ENTRY
    %error "KERNEL_ENTRY must be provided by the build"
%endif

%if KERNEL_SECTORS > 17
    %error "kernel is too large for the single-track stage-1 loader"
%endif

KERNEL_LOAD_ADDRESS equ 0x10000          ; Load the flat Rust kernel at physical address 64 KiB.
CODE_SEG            equ 0x08             ; Select GDT entry 1, the 64-bit executable code segment.
DATA_SEG            equ 0x10             ; Select GDT entry 2, the writable data and stack segment.

start:                                   ; BIOS begins executing the boot sector at this label.
    jmp 0x0000:boot_start                ; Normalize CS:IP because BIOS may enter as 0000:7c00 or 07c0:0000.

boot_start:                              ; Begin real-mode CPU and memory setup.
    cli                                  ; Prevent an interrupt while SS:SP is being changed.
    xor ax, ax                           ; Set AX to zero for segment-register initialization.
    mov ds, ax                           ; Make DS base address zero.
    mov es, ax                           ; Make ES base address zero.
    mov ss, ax                           ; Make SS base address zero.
    mov sp, 0x7c00                       ; Place the real-mode stack below the boot sector.
    cld                                  ; Make string instructions increment their index registers.

    mov [boot_drive], dl                 ; Preserve the BIOS boot-drive number for disk reads.

    mov ax, KERNEL_LOAD_ADDRESS >> 4     ; Convert physical address 0x10000 into real-mode segment 0x1000.
    mov es, ax                           ; Set ES to the kernel-load segment for BIOS disk I/O.
    xor bx, bx                           ; Start writing the kernel at offset zero within ES.
    mov cl, 2                            ; Start reading at BIOS sector 2 because sector 1 is this bootloader.
    mov byte [sectors_remaining], KERNEL_SECTORS ; Record how many kernel sectors must be loaded.

.load_kernel:                            ; Read one kernel sector per loop iteration.
    mov ah, 0x02                         ; Select BIOS interrupt 0x13 function 0x02: read sectors.
    mov al, 0x01                         ; Request exactly one sector on this iteration.
    mov ch, 0x00                         ; Read from cylinder zero.
    mov dh, 0x00                         ; Read from head zero.
    mov dl, [boot_drive]                 ; Restore the BIOS drive number in DL.
    int 0x13                             ; Ask BIOS to read CL into the ES:BX buffer.
    jc disk_error                        ; Halt if BIOS reported an error through the carry flag.

    mov ax, es                           ; Copy the current destination segment to AX.
    add ax, 0x20                         ; Advance ES by 512 bytes because one segment unit is 16 bytes.
    mov es, ax                           ; Use the next 512-byte destination for the following sector.
    inc cl                               ; Move to the next sector number on track zero.
    dec byte [sectors_remaining]         ; Count this successfully loaded kernel sector.
    jnz .load_kernel                     ; Continue until every kernel sector has been read.

    xor ax, ax                           ; Set AX to zero before returning ES to physical address zero.
    mov es, ax                           ; Use ES=0 while constructing page tables below 64 KiB.
    mov di, 0x1000                       ; Start clearing memory at the PML4 page.
    mov cx, 0x1800                       ; Clear 3 pages (12 KiB) expressed as 16-bit words.
    rep stosw                            ; Zero the PML4, PDPT, and page-directory pages.

    mov dword [0x1000], 0x2003           ; Point PML4 entry 0 at the PDPT with present and writable flags.
    mov dword [0x2000], 0x3003           ; Point PDPT entry 0 at the page directory with present and writable flags.
    mov dword [0x3000], 0x0083           ; Map physical 0..2 MiB using one present, writable 2 MiB page.

    lgdt [gdt_descriptor]                ; Load the GDT containing the long-mode code and data descriptors.

    mov eax, cr4                          ; Read the current control-register 4 flags.
    or eax, 1 << 5                        ; Set CR4.PAE, which long mode requires for the page-table format.
    mov cr4, eax                          ; Write the PAE-enabled CR4 value.

    mov ecx, 0xc0000080                   ; Select the IA32_EFER model-specific register.
    rdmsr                                 ; Read EFER into EDX:EAX.
    or eax, 1 << 8                        ; Set EFER.LME to request long mode after paging is enabled.
    wrmsr                                 ; Write the updated EFER value back to the CPU.

    mov eax, 0x1000                       ; Put the physical PML4 address into EAX.
    mov cr3, eax                          ; Install the PML4 as the active top-level page table.

    mov eax, cr0                          ; Read the current control-register 0 flags.
    or eax, 0x80000001                    ; Set CR0.PG and CR0.PE to enable paging and protected mode together.
    mov cr0, eax                          ; Enter paging-enabled protected mode, which activates long mode.
    jmp CODE_SEG:long_mode_start          ; Reload CS with the 64-bit descriptor and complete the mode transition.

disk_error:                              ; Handle an unsuccessful BIOS disk read.
    cli                                  ; Keep interrupts disabled while the loader stops.
.halt:                                   ; Define the local error-stop loop.
    hlt                                  ; Halt the CPU until an interrupt, which remains disabled.
    jmp .halt                            ; Re-enter HLT forever if execution continues.

boot_drive:        db 0                  ; Reserve one byte for the BIOS-supplied boot-drive number.
sectors_remaining: db 0                  ; Reserve one byte for the remaining kernel-sector count.

align 8                                  ; Align the GDT on an 8-byte boundary as required by its entries.
gdt_start:                               ; Mark the beginning of the global descriptor table.
    dq 0x0000000000000000                ; GDT entry 0 is the mandatory null descriptor.
    dq 0x00af9a000000ffff                ; GDT entry 1 is a flat 64-bit executable code segment.
    dq 0x00cf92000000ffff                ; GDT entry 2 is a flat writable data segment.
gdt_end:                                 ; Mark the byte immediately after the GDT.

gdt_descriptor:                          ; Store the pointer consumed by LGDT.
    dw gdt_end - gdt_start - 1            ; Store the GDT limit as its size minus one.
    dd gdt_start                          ; Store the 32-bit physical base address of the GDT.

bits 64                                  ; Assemble the remaining entry trampoline as 64-bit code.
long_mode_start:                         ; Begin execution after the far jump loaded the long-mode code segment.
    mov ax, DATA_SEG                      ; Select the flat data descriptor.
    mov ds, ax                            ; Initialize the data segment selector.
    mov es, ax                            ; Initialize the extra segment selector.
    mov ss, ax                            ; Initialize the stack segment selector.
    mov rsp, 0x90000                      ; Create a 64-bit stack below the 2 MiB identity-map boundary.
    jmp KERNEL_ENTRY                      ; Transfer control to the Rust kernel's linked _start address.

bits 16                                  ; Return NASM to 16-bit mode for the boot-sector padding directive.
times 510 - ($ - $$) db 0                ; Fill unused bytes so the BIOS signature starts at byte 510.
dw 0xaa55                                ; Emit the mandatory little-endian BIOS boot signature 0x55aa.
