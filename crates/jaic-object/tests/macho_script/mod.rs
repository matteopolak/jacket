//! Ours: sink calls shared by the Mach-O writer tests, so that every test writes the same object.
#![allow(dead_code)]
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 Mach-O"
)]
pub(crate) mod read;

use std::fmt::Write;
use std::path::{Path, PathBuf};

use jaic_object::{
    Binding, Format, Machine, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionKind, SymId,
    SymKind,
};

static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The LLVM tool `name` as `jaic` finds it; a missing one fails the test with what to install.
pub(crate) fn llvm_tool(name: &str) -> std::path::PathBuf {
    test_support::toolchain::llvm_tool(name).unwrap_or_else(|e| panic!("{e}"))
}

/// The spec of a Mach-O object for `machine`.
pub(crate) fn spec(machine: Machine, macos_min: Option<(u16, u16)>) -> ObjectSpec {
    ObjectSpec {
        format: Format::MachO,
        machine,
        macos_min,
        function_sections: false,
    }
}

/// The clang target triple of `machine`.
pub(crate) fn triple(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "x86_64-apple-macos11",
        _ => "arm64-apple-macos13",
    }
}

/// A fresh directory for one test: (the directory, its scratch directory, the object path).
pub(crate) fn dir(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("jaic-macho-test-{name}-{}-{n}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    (dir.clone(), dir.join("scratch"), dir.join("a.o"))
}

/// The scratch directory is empty or gone.
pub(crate) fn scratch_is_clean(scratch: &Path) -> bool {
    !scratch.exists() || std::fs::read_dir(scratch).unwrap().count() == 0
}

/// Writes `script` through `jaic_object::create` into a new object and returns its bytes.
pub(crate) fn write(
    name: &str,
    spec: ObjectSpec,
    script: impl for<'a> FnOnce(&mut dyn ObjectSink<'a>),
) -> Vec<u8> {
    let (dir, scratch, out) = dir(name);
    let mut sink = jaic_object::create(spec, &scratch).unwrap();

    script(&mut *sink);
    sink.finish(&out).unwrap();
    assert!(scratch_is_clean(&scratch), "the scratch files are removed");
    let bytes = std::fs::read(&out).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

/// A run of `n` bytes, each `byte`.
pub(crate) fn fill(byte: u8, n: usize) -> Vec<u8> {
    vec![byte; n]
}

/// `bytes` padded with zeros to a multiple of 16.
fn padded(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(16), 0);
    bytes
}

/// The symbols of the common script.
pub(crate) struct Syms {
    pub(crate) f1: SymId,
    pub(crate) f2: SymId,
    pub(crate) hidden: SymId,
    pub(crate) weak: SymId,
    pub(crate) fn_run: SymId,
    pub(crate) ext: SymId,
    pub(crate) ro_table: SymId,
}

/// The code of the common script: five functions of 16-byte multiples. With `asm` the code is
/// assembly text (for `AsmSink`), else the bytes the same instructions encode to, with the
/// relocated fields zero. Calls between sections and to symbols outside the object are
/// relocations on both; on arm64 the calls into the same section are resolved by both.
fn code(s: &mut dyn ObjectSink<'_>, machine: Machine, asm: bool) -> Syms {
    let text = s.section(SectionKind::Text, 16);
    let f1 = s.symbol("f1", Binding::Global, SymKind::Func);
    let f2 = s.symbol("f2", Binding::Local, SymKind::Func);
    let hidden = s.symbol("f3_hidden", Binding::Hidden, SymKind::Func);
    let weak = s.symbol("weakf", Binding::Weak, SymKind::Func);
    let fn_run = s.local_symbols(
        2,
        SymKind::Func,
        Box::new(|i, out| {
            let _ = write!(out, "fn_{i}");
        }),
    );
    let ext = s.symbol("ext", Binding::Global, SymKind::Func);
    let ro_table = s.symbol("ro_table", Binding::Global, SymKind::Data);
    let x64 = machine == Machine::X64;
    // (assembly, bytes) of the first function.
    let (first_asm, first): (&str, Vec<u8>) = if x64 {
        (
            "callq _ext\nleaq _ro_table(%rip), %rax\nmovq _ext@GOTPCREL(%rip), %rax\n\
             cmpb $1, _ro_table(%rip)\nmovl $1, _ro_table(%rip)\nretq\n.p2align 4, 0\n",
            [
                &[0xe8, 0, 0, 0, 0][..],
                &[0x48, 0x8d, 0x05, 0, 0, 0, 0],
                &[0x48, 0x8b, 0x05, 0, 0, 0, 0],
                &[0x80, 0x3d, 0, 0, 0, 0, 1],
                &[0xc7, 0x05, 0, 0, 0, 0, 1, 0, 0, 0],
                &[0xc3],
            ]
            .concat(),
        )
    } else {
        (
            "bl _ext\nbl _ext+16\nadrp x0, _ro_table@PAGE\nadd x0, x0, _ro_table@PAGEOFF\n\
             adrp x1, _ext@GOTPAGE\nldr x1, [x1, _ext@GOTPAGEOFF]\n\
             adrp x2, _ro_table@PAGE+16\nldr x2, [x2, _ro_table@PAGEOFF+16]\n\
             bl _f2\nb _f2+4\nret\n.p2align 4, 0\n",
            [
                0x9400_0000u32,
                0x9400_0000,
                0x9000_0000,
                0x9100_0000,
                0x9000_0001,
                0xf940_0021,
                0x9000_0002,
                0xf940_0042,
                0x9400_0000,
                0x1400_0000,
                0xd65f_03c0,
            ]
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect(),
        )
    };
    let ret: Vec<u8> = if x64 {
        vec![0xc3]
    } else {
        0xd65f_03c0u32.to_le_bytes().to_vec()
    };
    let syms = [f1, f2, hidden, weak, fn_run, SymId(fn_run.0 + 1)];

    for (i, sym) in syms.into_iter().enumerate() {
        let at = if asm {
            let text_asm = if i == 0 {
                first_asm.to_string()
            } else {
                format!(
                    "{}\n.p2align 4, 0\n",
                    if x64 {
                        "retq"
                    } else {
                        "ret"
                    }
                )
            };

            s.raw(text, &text_asm).unwrap()
        } else {
            let bytes = if i == 0 {
                first.clone()
            } else {
                ret.clone()
            };

            s.append(text, &padded(bytes), 16)
        };

        s.define(sym, text, at, 16);
    }

    // The relocations of the first function.
    if !asm {
        let rel = |s: &mut dyn ObjectSink<'_>, at, kind, target, addend| {
            s.reloc(text, at, kind, RelocTarget::Sym(target), addend);
        };

        if x64 {
            rel(s, 1, RelocKind::X64Plt32, ext, -4);
            rel(s, 8, RelocKind::X64Pc32, ro_table, -4);
            rel(s, 15, RelocKind::X64GotPcRel, ext, -4);
            rel(s, 21, RelocKind::X64Pc32, ro_table, -5);
            rel(s, 28, RelocKind::X64Pc32, ro_table, -8);
        } else {
            rel(s, 0, RelocKind::A64Call26, ext, 0);
            rel(s, 4, RelocKind::A64Call26, ext, 16);
            rel(s, 8, RelocKind::A64Page21, ro_table, 0);
            rel(
                s,
                12,
                RelocKind::A64PageOff12 {
                    scale: 1,
                },
                ro_table,
                0,
            );
            rel(s, 16, RelocKind::A64GotPage21, ext, 0);
            rel(s, 20, RelocKind::A64GotPageOff12, ext, 0);
            rel(s, 24, RelocKind::A64Page21, ro_table, 16);
            rel(
                s,
                28,
                RelocKind::A64PageOff12 {
                    scale: 8,
                },
                ro_table,
                16,
            );
            rel(s, 32, RelocKind::A64Call26, f2, 0);
            rel(s, 36, RelocKind::A64Jump26, f2, 4);
        }
    }

    Syms {
        f1,
        f2,
        hidden,
        weak,
        fn_run,
        ext,
        ro_table,
    }
}

/// Every section kind a Mach-O object has, with symbols of every binding and kind and the
/// relocations `AsmSink` can also write. With `asm` the code is assembly text. Offsets are
/// already aligned, so the text sink and the binary writer lay the sections out alike.
pub(crate) fn common(s: &mut dyn ObjectSink<'_>, machine: Machine, asm: bool) {
    let Syms {
        f1,
        f2,
        weak,
        fn_run,
        ext,
        ro_table,
        ..
    } = code(s, machine, asm);

    let ro = s.section(SectionKind::ReadOnly, 8);
    let local = s.local_symbols(
        1,
        SymKind::Data,
        Box::new(|_, out| out.push_str("ro local")),
    );
    let at = s.append(ro, &[0; 32], 8);

    s.define(ro_table, ro, at, 32);
    s.define(local, ro, 8, 8);
    s.reloc(ro, 0, RelocKind::Abs64, RelocTarget::Sym(f1), 4);
    s.reloc(ro, 8, RelocKind::Abs32, RelocTarget::Sym(f2), 0);
    s.reloc(ro, 12, RelocKind::Abs32, RelocTarget::Sym(ext), -2);
    s.reloc(ro, 16, RelocKind::Abs64, RelocTarget::Sym(weak), 0);

    let relro = s.section(SectionKind::ReadOnlyRelocated, 8);
    let vtable = s.symbol("vtable", Binding::Hidden, SymKind::Data);
    let at = s.append(relro, &[0; 24], 8);

    s.define(vtable, relro, at, 24);
    s.reloc(relro, 0, RelocKind::Abs64, RelocTarget::Sym(f1), 0);
    s.reloc(relro, 8, RelocKind::Abs64, RelocTarget::Sym(ext), 8);
    s.reloc(
        relro,
        16,
        RelocKind::Abs64,
        RelocTarget::Sym(SymId(fn_run.0 + 1)),
        0,
    );

    let data = s.section(SectionKind::Data, 8);
    let d_global = s.symbol("d_global", Binding::Global, SymKind::Data);
    let d_local = s.symbol("d_local", Binding::Local, SymKind::Data);
    let first: Vec<u8> = (1..=16).collect();
    let at = s.append(data, &first, 8);

    s.define(d_global, data, at, 16);
    let at = s.append(data, &[0; 8], 8);

    s.define(d_local, data, at, 8);
    s.reloc(data, at, RelocKind::Abs32, RelocTarget::Sym(f1), 0);
    s.reloc(data, at + 4, RelocKind::Abs32, RelocTarget::Sym(ext), 0);

    let info = s.section(SectionKind::Dwarf("info"), 1);

    s.append(info, &[0; 16], 1);
    s.reloc(info, 0, RelocKind::Abs32, RelocTarget::Sym(f1), 0);
    s.reloc(info, 8, RelocKind::Abs32, RelocTarget::Sym(ext), 3);
    let abbrev = s.section(SectionKind::Dwarf("abbrev"), 1);

    s.append(abbrev, &[1, 17, 1, 0, 0, 0], 1);
    let strs = s.section(SectionKind::Dwarf("str"), 1);

    s.append(strs, b"hello\0world\0", 1);

    let eh = s.section(SectionKind::EhFrame, 8);

    s.append(eh, &[0; 24], 8);

    let custom = s.section(
        SectionKind::Named {
            name: "__custom",
            code: false,
            writable: true,
        },
        8,
    );

    s.append(custom, &[7; 8], 8);

    // The zero-fill section is last: the writer puts it there.
    let bss = s.section(SectionKind::Bss, 32);
    let b1 = s.symbol("bss_buf", Binding::Global, SymKind::Data);
    let b2 = s.symbol("bss_small", Binding::Local, SymKind::Data);
    let at = s.append_zero(bss, 40, 32);

    s.define(b1, bss, at, 40);
    let at = s.append_zero(bss, 8, 8);

    s.define(b2, bss, at, 8);
}

/// `main` calls `greet` (same section, resolved in place). `greet` loads the address of a string
/// plus six (an addend on an `adrp` pair on arm64, on a `lea` on x86-64) and jumps to `puts`.
pub(crate) fn hello(s: &mut dyn ObjectSink<'_>, machine: Machine) {
    let text = s.section(SectionKind::Text, 16);
    let cstr = s.section(SectionKind::ReadOnly, 1);
    let main = s.symbol("main", Binding::Global, SymKind::Func);
    let puts = s.symbol("puts", Binding::Global, SymKind::Func);
    let greet = s.local_symbols(1, SymKind::Func, Box::new(|_, out| out.push_str("greet.1")));
    let msg = s.local_symbols(1, SymKind::Data, Box::new(|_, out| out.push_str("msg.1")));
    let at = s.append(cstr, b"hello from jaic\0", 1);

    s.define(msg, cstr, at, 16);

    if machine == Machine::X64 {
        // sub rsp,8 ; call greet ; xor eax,eax ; add rsp,8 ; ret
        let code = [
            0x48, 0x83, 0xec, 0x08, 0xe8, 0, 0, 0, 0, 0x31, 0xc0, 0x48, 0x83, 0xc4, 0x08, 0xc3,
        ];
        let at = s.append(text, &code, 16);

        s.define(main, text, at, code.len() as u64);
        s.reloc(
            text,
            at + 5,
            RelocKind::X64Plt32,
            RelocTarget::Sym(greet),
            -4,
        );

        // lea rdi,[rip+msg+6] ; jmp puts
        let code = [0x48, 0x8d, 0x3d, 0, 0, 0, 0, 0xe9, 0, 0, 0, 0];
        let at = s.append(text, &code, 16);

        s.define(greet, text, at, code.len() as u64);
        s.reloc(
            text,
            at + 3,
            RelocKind::X64Pc32,
            RelocTarget::Sym(msg),
            -4 + 6,
        );
        s.reloc(
            text,
            at + 8,
            RelocKind::X64Plt32,
            RelocTarget::Sym(puts),
            -4,
        );
    } else {
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        // stp x29,x30,[sp,-16]! ; bl greet ; mov w0,0 ; ldp x29,x30,[sp],16 ; ret
        let code = words(&[
            0xa9bf_7bfd,
            0x9400_0000,
            0x5280_0000,
            0xa8c1_7bfd,
            0xd65f_03c0,
        ]);
        let at = s.append(text, &code, 16);

        s.define(main, text, at, code.len() as u64);
        s.reloc(
            text,
            at + 4,
            RelocKind::A64Call26,
            RelocTarget::Sym(greet),
            0,
        );

        // adrp x0,msg+6 ; add x0,x0,msg+6 ; b puts
        let code = words(&[0x9000_0000, 0x9100_0000, 0x1400_0000]);
        let at = s.append(text, &code, 16);

        s.define(greet, text, at, code.len() as u64);
        s.reloc(text, at, RelocKind::A64Page21, RelocTarget::Sym(msg), 6);
        s.reloc(
            text,
            at + 4,
            RelocKind::A64PageOff12 {
                scale: 1,
            },
            RelocTarget::Sym(msg),
            6,
        );
        s.reloc(
            text,
            at + 8,
            RelocKind::A64Jump26,
            RelocTarget::Sym(puts),
            0,
        );
    }
}
