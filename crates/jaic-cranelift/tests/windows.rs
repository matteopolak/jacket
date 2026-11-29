//! Windows x64 objects: COFF with `#program_export` directives.
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};
use object::{Object as _, ObjectSection as _};
use test_support::TempDir;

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
    let mut options = Options::host();

    options.os = TargetOs::Windows;
    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Rc::new(VirtualFs::default()));

    if let Err(error) = compiler.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&compiler.src.sources));
    }

    let path = dir.join("frames.obj");

    jaic_cranelift::emit_objects(
        &compiler.out.program,
        &jaic_native::Options {
            target: Some(TRIPLE.parse().unwrap()),
            ..Default::default()
        },
        &path,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    path
}

#[test]
fn the_object_is_coff_with_an_export_directive_per_program_export() {
    let dir = TempDir::new("cranelift-windows-object");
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
}
