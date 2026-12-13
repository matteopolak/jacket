//! Input the playground rejects before compiling is reported as `playground-input`.
use std::collections::BTreeMap;

use jai_wasm::play::{PlayIo, PlayOptions, run_with_library};

fn rejected(main: &str, library_root: Option<&str>) -> Vec<(String, &'static str)> {
    let files = BTreeMap::from([("main.jai".to_string(), b"main :: () {}".to_vec())]);
    let result = run_with_library(
        &files,
        main,
        PlayOptions {
            compile_only: true,
            ..PlayOptions::default()
        },
        &PlayIo::default(),
        library_root,
    );

    assert_eq!(result.failure_phase, Some("input"), "{result:?}");
    result
        .diagnostics
        .into_iter()
        .map(|d| (d.message, d.code))
        .collect()
}

#[test]
fn a_main_file_that_was_not_supplied() {
    // The code is `Code::PlaygroundInput`, named `[playground-input]` in the diagnostics list.
    assert_eq!(
        rejected("absent.jai", None),
        [(
            "main file 'absent.jai' was not supplied".to_string(),
            "playground-input"
        )]
    );
}

#[test]
fn a_library_root_that_leaves_the_workspace() {
    assert_eq!(
        rejected("main.jai", Some("../stdlib")),
        [(
            "supplied library root must be a relative workspace directory containing its prelude"
                .to_string(),
            "playground-input"
        )]
    );
}
