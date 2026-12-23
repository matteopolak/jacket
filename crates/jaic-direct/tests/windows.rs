//! Windows x64 objects: COFF with `#program_export` directives, and `.pdata`/`.xdata` for every
//! function that the PE linker keeps and that Windows' own stack walk uses.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _};
use test_support::process::checked;
use test_support::{TempDir, toolchain};

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/windows-unwind.jai");
const TRIPLE: &str = "x86_64-pc-windows-msvc";

const EXPORTS: [&str; 5] = [
    "unwind_leaf",
    "unwind_middle",
    "unwind_entry",
    "unwind_capture_leaf",
    "unwind_capture_middle",
];

fn emit(dir: &Path) -> PathBuf {
    emit_program(dir, &mut compile(SOURCE).out.program)
}

fn compile(source: &str) -> Compiler {
    let mut options = Options::host();

    options.os = TargetOs::Windows;
    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(error) = compiler.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&compiler.src.sources));
    }

    compiler
}

fn emit_program(dir: &Path, program: &mut jaic::ir::Program) -> PathBuf {
    let path = dir.join("frames.obj");

    jaic_direct::emit_objects(
        program,
        &jaic_native::Options {
            target: Some(TRIPLE.parse().unwrap()),
            ..Default::default()
        },
        &path,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    path
}

/// The Microsoft linkers fail on an undefined symbol that no input defines, referenced or not.
/// The program may list a foreign procedure that no compiled code calls, with a library that is
/// not linked; the object must not declare it.
#[test]
fn foreign_symbols_nothing_refers_to_are_not_declared() {
    let dir = TempDir::new("direct-windows-foreigns");
    let mut compiler = compile(SOURCE);
    let program = &mut compiler.out.program;

    program.add_foreign(jaic::ir::Foreign {
        symbol: "jaic_test_never_called".into(),
        library: None,
        sig: jaic::ir::Sig {
            params: Vec::new(),
            returns: Vec::new(),
            conv: jaic::ir::Conv::C,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        },
        is_data: false,
    });
    let path = emit_program(&dir, program);
    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let undefined: Vec<&str> = file
        .symbols()
        .filter(object::ObjectSymbol::is_undefined)
        .filter_map(|s| s.name().ok())
        .collect();

    assert!(
        !undefined.contains(&"jaic_test_never_called"),
        "{undefined:?}"
    );
}

fn hex_address(text: &str) -> u64 {
    let digits = text.split_once("0x").expect("hexadecimal address").1;
    let end = digits
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(digits.len());

    u64::from_str_radix(&digits[..end], 16).unwrap()
}

#[test]
fn the_object_is_coff_with_exports_and_an_unwind_entry_per_function() {
    let dir = TempDir::new("direct-windows-object");
    let path = emit(&dir);
    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();

    assert_eq!(file.format(), object::BinaryFormat::Coff);
    assert_eq!(file.architecture(), object::Architecture::X86_64);
    let section = |name: &str| {
        file.section_by_name(name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let directives = section(".drectve").data().unwrap();
    let directives = std::str::from_utf8(directives).unwrap();

    for name in EXPORTS {
        assert!(
            directives.contains(&format!("/EXPORT:{name}")),
            "{directives}"
        );
    }

    // One `RUNTIME_FUNCTION` (start, end, unwind information) per compiled function, each field
    // an image-relative relocation.
    let pdata = section(".pdata");
    let entries = pdata.data().unwrap().len() / 12;
    let functions = file
        .symbols()
        .filter(|s| s.kind() == object::SymbolKind::Text && s.is_definition())
        .count();

    assert!(entries > EXPORTS.len(), "{entries} entries");
    assert!(
        entries <= functions,
        "{entries} entries, {functions} functions"
    );
    assert_eq!(pdata.relocations().count(), 3 * entries);
    assert!(pdata.relocations().all(|(_, r)| matches!(
        r.flags(),
        object::RelocationFlags::Coff {
            typ: object::pe::IMAGE_REL_AMD64_ADDR32NB
        }
    )));
    // Functions with the same prologue share one `UNWIND_INFO`; every entry's must be in `.xdata`.
    let xdata = section(".xdata").index();
    let unwind_infos = pdata
        .relocations()
        .filter(|(offset, _)| offset % 12 == 8)
        .filter(|(_, r)| match r.target() {
            object::RelocationTarget::Symbol(symbol) => {
                file.symbol_by_index(symbol).unwrap().section_index() == Some(xdata)
            }
            _ => false,
        })
        .count();

    assert_eq!(unwind_infos, entries);
}

#[test]
fn every_export_has_a_runtime_function_after_linking() {
    if !toolchain::require_all(&["llvm-readobj", "lld-link"]) {
        return;
    }

    let dir = TempDir::new("direct-windows-link");
    let object = emit(&dir);
    let unwind = checked(
        toolchain::command("llvm-readobj")
            .arg("--unwind")
            .arg(&object),
    );

    for name in EXPORTS {
        assert!(unwind.contains(name), "missing {name}: {unwind}");
    }

    let pe = dir.join("frames.exe");

    checked(
        toolchain::command("lld-link")
            .arg("/entry:unwind_entry")
            .args(["/subsystem:console", "/nodefaultlib", "/machine:X64"])
            .arg(format!("/out:{}", pe.display()))
            .arg(&object),
    );
    let linked = checked(
        toolchain::command("llvm-readobj")
            .args(["--unwind", "--coff-exports", "--file-headers"])
            .arg(&pe),
    );
    let image_base = hex_address(
        linked
            .lines()
            .find(|l| l.trim_start().starts_with("ImageBase:"))
            .unwrap(),
    );

    for name in EXPORTS {
        let export = linked
            .split("Export {")
            .find(|part| part.lines().any(|l| l.trim() == format!("Name: {name}")))
            .unwrap_or_else(|| panic!("{name} is not exported: {linked}"));
        let rva = hex_address(
            export
                .lines()
                .find(|l| l.trim_start().starts_with("RVA:"))
                .unwrap(),
        );
        let address = image_base + rva;

        assert!(
            linked.split("RuntimeFunction {").skip(1).any(|part| {
                part.lines()
                    .find(|l| l.trim_start().starts_with("StartAddress:"))
                    .is_some_and(|l| hex_address(l) == address)
            }),
            "{name} has no runtime function entry at {address:#x}: {linked}"
        );
    }
}

/// `CaptureStackBackTrace` and `RtlLookupFunctionEntry` walk through `direct`'s frames.
#[test]
fn windows_walks_the_stack_through_direct_frames() {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return;
    }

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = TempDir::new("direct-windows-walk");
    let object = emit(&dir);
    let exe = dir.join("backtrace.exe");

    checked(
        Command::new("clang")
            .args(["-Wall", "-Wextra", "-Werror", "-O0"])
            .arg(root.join("tests/compiler/semantics/windows-unwind-driver.c"))
            .arg(object)
            .arg("-o")
            .arg(&exe),
    );
    assert_eq!(
        checked(&mut Command::new(exe)).trim(),
        "real Windows frames and unwind tables: ok"
    );
}

/// MinGW may auto-import a variable from a DLL that loads anywhere, so code reaches one that is
/// not declared imported through a 64-bit pointer, never by a 32-bit relative address.
#[test]
fn mingw_reaches_a_foreign_variable_through_a_pointer() {
    let dir = TempDir::new("direct-windows-refptr");
    let source = r#"
        c_runtime :: #system_library "libc";
        _HUGE: float64 #elsewhere c_runtime;
        renamed: float64 #elsewhere c_runtime "_HUGE";
        read :: () -> float64 #program_export "read_huge" { return _HUGE + renamed; }
        main :: () {}
    "#;
    let path = dir.join("data.obj");

    jaic_direct::emit_objects(
        &mut compile(source).out.program,
        &jaic_native::Options {
            target: Some("x86_64-w64-windows-gnu".parse().unwrap()),
            ..Default::default()
        },
        &path,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let mut absolute = 0;

    for section in file.sections() {
        for (_, reloc) in section.relocations() {
            let object::RelocationTarget::Symbol(index) = reloc.target() else {
                continue;
            };

            if file.symbol_by_index(index).unwrap().name() == Ok("_HUGE") {
                assert_eq!(reloc.size(), 64, "{reloc:?}");
                absolute += 1;
            }
        }
    }

    assert_eq!(absolute, 1, "one pointer for both names");
}
