//! Ours: the tests of a project see its `modules` folder, as a build of the program beside it does.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

#[test]
fn unit_and_golden_tests_import_the_projects_modules() {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let project = TempDir::new("jacket-project-modules");
    let files = [
        ("jacket.toml", "[project]\nentry = [\"main.jai\"]\n"),
        (
            "modules/Twice/module.jai",
            "twice :: (x: int) -> int { return x * 2; }\n",
        ),
        (
            "main.jai",
            "#import \"Basic\";\n#import \"Twice\";\nmain :: () { print(\"%\\n\", twice(2)); }\n",
        ),
        (
            "tests/unit.jai",
            "#import \"Extensions/Testing\";\n#import \"Twice\";\n\
             unit_sees_it :: () { expect(twice(2) == 4); } @test\n",
        ),
        (
            "tests/golden.jai",
            "#import \"Basic\";\n#import \"Twice\";\nmain :: () { print(\"%\\n\", twice(3)); }\n\
             //= stdout\n//| 6\n",
        ),
    ];

    for (name, text) in files {
        let path = project.join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    let out = Command::new(env!("CARGO_BIN_EXE_jacket"))
        .args(["test", "--interp"])
        .current_dir(&*project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("start jacket");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
    assert!(text.contains("2 passed"), "{text}");
}
