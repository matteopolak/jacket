//! Ours: the COFF writer's objects read back, byte by byte, through a reader written from the
//! PE/COFF specification, the `object` crate and `llvm-readobj`, as the sink calls said: every
//! section kind and binding, relocation types and implicit addends, in-place resolution, long
//! names, more than 65,535 relocations, weak symbols, errors and the scratch files.
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 COFF"
)]

mod coff_script;

use std::process::Command;

use coff_script::read::read;
use coff_script::{common, dir, spec, write};
use jaic_object::{
    Binding, Machine, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, SymId, SymKind,
};
use object::{Object, ObjectSection, ObjectSymbol};

fn readobj_path() -> std::path::PathBuf {
    test_support::toolchain::llvm_tool("llvm-readobj").unwrap_or_else(|e| panic!("{e}"))
}

/// `llvm-readobj --all` over `bytes` says nothing on stderr and no warning on stdout; returns
/// its text.
fn readobj(name: &str, args: &[&str], bytes: &[u8]) -> String {
    let (dir, ..) = dir(name);
    let path = dir.join("x.obj");

    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(readobj_path())
        .args(args)
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("llvm-readobj could not run: {e}"));
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr),
    );

    assert!(out.status.success(), "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    assert!(!stdout.contains("warning"), "{stdout}");
    std::fs::remove_dir_all(&dir).unwrap();
    stdout
}

fn word(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

const TEXT: u32 = 0x6050_0020;
const RDATA: u32 = 0x4040_0040;
const DATA: u32 = 0xc040_0040;
const BSS: u32 = 0xc060_0080;
const DEBUG: u32 = 0x4210_0040;

#[test]
fn every_section_kind_binding_and_symbol_reads_back() {
    for machine in [Machine::X64, Machine::A64] {
        let bytes = write(&format!("common-{machine:?}"), spec(machine), common);
        let t = read(&bytes);

        assert_eq!(t.timestamp, 0, "the output is reproducible");
        assert_eq!(
            t.machine,
            if machine == Machine::X64 {
                0x8664
            } else {
                0xaa64
            }
        );
        let sections: Vec<_> = t
            .sections
            .iter()
            .map(|s| (s.name.as_str(), s.characteristics, s.size))
            .collect();

        assert_eq!(
            sections,
            [
                (".text", TEXT, 96),
                (".rdata", RDATA, 24),
                (".data", DATA, 24),
                (".bss", BSS, 48),
                (".debug_info", DEBUG, 16),
                (".debug_abbrev", DEBUG, 6),
                (".debug_str", DEBUG, 12),
            ]
        );
        assert!(t.section(".bss").data.is_empty());
        assert_eq!(t.section(".text").data.len(), 96);
        assert_eq!(&t.section(".debug_str").data, b"hello\0world\0");

        // name, value, section number, type, class
        let sym = |n: &str| {
            let s = t.symbol(n);

            (s.value, s.section, s.ty, s.class, s.aux.len())
        };

        assert_eq!(sym("f1"), (0, 1, 0x20, 2, 0));
        assert_eq!(sym("f2"), (16, 1, 0x20, 3, 0));
        // Hidden is global in COFF.
        assert_eq!(sym("f3_hidden"), (32, 1, 0x20, 2, 0));
        assert_eq!(sym("fn_0"), (64, 1, 0x20, 3, 0));
        assert_eq!(sym("fn_1"), (80, 1, 0x20, 3, 0));
        assert_eq!(sym("ext"), (0, 0, 0, 2, 0));
        assert_eq!(sym("ro_table"), (0, 2, 0, 2, 0));
        assert_eq!(sym("ro local"), (8, 2, 0, 3, 0));
        assert_eq!(sym("d_global"), (0, 3, 0, 2, 0));
        assert_eq!(sym("d_local"), (16, 3, 0, 3, 0));
        assert_eq!(sym("bss_buf"), (0, 4, 0, 2, 0));
        assert_eq!(sym("bss_small"), (40, 4, 0, 3, 0));
        // A weak external with its default at the definition.
        assert_eq!(sym("weakf"), (0, 0, 0x20, 105, 1));
        assert_eq!(sym(".weak.weakf.default.f1"), (48, 1, 0x20, 2, 0));
        let aux = &t.symbol("weakf").aux[0];

        assert_eq!(
            u32::from_le_bytes(aux[..4].try_into().unwrap()) as usize,
            t.symbol(".weak.weakf.default.f1").index
        );
        assert_eq!(u32::from_le_bytes(aux[4..8].try_into().unwrap()), 3);

        // A section symbol, with its length, for every section.
        for (i, s) in t.sections.iter().enumerate() {
            let sym = t.symbol(&s.name);

            assert_eq!(
                (sym.index, sym.section, sym.class),
                (2 * i, i as i16 + 1, 3)
            );
            assert_eq!(
                u32::from_le_bytes(sym.aux[0][..4].try_into().unwrap()),
                s.size
            );
        }

        // The object crate and LLVM read the same file.
        let file = object::File::parse(&*bytes).unwrap();
        let names: Vec<_> = file
            .sections()
            .map(|s| s.name().unwrap().to_string())
            .collect();

        assert_eq!(names.len(), 7);
        assert!(names.contains(&".debug_abbrev".to_string()));
        assert!(file.symbols().any(|s| s.name() == Ok("ro_table")));
        readobj(&format!("quiet-{machine:?}"), &["--all"], &bytes);
    }
}

#[test]
fn x64_in_place_and_kept_relocations() {
    let bytes = write("inplace-x64", spec(Machine::X64), common);
    let t = read(&bytes);
    let text = &t.section(".text").data;
    let named = |sec: &str| -> Vec<(u32, String, u16)> {
        t.section(sec)
            .relocs
            .iter()
            .map(|r| (r.0, t.name_at(r.1).to_string(), r.2))
            .collect()
    };

    // f1+4 -> f2 (local, same section): 16 - 4; f2 -> fn_0+4... fn_0 is not a target of f2.
    // The records in `.text`: weak (ADDR32), ext (REL32, field 8 + 4), f3 (REL32, hidden is
    // global but resolved here: 32 - 16), the run (resolved: 64 + 4 - 20), f1 (ADDR32), ext.
    assert_eq!(word(text, 4), 12);
    assert_eq!(word(text, 16), 16);
    assert_eq!(word(text, 20), 64 + 4 - 20);
    assert_eq!(word(text, 8), 0);
    assert_eq!(word(text, 12), 12);
    assert_eq!(
        named(".text"),
        [
            (8, "weakf".to_string(), 2),
            (12, "ext".to_string(), 4),
            (24, "f1".to_string(), 2),
            (28, "ext".to_string(), 2),
        ]
    );
    let ro = &t.section(".rdata").data;

    // ADDR64 f1+4, ADDR32 f2, ADDR32 ext-2, ADDR64 f1.
    assert_eq!(&ro[..8], &4u64.to_le_bytes());
    assert_eq!(word(ro, 12), -2);
    assert_eq!(
        named(".rdata"),
        [
            (0, "f1".to_string(), 1),
            (8, "f2".to_string(), 2),
            (12, "ext".to_string(), 2),
            (16, "f1".to_string(), 1),
        ]
    );
    // A pc-relative field in data to a symbol of another section stays a record with `A + 4`.
    assert_eq!(
        named(".data"),
        [(16, "f1".to_string(), 4), (20, "ext".to_string(), 2)]
    );
    assert_eq!(word(&t.section(".data").data, 16), 4);
    // DWARF fields hold their addends: 3 at +8.
    assert_eq!(word(&t.section(".debug_info").data, 8), 3);
}

#[test]
fn a64_relocation_types_and_fields() {
    let bytes = write("a64-kinds", spec(Machine::A64), |s| {
        let text = s.section(SectionKind::Text, 4);
        let near = s.symbol("near", Binding::Local, SymKind::Func);
        let far = s.symbol("far", Binding::Global, SymKind::Func);
        let obj = s.symbol("obj", Binding::Global, SymKind::Data);
        let words = [
            0x9400_0000u32, // bl near (resolved)
            0x9400_0000,    // bl far
            0x1400_0000,    // b far
            0x9000_0000,    // adrp
            0x9100_0000,    // add
            0xf940_0000,    // ldr
            0xd65f_03c0,
        ];
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let at = s.append(text, &code, 4);

        s.define(near, text, at + 24, 4);
        let call = |s: &mut dyn ObjectSink<'_>, at, kind, t| {
            s.reloc(text, at, kind, RelocTarget::Sym(t), 0);
        };

        call(s, 0, RelocKind::A64Call26, near);
        call(s, 4, RelocKind::A64Call26, far);
        call(s, 8, RelocKind::A64Jump26, far);
        call(s, 12, RelocKind::A64Page21, obj);
        call(
            s,
            16,
            RelocKind::A64PageOff12 {
                scale: 1,
            },
            obj,
        );
        call(
            s,
            20,
            RelocKind::A64PageOff12 {
                scale: 8,
            },
            obj,
        );

        let data = s.section(SectionKind::Data, 8);

        s.append(data, &[0; 24], 8);
        s.reloc(data, 0, RelocKind::Abs64, RelocTarget::Sym(far), 16);
        s.reloc(data, 8, RelocKind::Abs32, RelocTarget::Sym(far), 0);
        s.reloc(data, 12, RelocKind::Rel32, RelocTarget::Sym(far), 0);
        s.reloc(
            data,
            16,
            RelocKind::CoffImageRel32,
            RelocTarget::Sym(far),
            8,
        );
        s.reloc(
            data,
            20,
            RelocKind::CoffSecRel32,
            RelocTarget::Section(text),
            4,
        );
        let d = s.symbol("d", Binding::Global, SymKind::Data);

        s.define(d, data, 0, 24);
    });
    let t = read(&bytes);
    let text = &t.section(".text").data;
    let word = |at: usize| u32::from_le_bytes(text[at..at + 4].try_into().unwrap());

    // `bl near`: the branch is 24 bytes ahead, six words.
    assert_eq!(word(0), 0x9400_0006);
    assert_eq!(word(4), 0x9400_0000);
    let kinds: Vec<_> = t
        .section(".text")
        .relocs
        .iter()
        .map(|r| (r.0, t.name_at(r.1).to_string(), r.2))
        .collect();

    // BRANCH26 3, PAGEBASE_REL21 4, PAGEOFFSET_12A 6, PAGEOFFSET_12L 7.
    assert_eq!(
        kinds,
        [
            (4, "far".to_string(), 3),
            (8, "far".to_string(), 3),
            (12, "obj".to_string(), 4),
            (16, "obj".to_string(), 6),
            (20, "obj".to_string(), 7),
        ]
    );
    let data = &t.section(".data");

    assert_eq!(&data.data[..8], &16u64.to_le_bytes());
    assert_eq!(word_at(&data.data, 16), 8);
    assert_eq!(word_at(&data.data, 20), 4);
    // ADDR64 14, ADDR32 1, REL32 17 (+4 in the field), ADDR32NB 2, SECREL 8 against the section
    // symbol of `.text`, which is the first symbol.
    let types: Vec<_> = data.relocs.iter().map(|r| (r.0, r.1, r.2)).collect();

    assert_eq!(
        types,
        [
            (0, t.symbol("far").index as u32, 14),
            (8, t.symbol("far").index as u32, 1),
            (12, t.symbol("far").index as u32, 17),
            (16, t.symbol("far").index as u32, 2),
            (20, 0, 8),
        ]
    );
    assert_eq!(word_at(&data.data, 12), 4);
    readobj("quiet-a64-kinds", &["--all"], &bytes);
}

fn word_at(bytes: &[u8], at: usize) -> i32 {
    word(bytes, at)
}

#[test]
fn a_section_symbol_is_a_relocation_target() {
    for machine in [Machine::X64, Machine::A64] {
        let bytes = write(&format!("sectarget-{machine:?}"), spec(machine), |s| {
            let text = s.section(SectionKind::Text, 16);
            let sym = s.section(SectionKind::CodeViewSymbols, 1);

            s.append(text, &[0x90; 16], 16);
            s.append(sym, &[0; 16], 1);
            s.reloc(
                sym,
                0,
                RelocKind::CoffSecRel32,
                RelocTarget::Section(text),
                8,
            );
            s.reloc(
                sym,
                4,
                RelocKind::CoffSection16,
                RelocTarget::Section(text),
                0,
            );
        });
        let t = read(&bytes);
        let sec = t.section(".debug$S");
        let (secrel, section) = if machine == Machine::X64 {
            (11, 10)
        } else {
            (8, 13)
        };

        assert_eq!(sec.characteristics, DEBUG);
        assert_eq!(
            sec.relocs,
            [(0, 0, secrel), (4, 0, section)],
            "the section symbol of `.text`"
        );
        assert_eq!(word(&sec.data, 0), 8);
        assert_eq!(t.symbols[0].name, ".text");
    }
}

#[test]
fn long_names_live_in_the_string_table() {
    let bytes = write("long", spec(Machine::X64), |s| {
        let a = s.section(SectionKind::Dwarf("abbrev"), 1);
        let b = s.section(
            SectionKind::Named {
                name: ".a_rather_long_section_name",
                code: false,
                writable: true,
            },
            8,
        );
        let c = s.section(SectionKind::Dwarf("line"), 1);
        let long = s.symbol(
            "a_symbol_with_a_name_much_longer_than_eight",
            Binding::Global,
            SymKind::Data,
        );
        let short = s.symbol("short", Binding::Global, SymKind::Data);
        let exact = s.symbol("exactly8", Binding::Global, SymKind::Data);

        s.append(a, &[1], 1);
        s.append(c, &[1], 1);
        let at = s.append(b, &[0; 8], 8);

        s.define(long, b, at, 8);
        s.define(short, b, at, 8);
        s.define(exact, b, at, 8);
    });
    let raw = String::from_utf8_lossy(&bytes[20..60]).into_owned();

    assert!(raw.starts_with("/4"), "{raw:?}");
    let t = read(&bytes);
    let names: Vec<_> = t.sections.iter().map(|s| s.name.as_str()).collect();

    assert_eq!(
        names,
        [
            ".debug_abbrev",
            ".a_rather_long_section_name",
            ".debug_line"
        ]
    );
    assert_eq!(
        t.symbol("a_symbol_with_a_name_much_longer_than_eight")
            .value,
        0
    );
    assert_eq!(t.symbol("exactly8").section, 2);
    assert_eq!(t.symbol("short").section, 2);
    let file = object::File::parse(&*bytes).unwrap();

    assert!(
        file.section_by_name(".a_rather_long_section_name")
            .is_some()
    );
    assert!(
        file.symbols()
            .any(|s| s.name() == Ok("a_symbol_with_a_name_much_longer_than_eight"))
    );
    readobj("quiet-long", &["--all"], &bytes);
}

#[test]
fn more_than_65535_relocations_use_the_overflow_flag() {
    const COUNT: u32 = 70_000;

    for machine in [Machine::X64, Machine::A64] {
        let bytes = write(&format!("overflow-{machine:?}"), spec(machine), |s| {
            let data = s.section(SectionKind::Data, 8);
            let target = s.symbol("target", Binding::Global, SymKind::Data);

            s.append(data, &vec![0; COUNT as usize * 8], 8);
            s.define(target, data, 0, 8);

            for i in 0..COUNT {
                s.reloc(
                    data,
                    u64::from(i) * 8,
                    RelocKind::Abs64,
                    RelocTarget::Sym(target),
                    i64::from(i),
                );
            }
        });
        let t = read(&bytes);
        let data = t.section(".data");

        assert_eq!(data.characteristics & 0x0100_0000, 0x0100_0000);
        assert_eq!(data.relocs.len(), COUNT as usize);
        let ty = if machine == Machine::X64 {
            1
        } else {
            14
        };

        assert_eq!(
            data.relocs[69_999],
            (69_999 * 8, t.symbol("target").index as u32, ty)
        );
        assert_eq!(word(&data.data, 69_999 * 8), 69_999);
        // The raw table: 0xffff in the header, the count plus one in the first record.
        assert_eq!(u16::from_le_bytes([bytes[20 + 32], bytes[20 + 33]]), 0xffff);

        let file = object::File::parse(&*bytes).unwrap();
        let sec = file.section_by_name(".data").unwrap();

        assert_eq!(sec.relocations().count(), COUNT as usize);

        let text = readobj("overflow", &["--relocations"], &bytes);

        assert_eq!(
            text.lines().filter(|l| l.contains(" target")).count(),
            COUNT as usize
        );
    }
}

#[test]
fn only_referenced_undefined_symbols_are_written() {
    let bytes = write("undefined", spec(Machine::X64), |s| {
        let text = s.section(SectionKind::Text, 16);
        let used = s.symbol("used_extern", Binding::Global, SymKind::Func);
        let _unused = s.symbol("unused_extern", Binding::Global, SymKind::Func);
        let _unused_weak = s.symbol("unused_weak", Binding::Weak, SymKind::Func);
        let used_weak = s.symbol("used_weak", Binding::Weak, SymKind::Func);
        let defined = s.symbol("defined_but_alone", Binding::Global, SymKind::Func);
        let local = s.local_symbols(
            3,
            SymKind::Func,
            Box::new(|i, o| o.push_str(&format!("l{i}"))),
        );

        s.append(text, &[0xe8, 0, 0, 0, 0, 0xe8, 0, 0, 0, 0, 0xc3], 16);
        s.define(defined, text, 0, 11);
        s.define(local, text, 4, 1);
        s.reloc(text, 1, RelocKind::X64Plt32, RelocTarget::Sym(used), -4);
        s.reloc(
            text,
            6,
            RelocKind::X64Plt32,
            RelocTarget::Sym(used_weak),
            -4,
        );
    });
    let t = read(&bytes);
    let names: Vec<_> = t.symbols.iter().map(|s| s.name.as_str()).collect();

    assert_eq!(
        names,
        [
            ".text",
            "l0",
            "used_extern",
            "used_weak",
            ".weak.used_weak.default.defined_but_alone",
            "defined_but_alone",
        ]
    );
    // An undefined weak symbol falls back to the absolute address zero.
    let default = t.symbol(".weak.used_weak.default.defined_but_alone");

    assert_eq!((default.section, default.value, default.class), (-1, 0, 2));
    assert_eq!(t.symbol("used_extern").section, 0);
}

#[test]
fn errors_name_what_is_wrong() {
    let fails = |name: &str, machine: Machine, script: &dyn Fn(&mut dyn ObjectSink<'_>)| {
        let (dir, scratch, out) = dir(name);
        let mut sink = jaic_object::create(spec(machine), &scratch).unwrap();

        script(&mut *sink);
        let err = sink.finish(&out).unwrap_err();

        std::fs::remove_dir_all(&dir).unwrap();
        err
    };

    // No GOT in COFF.
    let err = fails("got", Machine::X64, &|s| {
        let t = s.section(SectionKind::Text, 1);
        let x = s.symbol("x", Binding::Global, SymKind::Data);

        s.append(t, &[0; 8], 1);
        s.reloc(t, 0, RelocKind::X64GotPcRel, RelocTarget::Sym(x), -4);
    });

    assert!(matches!(err, ObjectError::NoRelocation { .. }), "{err}");
    let err = fails("elf-kind", Machine::A64, &|s| {
        let t = s.section(SectionKind::Text, 1);
        let x = s.symbol("x", Binding::Global, SymKind::Data);

        s.append(t, &[0; 8], 1);
        s.reloc(t, 0, RelocKind::A64GotPage21, RelocTarget::Sym(x), 0);
    });

    assert!(matches!(err, ObjectError::NoRelocation { .. }), "{err}");

    // A local that is used but never defined.
    let err = fails("undef-local", Machine::X64, &|s| {
        let t = s.section(SectionKind::Text, 1);
        let x = s.symbol("nowhere", Binding::Local, SymKind::Data);

        s.append(t, &[0; 8], 1);
        s.reloc(t, 0, RelocKind::Abs64, RelocTarget::Sym(x), 0);
    });

    assert!(
        matches!(&err, ObjectError::Undefined(n) if n == "nowhere"),
        "{err}"
    );

    // A value that does not fit: a branch 2^27 bytes away, a 16-bit field with an addend, an
    // addend on `adrp`, an addend beyond 32 bits, a pc-relative field out of range.
    let far = |s: &mut dyn ObjectSink<'_>| {
        let t = s.section(SectionKind::Text, 4);
        let f = s.symbol("f", Binding::Local, SymKind::Func);

        s.append(t, &[0; 8], 4);
        s.append_zero(t, 1 << 27, 4);
        s.define(f, t, 1 << 27, 4);
        s.reloc(t, 0, RelocKind::A64Call26, RelocTarget::Sym(f), 0);
    };

    assert!(matches!(
        fails("far", Machine::A64, &far),
        ObjectError::OutOfRange { .. }
    ));
    let bad = [
        (Machine::X64, RelocKind::CoffSection16, 1),
        (Machine::A64, RelocKind::A64Page21, 8),
        (Machine::A64, RelocKind::A64Call26, 4),
        (Machine::X64, RelocKind::Abs32, 1 << 33),
        (Machine::X64, RelocKind::Rel32, 1 << 33),
    ];

    for (i, (machine, kind, addend)) in bad.into_iter().enumerate() {
        let err = fails(&format!("range-{i}"), machine, &|s| {
            let t = s.section(SectionKind::Text, 4);
            let x = s.symbol("x", Binding::Global, SymKind::Data);

            s.append(t, &[0; 8], 4);
            s.reloc(t, 0, kind, RelocTarget::Sym(x), addend);
        });

        assert!(
            matches!(err, ObjectError::OutOfRange { .. }),
            "{kind:?}: {err}"
        );
    }

    // Bytes that are not in the object.
    let err = fails("bss", Machine::X64, &|s| {
        let b = s.section(SectionKind::Bss, 8);
        let x = s.symbol("x", Binding::Global, SymKind::Data);

        s.append_zero(b, 8, 8);
        s.reloc(b, 0, RelocKind::Abs64, RelocTarget::Sym(x), 0);
    });

    assert!(matches!(err, ObjectError::OutOfRange { .. }), "{err}");
}

#[test]
fn drectve_and_named_sections_have_their_flags() {
    let bytes = write("flags", spec(Machine::X64), |s| {
        let d = s.section(SectionKind::Directives, 1);
        let custom = s.section(
            SectionKind::Named {
                name: ".CRT$XCU",
                code: false,
                writable: false,
            },
            8,
        );
        let code = s.section(
            SectionKind::Named {
                name: ".mycode",
                code: true,
                writable: false,
            },
            4,
        );
        let eh = s.section(SectionKind::Pdata, 4);
        let x = s.section(SectionKind::Xdata, 4);
        let ty = s.section(SectionKind::CodeViewTypes, 1);

        s.append(d, b" /DEFAULTLIB:\"libcmt\" /ALTERNATENAME:a=b", 1);
        s.append(custom, &[0; 8], 8);
        s.append(code, &[0xc3; 4], 4);
        s.append(eh, &[0; 12], 4);
        s.append(x, &[0; 8], 4);
        s.append(ty, &[4, 0, 0, 0], 1);
        // Asking again gives the same section and keeps the larger alignment.
        assert_eq!(s.section(SectionKind::Xdata, 8), x);
    });
    let t = read(&bytes);
    let flags = |n: &str| t.section(n).characteristics;

    assert_eq!(flags(".drectve"), 0x0010_0a00);
    assert_eq!(flags(".CRT$XCU"), 0x4040_0040);
    assert_eq!(flags(".mycode"), 0x6030_0020);
    assert_eq!(flags(".pdata"), 0x4030_0040);
    assert_eq!(flags(".xdata"), 0x4040_0040);
    assert_eq!(flags(".debug$T"), DEBUG);
    assert_eq!(&t.section(".drectve").data[..9], b" /DEFAULT");
    readobj("quiet-flags", &["--all"], &bytes);
}

#[test]
fn zero_fill_and_empty_sections_write_no_bytes() {
    let bytes = write("zero", spec(Machine::A64), |s| {
        let d = s.section(SectionKind::Data, 16);
        let t = s.section(SectionKind::Text, 4);
        let b = s.section(SectionKind::Bss, 8);

        assert_eq!(s.append(d, &[1], 1), 0);
        assert_eq!(s.append_zero(d, 3, 1), 1);
        assert_eq!(s.append(d, &[9], 8), 8);
        assert_eq!(s.append_zero(b, 100, 64), 0);
        assert_eq!(s.append_zero(b, 4, 4), 100);
        let _ = t;
    });
    let t = read(&bytes);

    assert_eq!(t.section(".data").data, [1, 0, 0, 0, 0, 0, 0, 0, 9]);
    assert_eq!((t.section(".bss").size, t.section(".text").size), (104, 0));
    assert_eq!(
        t.section(".data").characteristics >> 20 & 0xf,
        5,
        "16-byte alignment"
    );
    assert_eq!(
        t.section(".bss").characteristics >> 20 & 0xf,
        7,
        "64-byte alignment"
    );
    readobj("quiet-zero", &["--all"], &bytes);
}

#[test]
fn an_unwind_writer_works_through_local_symbols() {
    use jaic_object::FrameDesc;

    for machine in [Machine::X64, Machine::A64] {
        let frames: Vec<FrameDesc> = [0u32, 16, 4096]
            .iter()
            .map(|&size| FrameDesc {
                func: SymId(0),
                code_len: 64,
                after_push: if machine == Machine::X64 {
                    1
                } else {
                    4
                },
                after_set_fp: if machine == Machine::X64 {
                    4
                } else {
                    8
                },
                prologue_len: if machine == Machine::X64 {
                    8
                } else {
                    16
                },
                frame_size: size,
                saved: Vec::new(),
                frameless: false,
                epilogues: Vec::new(),
            })
            .collect();
        let bytes = write(&format!("unwind-{machine:?}"), spec(machine), |s| {
            let text = s.section(SectionKind::Text, 16);
            let mut writer = jaic_object::unwind_writer(s.spec()).unwrap().unwrap();

            for (i, frame) in frames.iter().enumerate() {
                let sym = s.symbol(&format!("f{i}"), Binding::Global, SymKind::Func);
                let at = s.append(text, &[0; 64], 16);

                s.define(sym, text, at, 64);
                writer.function(&FrameDesc {
                    func: sym,
                    ..frame.clone()
                });
            }

            writer.finish(s).unwrap();
        });
        let t = read(&bytes);
        let pdata = t.section(".pdata");

        // Every function has a record (some arm64 frames pack their unwind data in the word).
        assert!(!pdata.relocs.is_empty());

        for r in &pdata.relocs {
            assert_eq!(
                r.2,
                if machine == Machine::X64 {
                    3
                } else {
                    2
                },
                "ADDR32NB"
            );
        }

        assert!(
            pdata
                .relocs
                .iter()
                .any(|r| t.name_at(r.1).starts_with(".Lunwind."))
                || machine == Machine::A64
        );
        let text = readobj(&format!("unwind-{machine:?}"), &["--unwind"], &bytes);

        // x64 prints `StartAddress`, arm64 `Function`.
        assert!(text.contains(": f0") && text.contains(": f2"), "{text}");
    }
}
