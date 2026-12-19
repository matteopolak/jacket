//! Ours: sink calls shared by the ELF writer tests, so that every test writes the same object.
#![allow(dead_code)]
pub(crate) mod read;

use std::fmt::Write;
use std::path::{Path, PathBuf};

use jaic_object::{
    Binding, Format, Machine, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionKind, SymKind,
};

/// The spec of an ELF object for `machine`.
pub(crate) fn spec(machine: Machine, function_sections: bool) -> ObjectSpec {
    ObjectSpec {
        format: Format::Elf,
        machine,
        macos_min: None,
        function_sections,
    }
}

/// A fresh directory for one test: (the directory, its scratch directory, the object path).
pub(crate) fn dir(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("jaic-elf-test-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    (dir.clone(), dir.join("scratch"), dir.join("a.o"))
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
    assert_eq!(
        std::fs::read_dir(&scratch).unwrap().count(),
        0,
        "the scratch files are removed"
    );
    let bytes = std::fs::read(&out).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

/// A run of `n` bytes, each `byte`.
pub(crate) fn fill(byte: u8, n: usize) -> Vec<u8> {
    vec![byte; n]
}

/// Every section kind an ELF object has, with symbols of every binding and kind and the
/// relocations `AsmSink` can also write (`Abs64`, `Abs32`, `Rel32` against symbols). Offsets are
/// already aligned, so the text sink and the binary writer lay the sections out alike.
pub(crate) fn common<'a>(s: &mut dyn ObjectSink<'a>) {
    let text = s.section(SectionKind::Text, 16);
    let f1 = s.symbol("f1", Binding::Global, SymKind::Func);
    let f2 = s.symbol("f2", Binding::Local, SymKind::Func);
    let f3 = s.symbol("f3_hidden", Binding::Hidden, SymKind::Func);
    let weak = s.symbol("weakf", Binding::Weak, SymKind::Func);
    let run = s.local_symbols(
        2,
        SymKind::Func,
        Box::new(|i, out| {
            let _ = write!(out, "fn_{i}");
        }),
    );
    let ext = s.symbol("ext", Binding::Global, SymKind::Data);

    for (i, sym) in [f1, f2, f3, weak, run, jaic_object::SymId(run.0 + 1)]
        .into_iter()
        .enumerate()
    {
        let mut code = fill(0x90 + i as u8, 16);

        // The relocated fields are zero.
        match i {
            0 => code[4..].fill(0),
            1 => code.fill(0),
            _ => {}
        }

        let at = s.append(text, &code, 16);

        assert_eq!(at, 16 * i as u64);
        s.define(sym, text, at, 16);
    }

    let rel = |s: &mut dyn ObjectSink<'a>, at, kind, target, addend| {
        s.reloc(text, at, kind, RelocTarget::Sym(target), addend);
    };

    rel(s, 4, RelocKind::Rel32, f2, 0);
    // The assembler resolves a pc-relative reference to a weak symbol of its own section; the
    // writer leaves it to the linker, so the weak symbol is only used by absolute fields.
    rel(s, 8, RelocKind::Abs32, weak, 0);
    rel(s, 12, RelocKind::Rel32, ext, 8);
    rel(s, 16, RelocKind::Rel32, f3, 0);
    rel(s, 20, RelocKind::Rel32, run, 4);
    rel(s, 24, RelocKind::Abs32, f1, 0);
    rel(s, 28, RelocKind::Abs32, ext, 0);

    let ro = s.section(SectionKind::ReadOnly, 8);
    let table = s.symbol("ro_table", Binding::Global, SymKind::Data);
    let local = s.local_symbols(
        1,
        SymKind::Data,
        Box::new(|_, out| out.push_str("ro local")),
    );
    let at = s.append(ro, &[0; 16], 8);

    s.define(table, ro, at, 16);
    s.define(local, ro, 8, 8);
    s.reloc(ro, 0, RelocKind::Abs64, RelocTarget::Sym(f1), 4);
    s.reloc(ro, 8, RelocKind::Abs32, RelocTarget::Sym(f2), 0);
    s.reloc(ro, 12, RelocKind::Abs32, RelocTarget::Sym(ext), -2);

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
        RelocTarget::Sym(jaic_object::SymId(run.0 + 1)),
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
    s.reloc(data, at, RelocKind::Rel32, RelocTarget::Sym(f1), 0);
    s.reloc(data, at + 4, RelocKind::Abs32, RelocTarget::Sym(ext), 0);

    let bss = s.section(SectionKind::Bss, 32);
    let b1 = s.symbol("bss_buf", Binding::Global, SymKind::Data);
    let b2 = s.symbol("bss_small", Binding::Local, SymKind::Data);
    let at = s.append_zero(bss, 40, 32);

    s.define(b1, bss, at, 40);
    let at = s.append_zero(bss, 8, 8);

    s.define(b2, bss, at, 8);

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
    s.reloc(eh, 8, RelocKind::Rel32, RelocTarget::Sym(f1), 0);

    let custom = s.section(
        SectionKind::Named {
            name: ".custom",
            code: false,
            writable: true,
        },
        8,
    );

    s.append(custom, &[7; 8], 8);
    let code = s.section(
        SectionKind::Named {
            name: ".mycode",
            code: true,
            writable: false,
        },
        4,
    );

    s.append(code, &[0xc3; 4], 4);
}

/// The scratch directory is empty or gone.
pub(crate) fn scratch_is_clean(scratch: &Path) -> bool {
    !scratch.exists() || std::fs::read_dir(scratch).unwrap().count() == 0
}
