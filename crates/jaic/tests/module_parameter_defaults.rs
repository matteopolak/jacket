//! A module parameter without a written type takes its type from its default.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};

const MODULE: &str = "#module_parameters (F := 1.5, N := 2);\nratio := F; count := N;\n";

fn check(import: &str, body: &str) -> Result<(), String> {
    let mut fs = VirtualFs::default();

    fs.insert("/lib/M/module.jai", MODULE.as_bytes());
    fs.insert(
        "/app/main.jai",
        format!("M :: #import \"M\"{import};\nmain :: () {{ {body} }}\n").as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/lib".into()];
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/app/main.jai"))
        .map_err(|error| error.render(&compiler.src.sources))
}

#[test]
fn an_integer_given_to_a_float_parameter_is_a_float() {
    check(
        "(F = 3)",
        "#assert type_of(M.ratio) == float32; #assert M.F / 4 == 0.75;",
    )
    .unwrap();
}

#[test]
fn a_value_of_another_kind_is_rejected() {
    for import in ["(N = main)", "(N = int)", "(F = int)"] {
        let error = check(import, "").expect_err(import);

        assert!(
            error.contains("module-parameter-invalid"),
            "{import}: {error}"
        );
    }
}
