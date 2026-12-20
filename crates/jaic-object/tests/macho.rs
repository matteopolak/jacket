//! Ours: the Mach-O writer's objects read back, through the `object` crate, a reader written from
//! the format and `llvm-objdump`/`llvm-readobj`, as the sink calls said: every section kind,
//! binding and relocation kind, in-place resolution, addresses in debug sections, errors and the
//! scratch files.
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 Mach-O"
)]

mod macho_script;

use std::process::Command;

use jaic_object::{
    Binding, Machine, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind,
};
use macho_script::read::{Tables, read};
use macho_script::{common, dir, llvm_tool, scratch_is_clean, spec, write};
use object::{Object, ObjectSection, ObjectSymbol};

const TEXT: &str = "__TEXT,__text";

fn word(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn common_object(machine: Machine) -> Vec<u8> {
    write(
        &format!("common-{machine:?}"),
        spec(machine, Some((12, 3))),
        |s| common(s, machine, false),
    )
}

/// An llvm tool over `bytes`, which must say nothing on stderr.
fn llvm(name: &str, tool: &str, args: &[&str], bytes: &[u8]) -> String {
    let (dir, ..) = dir(name);
    let path = dir.join("x.o");

    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(llvm_tool(tool))
        .args(args)
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("{tool} is needed ({e}); apt install llvm-23"));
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

#[test]
fn every_section_kind_binding_and_symbol_reads_back() {
    for machine in [Machine::X64, Machine::A64] {
        let bytes = common_object(machine);
        let t = read(&bytes, |_| true);
        let (cpu, sub) = if machine == Machine::X64 {
            (0x0100_0007, 3)
        } else {
            (0x0100_000c, 0)
        };

        // The header: an object, no flags, four commands (segment, build version, symtab,
        // dysymtab), the unnamed segment of an object.
        assert_eq!(t.header, (cpu, sub, 1, 0, 4));
        assert_eq!(t.commands, [0x19, 0x32, 0x2, 0xb]);
        assert_eq!(t.build, Some((1, 12 << 16 | 3 << 8, 0)));
        assert_eq!(t.segment.4, "");

        // Sections in creation order, the zero-fill one last, with the flags of the format.
        let names: Vec<_> = t.order.iter().map(String::as_str).collect();

        assert_eq!(
            names,
            [
                TEXT,
                "__TEXT,__const",
                "__DATA,__const",
                "__DATA,__data",
                "__DWARF,__debug_info",
                "__DWARF,__debug_abbrev",
                "__DWARF,__debug_str",
                "__TEXT,__eh_frame",
                "__DATA,__custom",
                "__DATA,__bss"
            ]
        );
        let sec = |n: &str| {
            let s = &t.sections[n];

            (s.addr, s.size, s.align, s.flags)
        };

        assert_eq!(sec(TEXT), (0, 128, 4, 0x8000_0400));
        assert_eq!(sec("__TEXT,__const"), (128, 32, 3, 0));
        assert_eq!(sec("__DATA,__const"), (160, 24, 3, 0));
        assert_eq!(sec("__DATA,__data"), (184, 24, 3, 0));
        assert_eq!(sec("__DWARF,__debug_info"), (208, 16, 0, 0x0200_0000));
        assert_eq!(sec("__DWARF,__debug_abbrev"), (224, 6, 0, 0x0200_0000));
        assert_eq!(sec("__DWARF,__debug_str"), (230, 12, 0, 0x0200_0000));
        assert_eq!(sec("__TEXT,__eh_frame"), (248, 24, 3, 0x6800_000b));
        assert_eq!(sec("__DATA,__custom"), (272, 8, 3, 0));
        assert_eq!(sec("__DATA,__bss"), (288, 48, 5, 1));
        assert!(t.sections["__DATA,__bss"].bytes.is_empty());
        assert_eq!(t.sections["__DATA,__bss"].offset, 0);

        // The segment covers everything; the file has bytes up to the last section with some.
        assert_eq!(t.segment.0, 0);
        assert_eq!(t.segment.1, 336);
        assert_eq!(t.segment.3, 280);

        // The file offset of a section is the segment's plus its address.
        for (name, s) in &t.sections {
            if s.flags & 0xff != 1 {
                assert_eq!(u64::from(s.offset), t.segment.2 + s.addr, "{name}");
            }
        }

        // name, type, section, description, value
        let sym = |n: &str| t.symbols.iter().find(|s| s.name == n).unwrap().clone();
        let at = |n: &str, ty, sect: &str, desc, value| {
            let s = sym(n);

            assert_eq!(
                (s.ty, s.sect.as_str(), s.desc, s.value),
                (ty, sect, desc, value),
                "{n}"
            );
        };

        at("_f1", 0x0f, TEXT, 0, 0);
        at("_f2", 0x0e, TEXT, 0, 48);
        at("_f3_hidden", 0x1f, TEXT, 0, 64);
        at("_weakf", 0x0f, TEXT, 0x80, 80);
        at("_fn_0", 0x0e, TEXT, 0, 96);
        at("_fn_1", 0x0e, TEXT, 0, 112);
        at("_ext", 0x01, "", 0, 0);
        at("_ro_table", 0x0f, "__TEXT,__const", 0, 128);
        at("_ro local", 0x0e, "__TEXT,__const", 0, 136);
        at("_vtable", 0x1f, "__DATA,__const", 0, 160);
        at("_d_global", 0x0f, "__DATA,__data", 0, 184);
        at("_d_local", 0x0e, "__DATA,__data", 0, 200);
        at("_bss_buf", 0x0f, "__DATA,__bss", 0, 288);
        at("_bss_small", 0x0e, "__DATA,__bss", 0, 328);
        assert_eq!(t.symbols.len(), 14);

        // Locals, then the external definitions, then the undefined symbols, as `LC_DYSYMTAB`
        // says, each by symbol number.
        assert_eq!(t.dysymtab, [0, 6, 6, 7, 13, 1]);
        assert_eq!(
            t.symtab_order[..6],
            [
                "_f2",
                "_fn_0",
                "_fn_1",
                "_ro local",
                "_d_local",
                "_bss_small"
            ]
        );
        assert_eq!(
            t.symtab_order[6..13],
            [
                "_f1",
                "_f3_hidden",
                "_weakf",
                "_ro_table",
                "_vtable",
                "_d_global",
                "_bss_buf"
            ]
        );
        assert_eq!(t.symtab_order[13..], ["_ext"]);
        assert_eq!(t.strtab_len % 8, 0);

        let file = object::File::parse(&*bytes).unwrap();

        assert_eq!(file.format(), object::BinaryFormat::MachO);
        assert_eq!(
            file.architecture(),
            if machine == Machine::X64 {
                object::Architecture::X86_64
            } else {
                object::Architecture::Aarch64
            }
        );
        let secs: Vec<_> = file
            .sections()
            .map(|s| {
                (
                    s.segment_name().unwrap().unwrap().to_string(),
                    s.name().unwrap().to_string(),
                )
            })
            .collect();

        assert_eq!(secs.len(), 10);
        assert_eq!(secs[0], ("__TEXT".into(), "__text".into()));
        assert_eq!(secs[9], ("__DATA".into(), "__bss".into()));
        let mut global = 0;
        let mut weak = 0;
        let mut undefined = 0;

        for s in file.symbols() {
            global += usize::from(s.is_global());
            weak += usize::from(s.is_weak());
            undefined += usize::from(s.is_undefined());
        }

        assert_eq!((global, weak, undefined), (8, 1, 1));

        llvm(
            &format!("readobj-{machine:?}"),
            "llvm-readobj",
            &["--all"],
            &bytes,
        );
        let objdump = llvm(
            &format!("objdump-{machine:?}"),
            "llvm-objdump",
            &["--macho", "-r", "-t", "-h"],
            &bytes,
        );

        for want in [
            "__text",
            "__bss",
            "_f1",
            "_ext",
            "*UND*",
            "_ro_table",
            "__debug_info",
        ] {
            assert!(objdump.contains(want), "{want} in\n{objdump}");
        }
    }
}

#[test]
fn the_build_version_follows_the_spec() {
    let none = write("build-none", spec(Machine::A64, None), |s| {
        common(s, Machine::A64, false);
    });
    let t = read(&none, |_| true);

    assert_eq!(t.build, None);
    assert_eq!(t.commands, [0x19, 0x2, 0xb]);
    assert_eq!(t.header.4, 3);
    let some = write("build-some", spec(Machine::X64, Some((10, 13))), |s| {
        common(s, Machine::X64, false);
    });
    let t = read(&some, |_| true);

    assert_eq!(t.build, Some((1, 10 << 16 | 13 << 8, 0)));
}

/// The tables of the common object, for the relocation tests.
fn tables(machine: Machine) -> Tables {
    read(&common_object(machine), |_| true)
}

#[test]
fn x64_relocations_hold_their_addends_in_place() {
    let t = tables(Machine::X64);
    let r = &t.relocs[TEXT];
    let text = &t.sections[TEXT].bytes;
    // type, target of each entry, in the order the calls were made.
    let got: Vec<_> = r.iter().map(|e| (e.off, e.ty, e.target.as_str())).collect();

    assert_eq!(
        got,
        [
            (1, 2, "_ext"),
            (8, 1, "_ro_table"),
            (15, 3, "_ext"),
            (21, 6, "_ro_table"),
            (28, 8, "_ro_table")
        ]
    );
    assert!(r.iter().all(|e| e.pcrel && e.len == 2 && e.ext));
    // A + 4: a field that ends its instruction holds zero, the ones before an immediate -1 and -4.
    assert_eq!(
        [
            word(text, 1),
            word(text, 8),
            word(text, 15),
            word(text, 21),
            word(text, 28)
        ],
        [0, 0, 0, -1, -4]
    );

    // Absolute fields are symbol entries holding the addend; the debug section's reference to a
    // symbol of this object is section-relative and holds the address.
    let ro = &t.sections["__TEXT,__const"].bytes;
    let rel: Vec<_> = t.relocs["__TEXT,__const"]
        .iter()
        .map(|e| (e.off, e.len, e.ext, e.target.as_str()))
        .collect();

    assert_eq!(
        rel,
        [
            (0, 3, true, "_f1"),
            (8, 2, true, "_f2"),
            (12, 2, true, "_ext"),
            (16, 3, true, "_weakf")
        ]
    );
    assert_eq!(u64::from_le_bytes(ro[..8].try_into().unwrap()), 4);
    assert_eq!(word(ro, 12), -2);

    let info = &t.sections["__DWARF,__debug_info"].bytes;
    let rel: Vec<_> = t.relocs["__DWARF,__debug_info"]
        .iter()
        .map(|e| (e.off, e.ext, e.target.as_str()))
        .collect();

    assert_eq!(rel, [(0, false, "sect:__TEXT,__text"), (8, true, "_ext")]);
    assert_eq!(word(info, 0), 0);
    assert_eq!(word(info, 8), 3);
}

#[test]
fn a64_relocations_get_addend_entries_and_resolve_calls_in_the_same_section() {
    let t = tables(Machine::A64);
    let r = &t.relocs[TEXT];
    let got: Vec<_> = r.iter().map(|e| (e.off, e.ty, e.target.as_str())).collect();

    assert_eq!(
        got,
        [
            (0, 2, "_ext"),
            (4, 10, "addend:16"),
            (4, 2, "_ext"),
            (8, 3, "_ro_table"),
            (12, 4, "_ro_table"),
            (16, 5, "_ext"),
            (20, 6, "_ext"),
            (24, 10, "addend:16"),
            (24, 3, "_ro_table"),
            (28, 10, "addend:16"),
            (28, 4, "_ro_table")
        ]
    );

    for e in r {
        assert_eq!(e.len, 2);
        assert_eq!(e.pcrel, matches!(e.ty, 2 | 3 | 5), "{e:?}");
        assert_eq!(e.ext, e.ty != 10);
    }

    // The calls into the same section are patched: `bl f2` at 32, `b f2+4` at 36, f2 at 48.
    let text = &t.sections[TEXT].bytes;

    assert_eq!(word(text, 32) as u32, 0x9400_0004);
    assert_eq!(word(text, 36) as u32, 0x1400_0004);
    // The instructions with a relocation keep their bits.
    assert_eq!(word(text, 8) as u32, 0x9000_0000);
    assert_eq!(word(text, 20) as u32, 0xf940_0021);
}

/// An arm64 page and page-offset pair against `sym` with `addend`, as the sink is told.
fn a64_pair(s: &mut dyn ObjectSink<'_>, addend: i64) {
    let text = s.section(SectionKind::Text, 4);
    let data = s.section(SectionKind::ReadOnly, 16);
    let sym = s.symbol("table", Binding::Local, SymKind::Data);

    s.append(text, &[0; 8], 4);
    s.append(data, &[0; 16], 16);
    s.define(sym, data, 0, 16);
    s.reloc(text, 0, RelocKind::A64Page21, RelocTarget::Sym(sym), addend);
    s.reloc(
        text,
        4,
        RelocKind::A64PageOff12 {
            scale: 1,
        },
        RelocTarget::Sym(sym),
        addend,
    );
}

#[test]
fn a64_addends_that_fit_24_signed_bits_are_kept_and_larger_ones_are_refused() {
    use jaic_object::ObjectError as E;

    // `ARM64_RELOC_ADDEND` holds 24 signed bits: the extremes are written as they are.
    for addend in [(1 << 23) - 1, -(1 << 23)] {
        let object = write("a64-addend-edge", spec(Machine::A64, None), |s| {
            a64_pair(s, addend);
        });
        let t = read(&object, |_| true);
        let rels: Vec<_> = t.relocs[TEXT]
            .iter()
            .map(|e| (e.off, e.ty, e.target.clone()))
            .collect();
        let want = format!("addend:{addend}");

        assert_eq!(
            rels,
            [
                (0, 10, want.clone()),
                (0, 3, "_table".to_string()),
                (4, 10, want),
                (4, 4, "_table".to_string()),
            ],
            "{addend}"
        );
    }

    // One more would wrap to the other side of the page 16 MiB away: it is an error, never a
    // wrong address.
    for addend in [1 << 23, -(1 << 23) - 1, 1 << 24, 9 << 20, 1 << 40] {
        let e = failure(Machine::A64, |s| a64_pair(s, addend));

        assert!(matches!(e, E::OutOfRange { .. }), "{addend}: {e}");
    }
}

#[test]
fn x64_resolves_pc_relative_references_into_its_own_section() {
    let bytes = write("inplace-x64", spec(Machine::X64, None), |s| {
        let text = s.section(SectionKind::Text, 16);
        let local = s.symbol("local", Binding::Local, SymKind::Func);
        let global = s.symbol("global", Binding::Global, SymKind::Func);
        let hidden = s.symbol("hidden", Binding::Hidden, SymKind::Func);
        let weak = s.symbol("weak", Binding::Weak, SymKind::Func);
        let caller = s.symbol("caller", Binding::Global, SymKind::Func);
        let mut at = 0;

        // Four 16-byte callees, then a caller of each.
        for sym in [local, global, hidden, weak] {
            at = s.append(text, &[0xc3; 16], 16);
            s.define(sym, text, at, 16);
        }

        let _ = at;
        let code = [0xe8, 0, 0, 0, 0].repeat(5);
        let at = s.append(text, &code, 16);

        s.define(caller, text, at, 25);

        for (i, (sym, add)) in [(local, 0), (global, 0), (hidden, 4), (weak, 0), (local, 4)]
            .into_iter()
            .enumerate()
        {
            let kind = if i == 4 {
                RelocKind::Rel32
            } else {
                RelocKind::X64Plt32
            };

            s.reloc(
                text,
                at + 1 + 5 * i as u64,
                kind,
                RelocTarget::Sym(sym),
                add - 4,
            );
        }
    });
    let t = read(&bytes, |_| true);
    let text = &t.sections[TEXT].bytes;

    // The callees are at 0, 16, 32 and 48, the caller at 64, its fields at 65, 70, 75, 80, 85.
    // Resolved: target + addend - field, the addend being -4 for a field that ends its call.
    assert_eq!(word(text, 65), -4 - 65);
    assert_eq!(word(text, 70), 16 - 4 - 70);
    assert_eq!(word(text, 75), 32 - 75);
    // The weak definition may be replaced at link time: an entry, with `A + 4` in place.
    assert_eq!(word(text, 80), 0);
    assert_eq!(word(text, 85), -85);
    let r: Vec<_> = t.relocs[TEXT]
        .iter()
        .map(|e| (e.off, e.target.as_str()))
        .collect();

    assert_eq!(r, [(80, "_weak")]);
}

#[test]
fn debug_sections_and_compact_unwind_keep_addresses_in_place() {
    for machine in [Machine::X64, Machine::A64] {
        let bytes = write(&format!("debug-{machine:?}"), spec(machine, None), |s| {
            let text = s.section(SectionKind::Text, 16);
            let data = s.section(SectionKind::Data, 8);
            let f = s.symbol("f", Binding::Global, SymKind::Func);
            let g = s.symbol("g", Binding::Local, SymKind::Func);
            let ext = s.symbol("ext", Binding::Global, SymKind::Func);
            let d = s.symbol("d", Binding::Local, SymKind::Data);
            let at = s.append(text, &[0; 16], 16);

            s.define(f, text, at, 16);
            let at = s.append(text, &[0; 16], 16);

            s.define(g, text, at, 16);
            let at = s.append(data, &[0; 16], 8);

            s.define(d, data, at + 8, 8);
            // `__debug_info` after the data, so addresses are not just offsets.
            let info = s.section(SectionKind::Dwarf("info"), 1);

            s.append(info, &[0; 40], 1);
            s.reloc(info, 0, RelocKind::Abs64, RelocTarget::Sym(g), 5);
            s.reloc(info, 8, RelocKind::Abs32, RelocTarget::Sym(d), 2);
            s.reloc(info, 12, RelocKind::Abs32, RelocTarget::Section(text), 7);
            s.reloc(info, 16, RelocKind::Abs64, RelocTarget::Sym(ext), 9);
            s.reloc(info, 24, RelocKind::Abs64, RelocTarget::Section(data), 0);
            let unwind = s.section(SectionKind::CompactUnwind, 8);

            s.append(unwind, &[0; 32], 8);
            s.reloc(unwind, 0, RelocKind::Abs64, RelocTarget::Sym(f), 0);
            s.reloc(unwind, 16, RelocKind::Abs64, RelocTarget::Sym(g), 0);
            // A data section's reference to the same symbol stays a symbol entry.
            s.append(data, &[0; 8], 8);
            s.reloc(data, 16, RelocKind::Abs64, RelocTarget::Sym(g), 1);
            s.reloc(data, 0, RelocKind::Abs64, RelocTarget::Section(text), 3);
        });
        let t = read(&bytes, |_| true);
        let q = |sec: &str, at: usize| {
            u64::from_le_bytes(t.sections[sec].bytes[at..at + 8].try_into().unwrap())
        };
        let info = "__DWARF,__debug_info";
        let rels: Vec<_> = t.relocs[info]
            .iter()
            .map(|e| (e.off, e.ext, e.target.as_str()))
            .collect();

        // `g` is at 16 in the text, `d` at 8 in the data, which is at 32.
        assert_eq!(t.sections["__DATA,__data"].addr, 32);
        assert_eq!(
            rels,
            [
                (0, false, "sect:__TEXT,__text"),
                (8, false, "sect:__DATA,__data"),
                (12, false, "sect:__TEXT,__text"),
                (16, true, "_ext"),
                (24, false, "sect:__DATA,__data")
            ]
        );
        assert_eq!(q(info, 0), 16 + 5);
        assert_eq!(q(info, 8) & 0xffff_ffff, 32 + 8 + 2);
        assert_eq!(q(info, 12) & 0xffff_ffff, 7);
        assert_eq!(q(info, 16), 9);
        assert_eq!(q(info, 24), 32);

        let unwind = "__LD,__compact_unwind";

        assert_eq!(t.sections[unwind].flags, 0x0200_0000);
        assert_eq!(q(unwind, 0), 0);
        assert_eq!(q(unwind, 16), 16);
        assert!(t.relocs[unwind].iter().all(|e| !e.ext && e.len == 3));

        // Outside the debug sections the entry names the symbol and holds the addend only; a
        // section target holds the address.
        let rels: Vec<_> = t.relocs["__DATA,__data"]
            .iter()
            .map(|e| (e.off, e.ext, e.target.as_str()))
            .collect();

        assert_eq!(rels, [(16, true, "_g"), (0, false, "sect:__TEXT,__text")]);
        assert_eq!(q("__DATA,__data", 16), 1);
        assert_eq!(q("__DATA,__data", 0), 3);
    }
}

/// The errors a sink reports in `finish`.
fn failure(machine: Machine, script: impl for<'a> FnOnce(&mut dyn ObjectSink<'a>)) -> ObjectError {
    let (dir, scratch, out) = dir("failure");
    let mut sink = jaic_object::create(spec(machine, None), &scratch).unwrap();

    script(&mut *sink);
    let error = sink.finish(&out).unwrap_err();

    assert!(scratch_is_clean(&scratch), "the scratch files are removed");
    std::fs::remove_dir_all(&dir).unwrap();
    error
}

#[test]
fn what_cannot_be_written_is_an_error() {
    use jaic_object::{Format, ObjectError as E};

    // A local symbol that is used and never defined.
    let e = failure(Machine::X64, |s| {
        let text = s.section(SectionKind::Text, 16);
        let missing = s.symbol("missing", Binding::Local, SymKind::Func);

        s.append(text, &[0; 8], 8);
        s.reloc(text, 0, RelocKind::Abs64, RelocTarget::Sym(missing), 0);
    });

    assert!(matches!(e, E::Undefined(n) if n == "missing"));

    // Relocations the machine has none of, found when they are added.
    let none = |machine, kind| {
        failure(machine, move |s| {
            let text = s.section(SectionKind::Text, 4);
            let f = s.symbol("f", Binding::Global, SymKind::Func);

            s.append(text, &[0; 8], 4);
            s.reloc(text, 0, kind, RelocTarget::Sym(f), 0);
        })
    };

    for (machine, kind) in [
        (Machine::A64, RelocKind::Rel32),
        (Machine::A64, RelocKind::X64Plt32),
        (
            Machine::A64,
            RelocKind::A64PageOff12 {
                scale: 3,
            },
        ),
        (Machine::X64, RelocKind::A64Call26),
        (Machine::X64, RelocKind::CoffImageRel32),
        (Machine::X64, RelocKind::WasmFuncIndexLeb),
    ] {
        match none(machine, kind) {
            E::NoRelocation {
                kind: k,
                format,
                machine: m,
            } => assert_eq!((k, format, m), (kind, Format::MachO, machine)),
            other => panic!("{other}"),
        }
    }

    // A section target has a form only for an address and an x86-64 field.
    let e = failure(Machine::A64, |s| {
        let text = s.section(SectionKind::Text, 4);

        s.append(text, &[0; 4], 4);
        s.reloc(text, 0, RelocKind::A64Page21, RelocTarget::Section(text), 0);
    });

    assert!(matches!(e, E::NoRelocation { .. }));

    // Sections of COFF, and names that do not fit.
    for kind in [
        SectionKind::Pdata,
        SectionKind::CodeViewTypes,
        SectionKind::Directives,
    ] {
        let e = failure(Machine::X64, move |s| {
            s.section(kind, 1);
        });

        assert!(matches!(e, E::Missing { .. }), "{e}");
    }

    let e = failure(Machine::X64, |s| {
        s.section(SectionKind::Dwarf("a_name_too_long"), 1);
    });

    assert!(
        matches!(&e, E::Missing { what } if what.contains("16 bytes")),
        "{e}"
    );

    // Values that do not fit: a 32-bit address of 2^32, a branch to an odd place, a field beyond
    // its section, a relocation in a zero-fill section.
    let e = failure(Machine::X64, |s| {
        let data = s.section(SectionKind::Data, 8);
        let f = s.symbol("f", Binding::Global, SymKind::Func);

        s.append(data, &[0; 8], 8);
        s.reloc(data, 0, RelocKind::Abs32, RelocTarget::Sym(f), 1 << 32);
    });

    assert!(matches!(e, E::OutOfRange { .. }), "{e}");
    let e = failure(Machine::A64, |s| {
        let text = s.section(SectionKind::Text, 4);
        let f = s.symbol("f", Binding::Local, SymKind::Func);

        s.append(text, &[0; 8], 4);
        s.define(f, text, 2, 0);
        s.reloc(text, 0, RelocKind::A64Call26, RelocTarget::Sym(f), 0);
    });

    assert!(matches!(e, E::OutOfRange { .. }), "{e}");
    let e = failure(Machine::X64, |s| {
        let data = s.section(SectionKind::Data, 8);
        let f = s.symbol("f", Binding::Global, SymKind::Func);

        s.append(data, &[0; 8], 8);
        s.reloc(data, 6, RelocKind::Abs64, RelocTarget::Sym(f), 0);
    });

    assert!(matches!(e, E::OutOfRange { .. }), "{e}");
    let e = failure(Machine::X64, |s| {
        let bss = s.section(SectionKind::Bss, 8);
        let f = s.symbol("f", Binding::Global, SymKind::Func);

        s.append_zero(bss, 8, 8);
        s.reloc(bss, 0, RelocKind::Abs64, RelocTarget::Sym(f), 0);
    });

    assert!(matches!(e, E::OutOfRange { .. }), "{e}");
    let e = failure(Machine::A64, |s| {
        let text = s.section(SectionKind::Text, 4);
        let f = s.symbol("f", Binding::Global, SymKind::Func);

        s.append(text, &[0; 4], 4);
        s.reloc(text, 0, RelocKind::A64Call26, RelocTarget::Sym(f), 1 << 24);
    });

    assert!(matches!(e, E::OutOfRange { .. }), "{e}");

    // The only machines are x86-64 and arm64.
    let (_, scratch, _) = dir("wasm-machine");
    let spec = jaic_object::ObjectSpec {
        machine: Machine::Wasm32,
        ..spec(Machine::X64, None)
    };

    assert!(matches!(
        jaic_object::create(spec, &scratch),
        Err(E::Missing { .. })
    ));
}

#[test]
fn only_defined_and_referenced_symbols_are_written() {
    let bytes = write("symbols", spec(Machine::X64, None), |s| {
        let text = s.section(SectionKind::Text, 16);
        let used = s.symbol("used", Binding::Global, SymKind::Func);
        let weak_used = s.symbol("weak_used", Binding::Weak, SymKind::Func);
        let _unused = s.symbol("unused", Binding::Global, SymKind::Func);
        let _weak_unused = s.symbol("weak_unused", Binding::Weak, SymKind::Func);
        // A run of locals, of which one is defined: the names of the rest are never asked for.
        let run = s.local_symbols(
            4,
            SymKind::Func,
            Box::new(|i, out| {
                assert_eq!(i, 2, "only the defined local is named");
                out.push_str("the one");
            }),
        );
        let at = s.append(text, &[0; 16], 16);

        s.define(jaic_object::SymId(run.0 + 2), text, at, 16);
        s.reloc(text, 0, RelocKind::Abs64, RelocTarget::Sym(used), 0);
        s.reloc(text, 8, RelocKind::Abs64, RelocTarget::Sym(weak_used), 0);
    });
    let t = read(&bytes, |_| true);
    let names: Vec<_> = t.symtab_order.iter().map(String::as_str).collect();
    let weak = t.symbols.iter().find(|s| s.name == "_weak_used").unwrap();

    assert_eq!(names, ["_the one", "_used", "_weak_used"]);
    assert_eq!((weak.ty, weak.desc), (0x01, 0x40));
    assert_eq!(t.dysymtab, [0, 1, 1, 0, 1, 2]);
}

#[test]
fn many_symbols_and_relocations() {
    // 60,000 functions that call the next one and an external, so the relocation spool is read
    // more than once and the in-place patcher moves its window.
    const N: u32 = 60_000;
    let bytes = write("many", spec(Machine::A64, Some((11, 0))), |s| {
        let text = s.section(SectionKind::Text, 4);
        let ext = s.symbol("ext", Binding::Global, SymKind::Func);
        let run = s.local_symbols(
            N,
            SymKind::Func,
            Box::new(|i, out| {
                use std::fmt::Write;

                let _ = write!(out, "f{i}");
            }),
        );

        for i in 0..N {
            let at = s.append(
                text,
                &[0, 0, 0, 0x94, 0, 0, 0, 0x94, 0xc0, 0x03, 0x5f, 0xd6],
                4,
            );

            s.define(jaic_object::SymId(run.0 + i), text, at, 12);
            s.reloc(
                text,
                at,
                RelocKind::A64Call26,
                RelocTarget::Sym(jaic_object::SymId(run.0 + (i + 1) % N)),
                0,
            );
            s.reloc(text, at + 4, RelocKind::A64Call26, RelocTarget::Sym(ext), 0);
        }
    });
    let t = read(&bytes, |_| true);

    assert_eq!(t.sections[TEXT].size, 12 * u64::from(N));
    // Every call into the same section is patched, the wrapped one too; only the 60,000 calls to
    // `ext` stay entries.
    assert_eq!(t.relocs[TEXT].len(), N as usize);
    assert!(t.relocs[TEXT].iter().all(|e| e.target == "_ext"));
    let text = &t.sections[TEXT].bytes;

    assert_eq!(word(text, 0) as u32, 0x9400_0003);
    // The last function calls the first, 12 * (N - 1) bytes back.
    let last = 12 * (N as usize - 1);

    assert_eq!(
        word(text, last) as u32,
        0x9400_0000 | (((-(last as i64)) >> 2) as u32 & 0x03ff_ffff)
    );
    assert_eq!(t.symbols.len(), N as usize + 1);
    llvm(
        "many-readobj",
        "llvm-readobj",
        &["--symbols", "--sections"],
        &bytes,
    );
}
