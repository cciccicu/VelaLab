ENTRY(velalab)
MEMORY {
    /* The final 1024 bytes are reserved for board-specific firmware imports. */
    ROM (rx) : ORIGIN = 0x2f000000, LENGTH = 0x3c00
}
SECTIONS {
    .text : { KEEP(*(.entry)) *(.text .text.*) *(.rodata .rodata.*) } >ROM
    .build_id : { KEEP(*(.build_id)) } >ROM
    .bss (NOLOAD) : { *(.bss .bss.*) *(.data .data.*) } >ROM
    ASSERT(SIZEOF(.bss) == 0, "Guest must use the declared RAM window")
    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) *(.comment*) }
}
