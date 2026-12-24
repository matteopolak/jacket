//! `Module.name` for a name the module declares under `#scope_module` resolves, and warns outside
//! the module's own folder.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use std::sync::Arc;

use jaic::diagnostics::Code;
use jaic::sema::{Compiler, NativeFs, Options};
use test_support::TempDir;
use test_support::compiler::compile_with_stdlib;

const MODULE: &str = r##"Shapes :: #import,string #string END
Inner :: #import,string "#scope_export shared :: 7;";
#scope_export
using Inner;
open :: () -> int { return 1; }
inside :: () -> int { return secret() + LIMIT + counter; }

#scope_module
secret :: () -> int { return 2; }
LIMIT :: 3;
Hidden :: struct { x: int; }
counter := 5;
END;
"##;

/// The names the module-private warnings of `compiler` are about.
fn names(compiler: &Compiler) -> Vec<String> {
    compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::ModulePrivateName)
        .map(|w| w.message.split('`').nth(1).unwrap().to_string())
        .collect()
}

/// The names the module-private warnings of `body`, in `main`, are about.
fn warned(body: &str) -> Vec<String> {
    let source = format!("{MODULE}main :: () {{\n{body}\n}}\n");
    let (compiler, result) = compile_with_stdlib(&source);

    if let Err(e) = result {
        panic!("{}\n{source}", e.render(&compiler.src.sources));
    }

    names(&compiler)
}

#[test]
fn a_procedure_a_constant_a_type_and_a_variable_warn_at_each_use() {
    assert_eq!(warned("a := Shapes.secret();"), ["secret"]);
    assert_eq!(warned("a := Shapes.LIMIT;"), ["LIMIT"]);
    assert_eq!(warned("a: Shapes.Hidden;"), ["Hidden"]);
    assert_eq!(warned("Shapes.counter += 1;"), ["counter"]);
    assert_eq!(
        warned("a := Shapes.LIMIT;\nb := Shapes.LIMIT;"),
        ["LIMIT", "LIMIT"]
    );
}

#[test]
fn exported_names_used_names_and_the_module_itself_do_not_warn() {
    assert!(warned("a := Shapes.open() + Shapes.inside() + Shapes.shared;").is_empty());
}

/// Lays `files` out under a fresh folder, compiles the program at `main` with its `modules`
/// folder imported, and returns the names the module-private warnings are about.
fn warned_in(root: &TempDir, main: &str) -> Vec<String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![root.join("modules"), stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    if let Err(e) = compiler.compile_program(&root.join(main)) {
        panic!("{main}: {}", e.render(&compiler.src.sources));
    }

    names(&compiler)
}

fn write(root: &TempDir, path: &str, text: &str) {
    let path = root.join(path);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A program that imports `module` as `M` and names its private `secret`.
fn naming(module: &str) -> String {
    format!("M :: #import \"{module}\";\nmain :: () {{ a := M.secret(); }}\n")
}

#[test]
fn a_file_in_the_modules_own_folder_does_not_warn() {
    let root = TempDir::new("module-private-folder");
    let private = "#scope_module\nsecret :: () -> int { return 1; }\n";

    write(&root, "modules/Shapes/module.jai", private);
    write(&root, "modules/Shapes/Tool/main.jai", &naming("Shapes"));
    write(
        &root,
        "modules/Shapes/tests/deep/case.jai",
        &naming("Shapes"),
    );
    write(&root, "main.jai", &naming("Shapes"));

    assert!(warned_in(&root, "modules/Shapes/Tool/main.jai").is_empty());
    assert!(warned_in(&root, "modules/Shapes/tests/deep/case.jai").is_empty());
    assert_eq!(warned_in(&root, "main.jai"), ["secret"]);

    // The folder is compared as it really is, however the path to the file is written.
    assert!(warned_in(&root, "modules/Shapes/tests/../Tool/main.jai").is_empty());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            root.join("modules/Shapes/Tool/main.jai"),
            root.join("linked.jai"),
        )
        .unwrap();
        assert!(warned_in(&root, "linked.jai").is_empty());
    }
}

#[test]
fn neighbours_and_single_file_modules_warn() {
    let root = TempDir::new("module-private-neighbours");
    let private = "#scope_module\nsecret :: () -> int { return 1; }\n";
    // Each neighbour exports a procedure that names the private name of the module before it.
    let neighbour =
        "#import \"Basic\";\nM :: #import \"Shapes\";\nreach :: () -> int { return M.secret(); }\n";

    write(&root, "modules/Shapes/module.jai", private);
    write(&root, "modules/Other/module.jai", neighbour);
    write(&root, "modules/Shapes_Extra/module.jai", neighbour);
    write(&root, "modules/Single.jai", private);
    write(&root, "modules/beside.jai", &naming("Single"));
    write(
        &root,
        "other.jai",
        "#import \"Other\";\nmain :: () { a := reach(); }\n",
    );
    write(
        &root,
        "extra.jai",
        "#import \"Shapes_Extra\";\nmain :: () { a := reach(); }\n",
    );

    assert_eq!(warned_in(&root, "other.jai"), ["secret"]);
    assert_eq!(warned_in(&root, "extra.jai"), ["secret"]);
    assert_eq!(warned_in(&root, "modules/beside.jai"), ["secret"]);
}

#[test]
fn a_nested_module_is_inside_its_parent_and_not_the_other_way() {
    let root = TempDir::new("module-private-nested");

    write(
        &root,
        "modules/Outer/module.jai",
        "outer_reach :: () -> int { I :: #import \"Outer/Inner\"; return I.inner_secret(); }\n#scope_module\nsecret :: () -> int { return 1; }\n",
    );
    write(
        &root,
        "modules/Outer/Inner/module.jai",
        "reach :: () -> int { O :: #import \"Outer\"; return O.secret(); }\n#scope_module\ninner_secret :: () -> int { return 2; }\n",
    );
    write(
        &root,
        "up.jai",
        "#import \"Outer/Inner\";\nmain :: () { a := reach(); }\n",
    );
    write(
        &root,
        "down.jai",
        "#import \"Outer\";\nmain :: () { a := outer_reach(); }\n",
    );

    assert!(warned_in(&root, "up.jai").is_empty());
    assert_eq!(warned_in(&root, "down.jai"), ["inner_secret"]);
}
