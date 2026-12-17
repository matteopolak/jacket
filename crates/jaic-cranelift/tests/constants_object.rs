//! String literals and other read-only constants share one data object, so an object does not
//! carry a symbol for each of them.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use object::{Object, ObjectSymbol};
use test_support::TempDir;

#[test]
fn many_string_literals_are_one_symbol() {
    let mut source = String::new();
    let mut uses = String::new();

    for i in 0..2000 {
        source += &format!("S{i} :: \"literal number {i}\";\n");
        uses += &format!("kept[{i}] = S{i}.data; ");
    }

    source += &format!("kept: [2000] *u8;\nmain :: () {{ {uses}}}\n");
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
    let dir = TempDir::new("cranelift-constants");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        ..Default::default()
    };

    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let symbols = file.symbols().count();
    let constants = file
        .symbols()
        .filter(|s| s.name().is_ok_and(|n| n == "jaic.constants"))
        .count();

    assert_eq!(constants, 1);
    assert!(symbols < 100, "{symbols} symbols for 2000 literals");

    let text = String::from_utf8_lossy(&bytes);

    assert!(
        text.contains("literal number 1999"),
        "the strings are in the object"
    );
}
