//! Where the generated declarations of a library (`Extensions/Bindings/<Name>`) are read from.
#![cfg(unix)]
use std::path::PathBuf;
use std::process::{Command, Output};

use test_support::TempDir;

use super::*;

/// An installation with this repository's standard library, and a program beside it.
struct Installation {
    dir: TempDir,
}

impl Installation {
    fn new(name: &str, program: &str) -> Installation {
        let dir = TempDir::new(name);

        std::fs::create_dir_all(dir.path().join("jacket")).unwrap();
        std::os::unix::fs::symlink(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
            dir.path().join("jacket/stdlib"),
        )
        .unwrap();
        std::fs::write(dir.path().join("main.jai"), program).unwrap();
        Installation {
            dir,
        }
    }

    /// Writes the module `Tiny` with `text` into `folder` and returns the folder.
    fn tiny(&self, folder: &str, text: &str) -> PathBuf {
        let folder = self.dir.path().join(folder);
        let module = folder.join("Extensions/Bindings/Tiny");

        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(module.join("module.jai"), text).unwrap();
        folder
    }

    fn jaic(&self, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_jaic"))
            .arg(self.dir.path().join("main.jai"))
            .args(flags)
            .env("JAIC_STDLIB", self.dir.path().join("jacket/stdlib"))
            .env_remove("JACKET_DRIVER")
            .env_remove("JACKET_RECIPES")
            .output()
            .unwrap()
    }

    fn prints(&self, flags: &[&str]) -> String {
        let output = self.jaic(&[&["-interp"], flags].concat());

        assert!(output.status.success(), "{}", stderr(&output));
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }
}

const SHOW: &str = "#import \"Basic\";\nTiny :: #import \"Extensions/Bindings/Tiny\";\nmain :: () { print(\"%\\n\", Tiny.WHICH); }\n";

/// The declarations of a recipe's default version serve every target until a build is there: the installation's for the
/// target, then the project's own.
#[test]
fn a_build_of_a_library_comes_before_its_default_declarations() {
    let installed = Installation::new("bindings-order", SHOW);
    let platform = jaic::target::Target::host().bindings_platform().unwrap();

    installed.tiny("jacket/bindings/any", "WHICH :: \"default\";\n");
    assert_eq!(installed.prints(&[]), "default");
    // A module kept from the last build does not hide an edit.
    installed.tiny("jacket/bindings/any", "WHICH :: \"edited\";\n");
    assert_eq!(installed.prints(&[]), "edited");

    for target in [
        "aarch64-apple-macosx11.0",
        "x86_64-pc-windows-msvc",
        "x86_64-pc-windows-gnu",
        "s390x-unknown-linux-gnu",
    ] {
        let output = installed.jaic(&["-check", "-target", target]);

        assert!(output.status.success(), "{target}: {}", stderr(&output));
    }

    installed.tiny(
        &format!("jacket/bindings/{platform}"),
        "WHICH :: \"installed\";\n",
    );
    assert_eq!(installed.prints(&[]), "installed");

    let built = installed.tiny("built", "WHICH :: \"added\";\n");
    let built = format!("{platform}={}", built.display());

    assert_eq!(installed.prints(&["-bindings_dir", &built]), "added");
}

/// A version the project asks for is never replaced by the default one.
#[test]
fn a_pinned_library_that_is_not_built_is_an_error() {
    let installed = Installation::new("bindings-pinned", SHOW);

    installed.tiny("jacket/bindings/any", "WHICH :: \"default\";\n");
    let output = installed.jaic(&["-check", "-pinned_binding", "tiny"]);
    let said = stderr(&output);

    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("module `Extensions/Bindings/Tiny` not found"),
        "{said}"
    );
}

/// A library's declarations name Windows' types by the modules behind `Windows`, as the standard library does, so a program
/// can have a `Windows` module of its own. The program itself still can't import those.
#[test]
fn a_library_reads_the_windows_types_whatever_windows_module_the_program_has() {
    const TARGET: [&str; 3] = ["-check", "-target", "x86_64-pc-windows-msvc"];

    let installed = Installation::new(
        "bindings-own-windows",
        "#import \"Windows\";\nTiny :: #import \"Extensions/Bindings/Tiny\";\n#assert MINE == 7 && size_of(Tiny.Window) == 8;\nmain :: () {}\n",
    );
    let tiny = "#import \"internal/bindings/windows-api\";\nWindow :: HWND;\n";
    let own = installed.dir.path().join("modules/Windows");

    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("module.jai"), "MINE :: 7;\n").unwrap();
    installed.tiny("jacket/bindings/any", tiny);
    let output = installed.jaic(&TARGET);

    assert!(output.status.success(), "{}", stderr(&output));

    let built = format!("windows-x64={}", installed.tiny("built", tiny).display());
    let output = installed.jaic(&[&TARGET[..], &["-bindings_dir", &built]].concat());

    assert!(output.status.success(), "{}", stderr(&output));

    std::fs::write(
        own.join("module.jai"),
        "#import \"internal/bindings/windows-api\";\nMINE :: 7;\n",
    )
    .unwrap();
    let output = installed.jaic(&TARGET);
    let said = stderr(&output);

    assert!(
        said.contains("standard-library internal sources are private"),
        "{said}"
    );
}

/// Whoever rebuilds on a change has the declarations among the files to watch.
#[test]
fn the_default_declarations_are_among_the_files_a_program_reads() {
    let installed = Installation::new("bindings-deps", SHOW);

    installed.tiny("jacket/bindings/any", "WHICH :: \"default\";\n");
    let output = installed.jaic(&["-check", "-deps"]);
    let listed = String::from_utf8_lossy(&output.stdout).into_owned() + &stderr(&output);

    assert!(
        listed.contains("bindings/any/Extensions/Bindings/Tiny/module.jai"),
        "{listed}"
    );
}
