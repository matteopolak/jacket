//! Ours: a function's machine code does not depend on where the other constants of the program are
//! placed in the shared read-only object: its reference to a constant is a relocation against the
//! object with the offset in the addend, and the function's bytes are the same whatever the other
//! constants are, so the bytes can be kept for a later build.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use object::{Object, ObjectSection, ObjectSymbol};
use test_support::TempDir;

/// The function `f` as an object of `source` holds it: its bytes and the (offset in the function,
/// addend) of each relocation in it.
fn function_f(source: &str, target: &str) -> (Vec<u8>, Vec<(u64, i64)>) {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    fs.insert("/app/main.jai", source.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    let dir = TempDir::new("cranelift-constant-addends");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some(target.parse().unwrap()),
        ..Default::default()
    };

    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let symbol = file
        .symbols()
        .find(|s| s.name().is_ok_and(|n| n.starts_with("f.")))
        .expect("the function f");
    let section = file
        .section_by_index(symbol.section_index().unwrap())
        .unwrap();
    let from = symbol.address() - section.address();
    let size = symbol.size();
    let data = section.data().unwrap();
    let code = data[from as usize..(from + size) as usize].to_vec();
    let relocs = section
        .relocations()
        .filter(|(at, _)| (from..from + size).contains(at))
        .map(|(at, r)| (at - from, r.addend()))
        .collect();

    (code, relocs)
}

const TARGET: &str = "x86_64-unknown-linux-gnu";

#[test]
fn a_function_is_the_same_whatever_constants_come_before_its_own() {
    let alone = "f :: () -> *u8 { return \"the constant f reads\".data; }
main :: () { f(); }";
    let after_others =
        "g :: () -> *u8 { return \"a longer constant that nothing else reads\".data; }
f :: () -> *u8 { return \"the constant f reads\".data; }
main :: () { g(); f(); }";
    let (code_alone, relocs_alone) = function_f(alone, TARGET);
    let (code_after, relocs_after) = function_f(after_others, TARGET);

    assert!(
        !relocs_alone.is_empty(),
        "f reaches its constant by a relocation"
    );
    assert_eq!(code_alone, code_after);
    assert_eq!(relocs_alone.len(), relocs_after.len());

    // Only the addend, which is made when the function is put in the object, differs: f's
    // constant is further into the shared object when another comes first.
    let addends = |relocs: &[(u64, i64)]| relocs.iter().map(|r| r.1).collect::<Vec<_>>();

    assert_ne!(addends(&relocs_alone), addends(&relocs_after));
    assert_eq!(
        relocs_alone.iter().map(|r| r.0).collect::<Vec<_>>(),
        relocs_after.iter().map(|r| r.0).collect::<Vec<_>>()
    );
}

#[test]
fn an_arm64_function_is_the_same_whatever_constants_come_before_its_own() {
    let alone = "f :: () -> *u8 { return \"the constant f reads\".data; }
main :: () { f(); }";
    let after_others =
        "g :: () -> *u8 { return \"a longer constant that nothing else reads\".data; }
f :: () -> *u8 { return \"the constant f reads\".data; }
main :: () { g(); f(); }";
    let (code_alone, relocs) = function_f(alone, "aarch64-unknown-linux-gnu");
    let (code_after, _) = function_f(after_others, "aarch64-unknown-linux-gnu");

    assert!(!relocs.is_empty());
    assert_eq!(code_alone, code_after);
}
