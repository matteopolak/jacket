//! Ours: the wasm writer's objects read back through the `object` crate and `llvm-objdump`, as
//! the sink calls said: sections, segments, symbols, relocations, custom sections, errors and
//! the scratch files.

mod wasm_script;

use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use jaic_object::{
    Binding, Machine, ObjectError, RelocKind, RelocTarget, SectionKind, SymKind, WasmTy,
};
use object::{Object, ObjectSection, ObjectSymbol};
use wasm_script::{data_script, dir, exit_program, llvm_objdump, run, spec, write, write_to};

/// A sink script boxed, for tests that run several.
type Script = Box<dyn for<'a> FnOnce(&mut dyn jaic_object::ObjectSink<'a>)>;

/// `llvm-objdump` flags over the object `script` writes; stdout.
fn objdump(
    name: &str,
    machine: Machine,
    flags: &[&str],
    script: impl for<'a> FnOnce(&mut dyn jaic_object::ObjectSink<'a>),
) -> String {
    let (dir, scratch) = dir(name);
    let path = write_to(&dir, &scratch, spec(machine), script);
    let out = run(
        Command::new(llvm_objdump()).args(flags).arg(&path),
        "install LLVM 23 (apt install llvm-23)",
    );

    std::fs::remove_dir_all(&dir).unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn sections_and_symbols_read_back() {
    for machine in [Machine::Wasm32, Machine::Wasm64] {
        let bytes = write(&format!("read-{machine:?}"), spec(machine), |s| {
            exit_program(s, false);
        });
        let file = object::File::parse(&*bytes).unwrap();
        let names: Vec<_> = file
            .sections()
            .map(|s| s.name().unwrap().to_string())
            .collect();

        assert_eq!(
            names,
            [
                "<type>",
                "<import>",
                "<function>",
                "<code>",
                "<data>",
                "linking",
                "reloc.CODE"
            ]
        );
        let syms: Vec<_> = file
            .symbols()
            .map(|s| {
                (
                    s.name().unwrap().to_string(),
                    s.is_undefined(),
                    s.is_global(),
                )
            })
            .collect();

        assert!(syms.contains(&("add".into(), false, true)), "{syms:?}");
        assert!(syms.contains(&("_start".into(), false, true)), "{syms:?}");
        assert!(syms.contains(&("value".into(), false, true)), "{syms:?}");
        assert!(syms.contains(&("proc_exit".into(), true, true)), "{syms:?}");
    }
}

#[test]
fn objdump_lists_sections_symbols_and_relocations() {
    let text = objdump("dump32", Machine::Wasm32, &["-h", "-t", "-r"], |s| {
        exit_program(s, true);
    });

    for want in [
        "TYPE",
        "IMPORT",
        "FUNCTION",
        "CODE",
        "DATA",
        "linking",
        "reloc.CODE",
        "R_WASM_MEMORY_ADDR_SLEB",
        "R_WASM_FUNCTION_INDEX_LEB",
        "R_WASM_TABLE_INDEX_SLEB",
        "R_WASM_TYPE_INDEX_LEB",
        "proc_exit",
        "__indirect_function_table",
        "value",
    ] {
        assert!(text.contains(want), "{want} missing:\n{text}");
    }

    let text = objdump("dump64", Machine::Wasm64, &["-r"], |s| {
        exit_program(s, true);
    });

    assert!(text.contains("R_WASM_MEMORY_ADDR_SLEB64"), "{text}");
    assert!(text.contains("R_WASM_TABLE_INDEX_SLEB64"), "{text}");
}

#[test]
fn data_segments_symbols_and_custom_sections() {
    let text = objdump("data", Machine::Wasm32, &["-h", "-t", "-r"], |s| {
        data_script(s, false);
    });

    for want in [
        "DATA",
        ".debug_info",
        "reloc..debug_info",
        "reloc.DATA",
        "R_WASM_MEMORY_ADDR_I32",
        "R_WASM_TABLE_INDEX_I32",
        "R_WASM_FUNCTION_OFFSET_I32",
        "R_WASM_SECTION_OFFSET_I32",
    ] {
        assert!(text.contains(want), "{want} missing:\n{text}");
    }
}

#[test]
fn hidden_weak_and_local_flags_read_back() {
    let bytes = write("flags", spec(Machine::Wasm32), |s| data_script(s, false));
    let file = object::File::parse(&*bytes).unwrap();
    let find = |name: &str| file.symbols().find(|s| s.name() == Ok(name));

    assert!(find("f").unwrap().is_weak());
    assert!(find("a").is_some() && find("b").is_some() && find("z").is_some());
    assert!(
        find("hidden_local").is_some(),
        "a local symbol a relocation names is written"
    );
}

#[test]
fn unused_local_symbols_are_not_written_and_names_are_lazy() {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let bytes = write("lazy", spec(Machine::Wasm32), |s| {
        let data = s.section(SectionKind::Data, 4);
        let run = s.local_symbols(
            3,
            SymKind::Data,
            Box::new(|i, out| {
                CALLS.fetch_add(1, Ordering::Relaxed);
                out.push_str(&format!("l{i}"));
            }),
        );

        for i in 0..3 {
            let at = s.append(data, &[i as u8; 4], 4);

            s.define(jaic_object::SymId(run.0 + i), data, at, 4);
        }

        s.reloc(
            data,
            0,
            RelocKind::WasmMemAddrI32,
            RelocTarget::Sym(jaic_object::SymId(run.0 + 1)),
            0,
        );
    });
    let file = object::File::parse(&*bytes).unwrap();
    let names: Vec<_> = file
        .symbols()
        .map(|s| s.name().unwrap().to_string())
        .collect();

    assert_eq!(names, ["l1"]);
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn errors_are_named() {
    let fail = |script: Script| -> ObjectError {
        let (dir, scratch) = dir("err");
        let mut sink = jaic_object::create(spec(Machine::Wasm32), &scratch).unwrap();

        script(&mut *sink);
        let err = sink.finish(&dir.join("a.o")).unwrap_err();

        std::fs::remove_dir_all(&dir).unwrap();
        err
    };

    // A function without a signature.
    let e = fail(Box::new(|s| {
        let text = s.section(SectionKind::Text, 1);
        let f = s.symbol("nosig", Binding::Global, SymKind::Func);
        let at = s.append(text, &[0, 0x0b], 1);

        s.define(f, text, at, 2);
    }));

    assert!(
        matches!(&e, ObjectError::Missing { what } if what.contains("nosig")),
        "{e}"
    );

    // Text bytes no function owns.
    let e = fail(Box::new(|s| {
        let text = s.section(SectionKind::Text, 1);

        s.append(text, &[0, 0x0b], 1);
    }));

    assert!(matches!(e, ObjectError::Missing { .. }), "{e}");

    // A used local that is never defined.
    let e = fail(Box::new(|s| {
        let text = s.section(SectionKind::Text, 1);
        let f = s.symbol("f", Binding::Global, SymKind::Func);
        let g = s.symbol("g", Binding::Local, SymKind::Func);
        let at = s.append(text, &[0, 0x10, 0x80, 0x80, 0x80, 0x80, 0, 0x0b], 1);

        s.wasm_signature(f, &[], &[]);
        s.wasm_signature(g, &[], &[]);
        s.define(f, text, at, 8);
        s.reloc(
            text,
            at + 2,
            RelocKind::WasmFuncIndexLeb,
            RelocTarget::Sym(g),
            0,
        );
    }));

    assert!(matches!(&e, ObjectError::Undefined(n) if n == "g"), "{e}");

    // A relocation wasm has no field for, and one aimed at the wrong kind of symbol.
    for (kind, data) in [
        (RelocKind::X64Pc32, false),
        (RelocKind::WasmMemAddrI32, false),
        (RelocKind::WasmFuncIndexLeb, true),
    ] {
        let e = fail(Box::new(move |s| {
            let text = s.section(SectionKind::Text, 1);
            let f = s.symbol("f", Binding::Global, SymKind::Func);
            let d = s.symbol("d", Binding::Global, SymKind::Data);
            let at = s.append(text, &[0, 0x41, 0, 0, 0, 0, 0, 0x0b], 1);

            s.wasm_signature(f, &[], &[]);
            s.define(f, text, at, 8);
            s.reloc(
                text,
                at + 2,
                kind,
                RelocTarget::Sym(if data {
                    d
                } else {
                    f
                }),
                0,
            );
        }));

        assert!(
            matches!(e, ObjectError::NoRelocation { .. }),
            "{kind:?}: {e}"
        );
    }

    // A section a wasm module has no use for.
    let e = fail(Box::new(|s| {
        let x = s.section(SectionKind::EhFrame, 8);

        s.append(x, &[1], 1);
    }));

    assert!(matches!(e, ObjectError::Missing { .. }), "{e}");

    // A field that runs past the function.
    let e = fail(Box::new(|s| {
        let text = s.section(SectionKind::Text, 1);
        let f = s.symbol("f", Binding::Global, SymKind::Func);
        let at = s.append(text, &[0, 0x0b], 1);

        s.wasm_signature(f, &[], &[]);
        s.define(f, text, at, 2);
        s.reloc(
            text,
            at + 1,
            RelocKind::WasmFuncIndexLeb,
            RelocTarget::Sym(f),
            0,
        );
    }));

    assert!(matches!(e, ObjectError::OutOfRange { .. }), "{e}");
}

#[test]
fn only_wasm_machines_have_a_wasm_writer() {
    let (dir, scratch) = dir("machine");
    let err = jaic_object::create(spec(Machine::X64), &scratch)
        .err()
        .unwrap();

    assert!(matches!(err, ObjectError::Missing { .. }));
    std::fs::remove_dir_all(&dir).unwrap();
    let _ = WasmTy::I32;
}

#[test]
fn dropping_a_sink_removes_its_scratch_files() {
    let (dir, scratch) = dir("drop");
    let mut sink = jaic_object::create(spec(Machine::Wasm32), &scratch).unwrap();
    let data = sink.section(SectionKind::Data, 1);

    sink.append(data, &[1, 2, 3], 1);
    drop(sink);
    assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}
