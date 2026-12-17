//! A float local declared from an untyped constant in `#insert`ed text takes the type its uses
//! ask for, and the body is lowered a bounded number of times.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
}

/// Text made while compiling is made again for each lowering of the body, so a float local in it
/// must be found again by what it says, not by an id of its own.
#[test]
fn a_float_local_in_inserted_text_is_typed_from_its_uses() {
    for body in [
        r#"#insert "x := 1.5;";"#,
        r#"#insert #run "x := 1.5;";"#,
        r#"#insert "x := 1.5; y: float32 = x;";"#,
        r#"#insert "x := 1.5; z: float64 = x;";"#,
    ] {
        compile(&format!("main :: () {{ {body} }}")).unwrap_or_else(|e| panic!("{body}: {e}"));
    }
}
