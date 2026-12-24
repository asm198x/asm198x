//! Labels spelled like registers, and `EQU` with a page, against the bytes
//! SjASMPlus 1.24.0 wrote for each program.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

const WRITES: &[(&str, &str)] = &[
    (" ret ns\n RET S\n ret p\n", "f0f8f0"),
    (" ld hl,Hl\nHl equ 5\n", "210500"),
    (" ld (Hl),a\nHl equ $1234\n", "323412"),
    (" ld bc,(Ix+2)\nIx equ $100\n", "ed4b0201"),
    (" jr Nz\nNz: nop\n", "180000"),
    (" call Po\nPo: ret\n", "cd0300c9"),
    (" add a,Xl\nXl equ 3\n", "c603"),
    (" ld sp,Sp\nSp equ $8000\n", "310080"),
    (" jp (Hl)\nHl equ 5\n", "c30500"),
    (" cp Af\nAf equ 9\n", "fe09"),
    (" ld a,(ix+Hl)\nHl equ 2\n", "dd7e02"),
    (" push af : ex af,af' : ex AF,AF'\n", "f50808"),
    (" jp ns,1\n JP S,2\n", "f20100fa0200"),
    (
        " opt --zxnext=cspect\n SETBRK a1,b1,c1\n clrbrk 256,b1,-1\na1 equ 1\nb1 equ 2\nc1 equ 3\n",
        "ed010102000300ed02000200ffff",
    ),
    (
        " device zxspectrum128\nx equ $1234,5\ny equ $1234\n db $$x,$$y\n",
        "0507",
    ),
    (" device zxspectrum128\nx equ $1234,-1\n db $$x\n", "07"),
    (" device zxspectrum128\nx equ y,y\ny equ 3\n db $$x\n", "03"),
];

#[test]
fn labels_spelled_like_registers_match_sjasmplus() {
    for (program, bytes) in WRITES {
        let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
            .unwrap_or_else(|e| panic!("{program}: {}", e.error.message));
        let wrote: String = done.bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(wrote, *bytes, "{program}");
    }
}
