//! Ours: the assembly-text sink writes what the sink calls say, which the system assembler turns
//! into an object that the `object` crate reads back with the same sections, symbols and relocations.
use std::process::Command;

use jaic_object::text::AsmSink;
use jaic_object::{
    Binding, Format, Machine, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget,
    SectionKind, SymKind,
};
use object::{Object, ObjectSection, ObjectSymbol};

fn spec() -> ObjectSpec {
    ObjectSpec {
        format: Format::Elf,
        machine: Machine::X64,
        macos_min: None,
        function_sections: false,
    }
}

/// Assembles `text` with clang for x86-64 Linux, on any host, into an object in a fresh directory.
fn assemble(name: &str, text: &str) -> Vec<u8> {
    assemble_for("x86_64-linux-gnu", name, text)
}

fn assemble_for(triple: &str, name: &str, text: &str) -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("jaic-object-{name}-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let (s, o) = (dir.join("a.s"), dir.join("a.o"));

    std::fs::write(&s, text).unwrap();
    let clang = test_support::toolchain::llvm_tool("clang").unwrap_or_else(|e| panic!("{e}"));
    let out = Command::new(clang)
        .arg(format!("--target={triple}"))
        .arg("-c")
        .arg(&s)
        .arg("-o")
        .arg(&o)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}\n{text}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&o).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

#[test]
fn data_symbols_and_relocations_read_back() {
    let names = ["first".to_string(), "second thing".to_string()];
    let mut sink = AsmSink::new(spec());
    let data = sink.section(SectionKind::Data, 8);
    let table = sink.symbol("table", Binding::Global, SymKind::Data);
    let at = sink.append(data, &[1, 2, 3, 4, 5, 6, 7, 8], 8);

    sink.define(table, data, at, 8);
    // A pointer to `table + 4`, and a symbol with a name that needs quotes.
    let ptr = sink.append(data, &[0; 8], 8);
    let run = sink.local_symbols(
        2,
        SymKind::Data,
        Box::new(|i, out| out.push_str(&names[i as usize])),
    );

    sink.define(run, data, ptr, 8);
    sink.define(jaic_object::SymId(run.0 + 1), data, ptr + 8, 4);
    sink.append(data, &[9, 9, 9, 9], 1);
    sink.reloc(data, ptr, RelocKind::Abs64, RelocTarget::Sym(table), 4);

    let bytes = assemble("data", &sink.text());
    let file = object::File::parse(&*bytes).unwrap();
    let section = file.section_by_name(".data").unwrap();

    assert_eq!(&section.data().unwrap()[..8], &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(section.data().unwrap().len(), 20);
    let symbols: Vec<_> = file
        .symbols()
        .filter_map(|s| {
            s.name()
                .ok()
                .map(|n| (n.to_string(), s.address(), s.is_global()))
        })
        .collect();

    assert!(symbols.contains(&("table".into(), 0, true)));
    assert!(symbols.contains(&("first".into(), 8, false)));
    assert!(symbols.contains(&("second thing".into(), 16, false)));

    let relocs: Vec<_> = section.relocations().collect();

    assert_eq!(relocs.len(), 1);
    assert_eq!(relocs[0].0, 8);
    assert_eq!(relocs[0].1.addend(), 4);
}

#[test]
fn raw_code_defines_a_function() {
    let mut sink = AsmSink::new(spec());
    let text = sink.section(SectionKind::Text, 16);
    let f = sink.symbol("answer", Binding::Global, SymKind::Func);
    let at = sink.raw(text, "movl $42, %eax\nret").unwrap();

    sink.define(f, text, at, 0);
    let bytes = assemble("raw", &sink.text());
    let file = object::File::parse(&*bytes).unwrap();
    let section = file.section_by_name(".text").unwrap();

    assert_eq!(section.data().unwrap(), [0xb8, 42, 0, 0, 0, 0xc3]);
    assert!(
        file.symbols()
            .any(|s| s.name() == Ok("answer") && s.is_global())
    );
}

/// A declared import nothing refers to is no symbol of a COFF object, as in the object writer's:
/// `lld-link` would ask for it.
#[test]
fn an_unused_import_is_not_in_a_coff_object() {
    let mut sink = AsmSink::new(ObjectSpec {
        format: Format::Coff,
        ..spec()
    });
    let data = sink.section(SectionKind::Data, 8);
    let table = sink.symbol("table", Binding::Global, SymKind::Data);
    let used = sink.symbol("used", Binding::Global, SymKind::Func);

    sink.symbol("unused", Binding::Global, SymKind::Func);
    let at = sink.append(data, &[0; 8], 8);

    sink.define(table, data, at, 8);
    sink.reloc(data, at, RelocKind::Abs64, RelocTarget::Sym(used), 0);
    let bytes = assemble_for("x86_64-pc-windows-msvc", "imports", &sink.text());
    let file = object::File::parse(&*bytes).unwrap();
    let names: Vec<_> = file.symbols().filter_map(|s| s.name().ok()).collect();

    assert!(
        names.contains(&"table") && names.contains(&"used"),
        "{names:?}"
    );
    assert!(!names.contains(&"unused"), "{names:?}");
}

#[test]
fn an_undefined_local_symbol_is_an_error() {
    let mut sink = AsmSink::new(spec());
    let data = sink.section(SectionKind::Data, 8);
    let ghost = sink.local_symbols(1, SymKind::Data, Box::new(|_, out| out.push_str("ghost")));

    sink.append(data, &[0; 8], 8);
    sink.reloc(data, 0, RelocKind::Abs64, RelocTarget::Sym(ghost), 0);
    let path = std::env::temp_dir().join(format!("jaic-object-ghost-{}.s", std::process::id()));

    match Box::new(sink).finish(&path) {
        Err(ObjectError::Undefined(name)) => assert_eq!(name, "ghost"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_format_has_a_writer_and_its_own_unwind_writer() {
    for (format, machine) in [
        (Format::Elf, Machine::X64),
        (Format::MachO, Machine::A64),
        (Format::Coff, Machine::X64),
        (Format::Wasm, Machine::Wasm32),
    ] {
        let spec = ObjectSpec {
            format,
            machine,
            ..spec()
        };

        assert!(
            jaic_object::create(spec.clone(), std::path::Path::new(".")).is_ok(),
            "{format:?}"
        );

        match (format, jaic_object::unwind_writer(&spec)) {
            (Format::Wasm, Ok(None)) | (_, Ok(Some(_))) => {}
            _ => panic!("unexpected unwind writer for {format:?}"),
        }
    }
}
