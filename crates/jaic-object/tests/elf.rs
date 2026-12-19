//! Ours: the ELF writer's objects read back, through the `object` crate and `llvm-readobj`, as
//! the sink calls said: every section kind, binding and relocation kind, in-place resolution,
//! function sections, extended section numbering, errors and the scratch files.
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 ELF"
)]

mod elf_script;

use std::process::Command;

use elf_script::read::read;
use elf_script::{common, dir, fill, scratch_is_clean, spec, write};
use jaic_object::{
    Binding, Machine, ObjectError, RelocKind, RelocTarget, SectionKind, SymId, SymKind,
};
use object::{Object, ObjectSection, ObjectSymbol};

fn readobj_path() -> std::path::PathBuf {
    test_support::toolchain::llvm_tool("llvm-readobj").unwrap_or_else(|e| panic!("{e}"))
}

/// `llvm-readobj --all` over `bytes` says nothing on stderr and no warning on stdout.
fn readobj_is_quiet(name: &str, bytes: &[u8]) {
    let (dir, ..) = dir(name);
    let path = dir.join("x.o");

    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(readobj_path())
        .arg("--all")
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("llvm-readobj could not run: {e}"));

    assert!(out.status.success());
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    assert!(stderr.is_empty(), "{stderr}");
    assert!(!stdout.contains("warning"), "{stdout}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_section_kind_binding_and_symbol_reads_back() {
    for machine in [Machine::X64, Machine::A64] {
        let bytes = write(&format!("common-{machine:?}"), spec(machine, false), common);
        let t = read(&bytes, |_| true);
        let names: Vec<_> = t.sections.keys().map(String::as_str).collect();

        assert_eq!(
            names,
            [
                ".bss",
                ".custom",
                ".data",
                ".data.rel.ro",
                ".debug_abbrev",
                ".debug_info",
                ".debug_str",
                ".eh_frame",
                ".mycode",
                ".note.GNU-stack",
                ".rodata",
                ".text"
            ]
        );
        // type, flags, alignment, size
        let sec = |n: &str| {
            let s = &t.sections[n];

            (s.0, s.1, s.2, s.3)
        };
        let eh = if machine == Machine::X64 {
            0x7000_0001
        } else {
            1
        };

        assert_eq!(sec(".text"), (1, 0b110, 16, 96));
        assert_eq!(sec(".rodata"), (1, 0b010, 8, 16));
        assert_eq!(sec(".data.rel.ro"), (1, 0b011, 8, 24));
        assert_eq!(sec(".data"), (1, 0b011, 8, 24));
        assert_eq!(sec(".bss"), (8, 0b011, 32, 48));
        assert_eq!(sec(".debug_info"), (1, 0, 1, 16));
        assert_eq!(sec(".eh_frame"), (eh, 0b010, 8, 24));
        assert_eq!(sec(".custom"), (1, 0b011, 8, 8));
        assert_eq!(sec(".mycode"), (1, 0b110, 4, 4));
        assert_eq!(sec(".note.GNU-stack"), (1, 0, 1, 0));
        assert!(t.sections[".bss"].4.is_empty());

        // name, bind, type, other, section, value, size
        let sym = |n: &str| t.symbols.iter().find(|s| s.0 == n).unwrap().clone();
        let at = |n: &str, bind, ty, other, sec: &str, value, size| {
            assert_eq!(
                sym(n),
                (n.to_string(), bind, ty, other, sec.to_string(), value, size)
            );
        };

        at("f1", 1, 2, 0, ".text", 0, 16);
        at("f2", 0, 2, 0, ".text", 16, 16);
        at("f3_hidden", 1, 2, 2, ".text", 32, 16);
        at("weakf", 2, 2, 0, ".text", 48, 16);
        at("fn_0", 0, 2, 0, ".text", 64, 16);
        at("fn_1", 0, 2, 0, ".text", 80, 16);
        at("ext", 1, 0, 0, "", 0, 0);
        at("ro_table", 1, 1, 0, ".rodata", 0, 16);
        at("ro local", 0, 1, 0, ".rodata", 8, 8);
        at("vtable", 1, 1, 2, ".data.rel.ro", 0, 24);
        at("bss_buf", 1, 1, 0, ".bss", 0, 40);
        at("bss_small", 0, 1, 0, ".bss", 40, 8);
        assert_eq!(t.symbols.len(), 14);

        // Locals come first, and `sh_info` of `.symtab` is the first global.
        let file = object::File::parse(&*bytes).unwrap();
        let globals: Vec<bool> = file
            .symbols()
            .map(|s| s.is_global() || s.is_weak())
            .collect();
        let first = globals.iter().position(|g| *g).unwrap();

        assert!(globals[first..].iter().all(|g| *g));
        readobj_is_quiet(&format!("quiet-common-{machine:?}"), &bytes);
    }
}

#[test]
fn x64_in_place_and_kept_relocations() {
    let bytes = write("inplace-x64", spec(Machine::X64, false), common);
    let t = read(&bytes, |_| true);
    let text = &t.sections[".text"].4;
    let word = |at: usize| i32::from_le_bytes(text[at..at + 4].try_into().unwrap());

    // f1+4 -> f2 (local, same section): 16 - 4. f2+0 -> f3 (hidden): 32 - 16. f2+4 -> fn_0 + 4.
    assert_eq!(word(4), 12);
    assert_eq!(word(16), 16);
    assert_eq!(word(20), 64 + 4 - 20);
    // The rest are records: the weak symbol, the external, the absolute fields.
    let offsets: Vec<u64> = t.relocs[".text"].iter().map(|r| r.0).collect();

    assert_eq!(offsets, [8, 12, 24, 28]);
}

#[test]
fn a64_branches_are_patched_in_place() {
    let bytes = write("a64-branch", spec(Machine::A64, false), |s| {
        let text = s.section(SectionKind::Text, 4);
        let main = s.symbol("main", Binding::Global, SymKind::Func);
        let hidden = s.symbol("hid", Binding::Hidden, SymKind::Func);
        let far = s.symbol("far", Binding::Global, SymKind::Func);
        let bl = 0x9400_0000u32.to_le_bytes();
        let b = 0x1400_0000u32.to_le_bytes();
        // bl hid ; b hid ; bl far ; ret
        let mut code = Vec::new();

        for w in [bl, b, bl, 0xd65f_03c0u32.to_le_bytes()] {
            code.extend(w);
        }

        let at = s.append(text, &code, 4);

        s.define(main, text, at, 16);
        let at = s.append(text, &0xd65f_03c0u32.to_le_bytes(), 4);

        s.define(hidden, text, at, 4);
        s.reloc(text, 0, RelocKind::A64Call26, RelocTarget::Sym(hidden), 0);
        s.reloc(text, 4, RelocKind::A64Jump26, RelocTarget::Sym(hidden), 0);
        s.reloc(text, 8, RelocKind::A64Call26, RelocTarget::Sym(far), 0);
    });
    let t = read(&bytes, |_| true);
    let word =
        |at: usize| u32::from_le_bytes(t.sections[".text"].4[at..at + 4].try_into().unwrap());

    // The target is 16, 12 and 8 bytes ahead of the three instructions.
    assert_eq!(word(0), 0x9400_0000 | 4);
    assert_eq!(word(4), 0x1400_0000 | 3);
    assert_eq!(word(8), 0x9400_0000);
    assert_eq!(
        t.relocs[".text"],
        [(8, object::elf::R_AARCH64_CALL26, "sym:far".into(), 0)]
    );
    readobj_is_quiet("quiet-branch", &bytes);
}

/// One field of every kind a machine has, against an external symbol and a section.
fn every_kind(machine: Machine) -> Vec<(RelocKind, u32)> {
    use object::elf::*;

    match machine {
        Machine::X64 => vec![
            (RelocKind::Abs64, R_X86_64_64),
            (RelocKind::Abs32, R_X86_64_32),
            (RelocKind::Rel32, R_X86_64_PC32),
            (RelocKind::X64Pc32, R_X86_64_PC32),
            (RelocKind::X64Plt32, R_X86_64_PLT32),
            (RelocKind::X64GotPcRel, R_X86_64_GOTPCREL),
        ],
        _ => vec![
            (RelocKind::Abs64, R_AARCH64_ABS64),
            (RelocKind::Abs32, R_AARCH64_ABS32),
            (RelocKind::Rel32, R_AARCH64_PREL32),
            (RelocKind::A64Call26, R_AARCH64_CALL26),
            (RelocKind::A64Jump26, R_AARCH64_JUMP26),
            (RelocKind::A64Page21, R_AARCH64_ADR_PREL_PG_HI21),
            (
                RelocKind::A64PageOff12 {
                    scale: 1,
                },
                R_AARCH64_ADD_ABS_LO12_NC,
            ),
            (
                RelocKind::A64PageOff12 {
                    scale: 2,
                },
                R_AARCH64_LDST16_ABS_LO12_NC,
            ),
            (
                RelocKind::A64PageOff12 {
                    scale: 4,
                },
                R_AARCH64_LDST32_ABS_LO12_NC,
            ),
            (
                RelocKind::A64PageOff12 {
                    scale: 8,
                },
                R_AARCH64_LDST64_ABS_LO12_NC,
            ),
            (
                RelocKind::A64PageOff12 {
                    scale: 16,
                },
                R_AARCH64_LDST128_ABS_LO12_NC,
            ),
            (RelocKind::A64GotPage21, R_AARCH64_ADR_GOT_PAGE),
            (RelocKind::A64GotPageOff12, R_AARCH64_LD64_GOT_LO12_NC),
        ],
    }
}

#[test]
fn every_relocation_kind_maps_to_its_elf_type() {
    for machine in [Machine::X64, Machine::A64] {
        let kinds = every_kind(machine);
        let bytes = write(&format!("kinds-{machine:?}"), spec(machine, false), |s| {
            let text = s.section(SectionKind::Text, 16);
            let other = s.section(SectionKind::Data, 8);
            let ext = s.symbol("ext", Binding::Global, SymKind::Func);

            s.append(other, &[0; 8], 8);
            s.append(text, &fill(0, 8 * kinds.len()), 16);

            for (i, (kind, _)) in kinds.iter().enumerate() {
                s.reloc(
                    text,
                    8 * i as u64,
                    *kind,
                    RelocTarget::Sym(ext),
                    i as i64 - 4,
                );
                s.reloc(
                    text,
                    8 * i as u64 + 4,
                    *kind,
                    RelocTarget::Section(other),
                    12,
                );
            }
        });
        let t = read(&bytes, |_| true);
        let mut want = Vec::new();

        for (i, (_, ty)) in kinds.iter().enumerate() {
            want.push((8 * i as u64, *ty, "sym:ext".to_string(), i as i64 - 4));
            want.push((8 * i as u64 + 4, *ty, "sec:.data+12".to_string(), 0));
        }

        assert_eq!(t.relocs[".text"], want);
        // The addend of a section reference is stored, not folded.
        let file = object::File::parse(&*bytes).unwrap();
        let text = file.section_by_name(".text").unwrap();

        assert!(text.relocations().any(|(_, r)| r.addend() == 12));
        readobj_is_quiet(&format!("quiet-kinds-{machine:?}"), &bytes);
    }
}

/// The error `finish` gives for one reloc of `kind` on `machine`.
fn finish_error(machine: Machine, kind: RelocKind) -> ObjectError {
    let (dir, scratch, out) =
        dir(&format!("err-{machine:?}-{kind:?}").replace([' ', '{', '}', ':'], ""));
    let mut sink = jaic_object::create(spec(machine, false), &scratch).unwrap();
    let text = sink.section(SectionKind::Text, 4);
    let sym = sink.symbol("s", Binding::Global, SymKind::Func);

    sink.append(text, &[0; 8], 4);
    sink.reloc(text, 0, kind, RelocTarget::Sym(sym), 0);
    let error = sink.finish(&out).unwrap_err();

    std::fs::remove_dir_all(&dir).unwrap();
    error
}

#[test]
fn a_kind_without_a_mapping_is_no_relocation() {
    let foreign = [
        (Machine::X64, RelocKind::A64Call26),
        (
            Machine::X64,
            RelocKind::A64PageOff12 {
                scale: 1,
            },
        ),
        (Machine::X64, RelocKind::CoffImageRel32),
        (Machine::X64, RelocKind::WasmFuncIndexLeb),
        (Machine::A64, RelocKind::X64Pc32),
        (Machine::A64, RelocKind::X64Plt32),
        (Machine::A64, RelocKind::X64GotPcRel),
        (Machine::A64, RelocKind::CoffSecRel32),
        (
            Machine::A64,
            RelocKind::A64PageOff12 {
                scale: 3,
            },
        ),
        (Machine::A64, RelocKind::WasmMemAddrI64),
    ];

    for (machine, kind) in foreign {
        match finish_error(machine, kind) {
            ObjectError::NoRelocation {
                kind: k,
                machine: m,
                ..
            } => assert_eq!((k, m), (kind, machine)),
            other => panic!("{machine:?} {kind:?}: {other:?}"),
        }
    }
}

#[test]
fn alignment_padding_and_bss_sizes() {
    let bytes = write("align", spec(Machine::X64, false), |s| {
        let data = s.section(SectionKind::Data, 1);

        assert_eq!(s.append(data, &[1], 1), 0);
        assert_eq!(s.append(data, &[2, 2], 2), 2);
        assert_eq!(s.append(data, &[3; 3], 8), 8);
        assert_eq!(s.append_zero(data, 5, 16), 16);
        assert_eq!(s.section(SectionKind::Data, 4), data);

        let bss = s.section(SectionKind::Bss, 1);

        assert_eq!(s.append_zero(bss, 3, 1), 0);
        assert_eq!(s.append_zero(bss, 1 << 40, 64), 64);
        assert_eq!(s.append(bss, &[9; 4], 4), (64 + (1 << 40)));
    });
    let t = read(&bytes, |_| true);
    let data = &t.sections[".data"];

    assert_eq!(data.2, 16);
    assert_eq!(data.3, 21);
    assert_eq!(
        &data.4[..],
        &[
            1, 0, 2, 2, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]
    );
    assert_eq!(t.sections[".bss"].3, 64 + (1 << 40) + 4);
    assert_eq!(t.sections[".bss"].2, 64);
}

#[test]
fn a_local_symbol_never_defined_is_an_error_and_only_when_used() {
    let (dir, scratch, out) = dir("undefined");
    let mut sink = jaic_object::create(spec(Machine::X64, false), &scratch).unwrap();
    let data = sink.section(SectionKind::Data, 8);
    let run = sink.local_symbols(
        2,
        SymKind::Data,
        Box::new(|i, out| out.push_str(&format!("L{i}"))),
    );

    sink.append(data, &[0; 8], 8);
    sink.define(run, data, 0, 8);
    // `L1` is never defined but never named either: no error.
    sink.reloc(data, 0, RelocKind::Abs64, RelocTarget::Sym(run), 0);
    sink.finish(&out).unwrap();
    let mut sink = jaic_object::create(spec(Machine::X64, false), &scratch).unwrap();
    let data = sink.section(SectionKind::Data, 8);
    let run = sink.local_symbols(
        2,
        SymKind::Data,
        Box::new(|i, out| out.push_str(&format!("L{i}"))),
    );

    sink.append(data, &[0; 8], 8);
    sink.define(run, data, 0, 8);
    sink.reloc(
        data,
        0,
        RelocKind::Abs64,
        RelocTarget::Sym(SymId(run.0 + 1)),
        0,
    );

    match sink.finish(&out) {
        Err(ObjectError::Undefined(name)) => assert_eq!(name, "L1"),
        other => panic!("{other:?}"),
    }

    assert!(scratch_is_clean(&scratch));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn local_names_are_asked_for_only_when_written() {
    use std::cell::RefCell;

    let asked = RefCell::new(Vec::new());
    let (dir, scratch, out) = dir("names");
    let mut sink = jaic_object::create(spec(Machine::X64, false), &scratch).unwrap();
    let text = sink.section(SectionKind::Text, 1);
    let run = sink.local_symbols(
        4,
        SymKind::Func,
        Box::new(|i, out| {
            asked.borrow_mut().push(i);
            out.push_str(&format!("fn{i}"));
        }),
    );

    sink.append(text, &[0xc3; 3], 1);
    sink.define(SymId(run.0 + 1), text, 0, 1);
    sink.define(SymId(run.0 + 3), text, 1, 1);
    sink.finish(&out).unwrap();
    assert_eq!(asked.into_inner(), [1, 3]);
    let t = read(&std::fs::read(&out).unwrap(), |_| true);

    assert_eq!(
        t.symbols.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
        ["fn1", "fn3"]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dropping_a_sink_removes_its_scratch_files() {
    let (dir, scratch, _) = dir("drop");
    let mut sink = jaic_object::create(spec(Machine::X64, false), &scratch).unwrap();
    let text = sink.section(SectionKind::Text, 1);
    let sym = sink.symbol("x", Binding::Global, SymKind::Func);

    sink.append(text, &[1; 100], 1);
    sink.reloc(text, 0, RelocKind::Abs32, RelocTarget::Sym(sym), 0);
    assert!(!scratch_is_clean(&scratch));
    drop(sink);
    assert!(scratch_is_clean(&scratch));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn function_sections_make_one_section_per_function() {
    let bytes = write("fsec", spec(Machine::X64, true), |s| {
        let text = s.section(SectionKind::Text, 16);
        let a = s.symbol("a", Binding::Global, SymKind::Func);
        let b = s.local_symbols(1, SymKind::Func, Box::new(|_, out| out.push_str("b.local")));
        let a_at = s.append(text, &[0xe8, 0, 0, 0, 0, 0xc3], 16);
        let b_at = s.append(text, &[0xc3], 16);

        s.define(a, text, a_at, 6);
        s.define(b, text, b_at, 1);
        // `a` calls `b`: a record, since `b` is in another section.
        s.reloc(text, 1, RelocKind::X64Plt32, RelocTarget::Sym(b), -4);
    });
    let t = read(&bytes, |_| true);

    assert_eq!(t.sections[".text.a"].4, [0xe8, 0, 0, 0, 0, 0xc3]);
    assert_eq!(t.sections[".text.b.local"].4, [0xc3]);
    assert_eq!(t.sections[".text.a"].2, 16);
    assert!(!t.sections.contains_key(".text"));
    assert_eq!(
        t.relocs[".text.a"],
        [(
            1,
            object::elf::R_X86_64_PLT32,
            "sec:.text.b.local+-4".into(),
            0
        )]
    );
    assert!(
        t.symbols
            .contains(&("a".into(), 1, 2, 0, ".text.a".into(), 0, 6))
    );
    assert!(
        t.symbols
            .contains(&("b.local".into(), 0, 2, 0, ".text.b.local".into(), 0, 1))
    );
    readobj_is_quiet("quiet-fsec", &bytes);
}

#[test]
fn more_than_65000_sections_use_extended_numbering() {
    const N: u32 = 70_000;

    let bytes = write("wide", spec(Machine::X64, true), |s| {
        let text = s.section(SectionKind::Text, 1);
        let run = s.local_symbols(
            N,
            SymKind::Func,
            Box::new(|i, out| out.push_str(&format!("f{i}"))),
        );
        let main = s.symbol("main", Binding::Global, SymKind::Func);

        for i in 0..N {
            let at = s.append(text, &[0xc3, 0, 0, 0, 0], 1);

            s.define(SymId(run.0 + i), text, at, 5);
        }

        let at = s.append(text, &[0xe8, 0, 0, 0, 0], 1);

        s.define(main, text, at, 5);
        s.reloc(
            text,
            at + 1,
            RelocKind::X64Plt32,
            RelocTarget::Sym(SymId(run.0 + N - 1)),
            -4,
        );
    });
    let file = object::File::parse(&*bytes).unwrap();

    assert!(file.sections().count() > 70_000);
    let last = file.section_by_name(".text.f69999").unwrap();

    assert_eq!(last.data().unwrap(), [0xc3, 0, 0, 0, 0]);
    let main = file.symbol_by_name("main").unwrap();
    let section = file
        .section_by_index(main.section_index().unwrap())
        .unwrap();

    assert_eq!(section.name().unwrap(), ".text.main");
    let (_, rel) = section.relocations().next().unwrap();
    let object::RelocationTarget::Symbol(target) = rel.target() else {
        panic!()
    };

    assert_eq!(
        file.symbol_by_index(target).unwrap().name().unwrap(),
        "f69999"
    );
    readobj_is_quiet("quiet-wide", &bytes);
}

#[test]
fn only_x64_and_arm64_have_an_elf_writer() {
    let (dir, scratch, _) = dir("wasm");
    let Err(error) = jaic_object::create(spec(Machine::Wasm32, false), &scratch) else {
        panic!("a wasm ELF writer exists")
    };

    assert!(error.to_string().contains("Wasm32"), "{error}");
    std::fs::remove_dir_all(&dir).unwrap();
}
