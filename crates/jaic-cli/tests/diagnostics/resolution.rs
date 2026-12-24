//! Unknown names, mismatches and missing modules and files.
use test_support::TempDir;

use super::{assert_in_order, jaic_on, stderr};

#[test]
fn unknown_identifier_suggests_a_visible_name() {
    let dir = TempDir::new("unknown-name");
    let output = jaic_on(
        &dir,
        "u.jai",
        "#import \"Basic\";\nmain :: () {\n    counter := 1;\n    print(\"%\\n\", countr);\n}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "u.jai:4:18: error[unknown-identifier]: unknown identifier",
            "countr",
            "help: a similar name exists: `counter`",
        ],
    );
    let output = jaic_on(
        &dir,
        "p.jai",
        "#import \"Basic\";\nmain :: () {\n    prnt(\"x\\n\");\n}\n",
        "-check",
        &[],
    );

    assert_in_order(&stderr(&output), &["help: a similar name exists: `print`"]);
    let output = jaic_on(
        &dir,
        "n.jai",
        "main :: () { x := qqqqqq; }\n",
        "-check",
        &[],
    );

    assert!(!stderr(&output).contains("help:"), "{}", stderr(&output));
}

#[test]
fn unknown_identifier_names_the_module_or_metaprogram_that_declares_it() {
    let dir = TempDir::new("unknown-module-name");
    // A standard-library name without its `#import`.
    let output = jaic_on(
        &dir,
        "i.jai",
        "main :: () {\n    print(\"hi\\n\");\n}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "i.jai:2:5: error[unknown-identifier]: unknown identifier `print`",
            "help: `print` is declared in the `Basic` module: add `#import \"Basic\";` to this file",
        ],
    );
    assert!(
        !stderr(&output).contains("other modules"),
        "{}",
        stderr(&output)
    );
    // A name several modules declare: the most used first, then the others.
    let output = jaic_on(
        &dir,
        "l.jai",
        "main :: () {\n    x := log(2.0);\n}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "help: `log` is declared in the `Basic` module: add `#import \"Basic\";` to this file",
            "help: other modules that declare `log`: `Math`, `Extensions/Testing`",
        ],
    );
    // A module used as a namespace: bind it to its name.
    let output = jaic_on(
        &dir,
        "n.jai",
        "main :: () {\n    x := Math.sqrt(2.0);\n}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "help: `Math` is the name of a module: import it under that name with `Math :: #import \"Math\";`",
        ],
    );
    // A constant a build metaprogram adds with `add_build_string`, checked on its own.
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("build.jai"),
        "#import \"Compiler\";\n#run {\n    w := compiler_create_workspace();\n    add_build_string(\"MODE :: 2;\", w);\n    add_build_file(\"src/main.jai\", w);\n}\n",
    )
    .unwrap();
    let output = jaic_on(
        &dir,
        "src/main.jai",
        "#import \"Basic\";\nmain :: () { print(\"%\\n\", MODE); }\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "error[unknown-identifier]: unknown identifier `MODE`",
            "help: `MODE` is added by `build.jai` (with `add_build_string`) when it builds this file: build through it, as in `jaic build.jai`",
        ],
    );
}

#[test]
fn mismatches_point_at_the_value_and_say_what_was_expected() {
    let dir = TempDir::new("mismatch");
    let cases: &[(&str, &[&str])] = &[
        (
            "main :: () {\n    x: int = \"hello\";\n}\n",
            &[
                "m.jai:2:14: error[type-mismatch]: type mismatch: expected `s64`, found `string`",
                "m.jai:2:8: note: expected because of this type",
            ],
        ),
        (
            "f :: (x: int) -> string {\n    return x;\n}\nmain :: () { f(1); }\n",
            &[
                "m.jai:2:12: error[type-mismatch]: type mismatch: expected `string`, found `s64`",
                "m.jai:1:18: note: expected because of this return type",
                "help: to turn a number into text, format it",
            ],
        ),
        (
            "g :: () -> int, bool {\n    return 1, \"no\";\n}\nmain :: () { g(); }\n",
            &[
                "m.jai:2:15: error[type-mismatch]: type mismatch: expected `bool`, found `string`",
                "m.jai:1:17: note: expected because of this return type",
            ],
        ),
        (
            "main :: () { a := 1.5; b: int = a; }\n",
            &[
                "error[type-mismatch]: type mismatch: expected `s64`, found `float32`",
                "help: convert with `cast(s64)`, which drops the fraction",
            ],
        ),
        (
            "f :: (a: int, b: float) {}\nmain :: () {\n    f(1, 2.0, 3);\n}\n",
            &[
                "m.jai:3:15: error[argument-count]: in call to `f`: too many arguments: it takes at most 2",
                "m.jai:1:1: note: `f` is declared here",
            ],
        ),
        (
            "f :: (count: int) {}\nmain :: () { f(cuont = 1); }\n",
            &[
                "error[call-mismatch]: in call to `f`: no parameter named `cuont`",
                "help: did you mean `count`?",
            ],
        ),
        (
            "f :: (a: int, b: int) {}\nmain :: () { f(1); }\n",
            &[
                "error[argument-count]: in call to `f`: missing argument for parameter `b`",
                "note: `f` is declared here",
                "help: pass a value for `b`",
            ],
        ),
        (
            "P :: struct { width: int; }\nmain :: () { p: P; p.widht = 1; }\n",
            &[
                "error[no-member]: type `P` has no member `widht`",
                "help: a member with a similar name exists: `width`",
            ],
        ),
        (
            "main :: () { x := 1; x := 2; }\n",
            &[
                "m.jai:1:22: error[proc-already-declared-scope]: `x` is already declared in this scope",
                "m.jai:1:14: note: `x` is first declared here",
                "help: to change its value, assign with `x = ...`",
            ],
        ),
        (
            // `n + "0"` is a byte; `*` takes no one-character string.
            "twice :: (n: u8) -> u8 { return n * \"2\"; }\nmain :: () {}\n",
            &[
                "error[binary-type-mismatch]: type mismatch: `u8` and `string` cannot be combined",
                "help: `\"2\"` is a string; for the character's code write `#char \"2\"`",
            ],
        ),
        (
            "#assert size_of(int) == 4;\nmain :: () {}\n",
            &["error[static-assert]: #assert failed: `size_of(int) == 4` is false"],
        ),
    ];

    for (source, expected) in cases {
        let output = jaic_on(&dir, "m.jai", source, "-check", &[]);

        assert_eq!(output.status.code(), Some(1), "{source}");
        assert_in_order(&stderr(&output), expected);
    }
}

#[test]
fn modify_without_polymorph_variables_is_reported_at_the_block() {
    let dir = TempDir::new("modify-without-polymorphs");
    let cases: &[(&str, &[&str])] = &[
        (
            // Called: the error is the declaration's, not the call's.
            "main :: () {\n    foo(5);\n}\nfoo :: (x: int) -> int #modify {\n    print(\"%\", x);\n    return x > 5;\n} {\n    return x + 1;\n}\n",
            &[
                "m.jai:4:24: error[modify-without-polymorphs]: `#modify` needs polymorph variables to modify, but `foo` has none",
                "help: if `x` should be known at compile time, bake it: `$x: int`",
                "help: `#modify` runs at compile time, once per polymorph, over the `$` parameters",
                "`x: int` is a runtime value",
            ],
        ),
        (
            // Never called.
            "main :: () {}\nbar :: () #modify { return true; } {}\n",
            &[
                "m.jai:2:11: error[modify-without-polymorphs]: `#modify` needs polymorph variables to modify, but `bar` has none",
                "add one for it to work on, or remove the block",
            ],
        ),
        (
            "main :: () {}\nFoo :: struct #modify { return true; } { a: int; }\n",
            &[
                "m.jai:2:15: error[modify-without-polymorphs]: `#modify` needs polymorph variables to modify, but `Foo` has none",
                "help: a struct's `#modify` runs at compile time over the struct's parameters",
            ],
        ),
    ];

    for (source, expected) in cases {
        let output = jaic_on(&dir, "m.jai", source, "-check", &[]);

        assert_eq!(output.status.code(), Some(1), "{source}");
        let text = stderr(&output);

        assert_in_order(&text, expected);
        assert!(!text.contains("in call to"), "{text}");
    }
}

/// An error in the body of a procedure `#modify` calls is at its statement, and the call that
/// needed the body is a note.
#[test]
fn an_error_in_a_body_modify_calls_stays_at_its_statement() {
    let dir = TempDir::new("modify-calls-a-wrong-body");
    let source = "never :: (T: Type) -> bool {\n    return false, \"no\";\n}\nf :: (x: $T) #modify never(T) {\n}\nmain :: () {\n    f(1);\n}\n";
    let output = jaic_on(&dir, "m.jai", source, "-check", &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_in_order(
        &stderr(&output),
        &[
            "m.jai:2:5: error[too-many-return-values]: too many return values",
            "m.jai:7:5: note: in call to `f`",
        ],
    );
}

/// The help line for importing the `Extensions` folder itself: every module in `stdlib/Extensions`
/// (a folder with a `module.jai`, or a `.jai` file) by its path, sorted.
fn extension_modules_hint() -> String {
    let mut modules: Vec<String> =
        std::fs::read_dir(test_support::repo::stdlib().join("Extensions"))
            .unwrap()
            .filter_map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();

                if entry.file_type().unwrap().is_dir() {
                    entry
                        .path()
                        .join("module.jai")
                        .is_file()
                        .then(|| format!("`Extensions/{name}`"))
                } else {
                    name.strip_suffix(".jai")
                        .map(|module| format!("`Extensions/{module}`"))
                }
            })
            .collect();

    modules.sort();
    format!(
        "help: `Extensions` is the folder of jaic's extension modules, not a module: import one of them by its path: {}",
        modules.join(", ")
    )
}

/// jaic's own modules live in stdlib/Extensions and are imported by that path: a bare name
/// (or the folder) says which import to write, a removed `long double` module names the built-in
/// types that replace it, and a moved module names where it is now and `jacket migrate`.
#[test]
fn an_extension_module_without_its_path_names_the_extensions_import() {
    let dir = TempDir::new("extension-module-path");
    let folder = extension_modules_hint();
    let cases: [(&str, &str); 6] = [
        (
            "Csv",
            "help: `Csv` is a jaic extension (not part of the base library), imported by its path: `#import \"Extensions/Csv\";`",
        ),
        (
            "Jaic_Extensions",
            "help: `Jaic_Extensions` was removed: use the built-in `float128`, or `#jaic_type long_double` for C's `long double`",
        ),
        (
            "Extensions/Long_Double",
            "help: `Extensions/Long_Double` was removed: use the built-in `float128`",
        ),
        ("Extensions", &folder),
        (
            "Extensions/SDL3",
            "help: `Extensions/SDL3` moved to `Extensions/Bindings/SDL3`: `jacket migrate` rewrites the import",
        ),
        (
            "Raylib",
            "help: `Raylib` moved to `Extensions/Bindings/Raylib`: `jacket migrate` rewrites the import",
        ),
    ];

    for (i, (name, help)) in cases.iter().enumerate() {
        let file = format!("e{i}.jai");
        let output = jaic_on(
            &dir,
            &file,
            &format!("#import \"{name}\";\nmain :: () {{}}\n"),
            "-check",
            &[],
        );

        assert_eq!(output.status.code(), Some(1), "{name}");
        let text = stderr(&output);

        assert_in_order(
            &text,
            &[
                &format!("error[module-not]: module `{name}` not found"),
                help,
            ],
        );
        assert!(!text.contains("looked for"), "{text}");
    }

    // With the path it resolves.
    let output = jaic_on(
        &dir,
        "ok.jai",
        "#import \"Extensions/Csv\";\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
}

#[test]
fn missing_module_lists_where_it_looked_and_a_close_name() {
    let dir = TempDir::new("missing-module");
    let output = jaic_on(
        &dir,
        "m.jai",
        "#import \"Basik\";\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);

    assert_in_order(
        &text,
        &[
            "m.jai:1:1: error[module-not]: module `Basik` not found",
            "note: looked for `Basik.jai` and `Basik/module.jai` in:",
            if cfg!(windows) {
                "\\modules"
            } else {
                "/modules"
            },
            if cfg!(windows) {
                "\\stdlib"
            } else {
                "/stdlib"
            },
            "help: a module with a similar name exists: `Basic`",
        ],
    );
    assert!(!text.contains("/../"), "{text}");
    // Nothing close: where modules go.
    let output = jaic_on(
        &dir,
        "n.jai",
        "#import \"Zzyzx_Engine\";\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &["help: a module of your own goes in a `modules` folder"],
    );
    // A module in a folder jaic does not search: say which `-import_dir` finds it.
    std::fs::create_dir_all(dir.join("libs/Gadgets")).unwrap();
    std::fs::write(dir.join("libs/Gadgets/module.jai"), "gadget :: 1;\n").unwrap();
    let output = jaic_on(
        &dir,
        "g.jai",
        "#import \"Gadgets\";\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "help: a module `Gadgets` exists in `libs`, which is not searched: pass `-import_dir libs`",
        ],
    );
}

#[test]
fn missing_import_folder_names_its_path() {
    let dir = TempDir::new("missing-import-dir");

    std::fs::create_dir_all(dir.join("empty")).unwrap();

    for (source, expected) in [
        (
            "#import,dir \"gone\";",
            "error[missing-file]: folder `gone` does not exist",
        ),
        (
            "#import,dir \"empty\";",
            "error[missing-file]: `empty` has no module.jai",
        ),
        (
            "#import,file \"gone.jai\";",
            "error[missing-file]: file `gone.jai` does not exist",
        ),
        // Module arguments after the path are not part of the path.
        (
            "#import,file \"../gone.jai\"(VALIDATION = true);",
            "error[missing-file]: file `../gone.jai` does not exist",
        ),
        (
            "#import,dir \"gone\"(VALIDATION = true);",
            "error[missing-file]: folder `gone` does not exist",
        ),
    ] {
        let output = jaic_on(
            &dir,
            "i.jai",
            &format!("{source}\nmain :: () {{}}\n"),
            "-check",
            &[],
        );

        assert_eq!(output.status.code(), Some(1));
        assert_in_order(
            &stderr(&output),
            &[
                expected,
                "help: `#import,file` and `#import,dir` paths are relative to the file that imports them",
            ],
        );
    }
}

#[test]
fn missing_load_file_says_where_it_looked() {
    let dir = TempDir::new("missing-load");

    std::fs::write(dir.join("helper.jai"), "helper :: () {}\n").unwrap();
    let output = jaic_on(
        &dir,
        "l.jai",
        "#load \"helpers.jai\";\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_eq!(output.status.code(), Some(1));
    assert_in_order(
        &stderr(&output),
        &[
            "l.jai:1:7: error[missing-file]: file `helpers.jai` does not exist",
            "note: looked for ",
            "helpers.jai",
            "help: a file with a similar name exists: `helper.jai`",
            "help: `#load` paths are relative to the file that loads them",
        ],
    );
}

#[test]
fn static_assert_shows_a_condition_that_starts_with_a_parenthesis() {
    let dir = TempDir::new("assert-paren");
    let output = jaic_on(
        &dir,
        "a.jai",
        "FLAGS :: 3;\n#assert (FLAGS & 1) == 0;\nmain :: () {}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &["#assert failed: `(FLAGS & 1) == 0` is false"],
    );
}

#[test]
fn error_in_a_macro_body_is_reported_at_the_call() {
    let dir = TempDir::new("macro-call-site");
    let output = jaic_on(
        &dir,
        "m.jai",
        "bad :: (x: int) #expand {\n    y: string = x;\n}\nmain :: () {\n    bad(1);\n}\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "m.jai:5:5: error[",
            "bad(1);",
            "m.jai:2:17: note: in the expansion of `bad`",
        ],
    );
}

#[test]
fn require_in_a_procedure_that_returns_a_value_points_at_the_call() {
    let dir = TempDir::new("require-returns-value");
    let output = jaic_on(
        &dir,
        "r.jai",
        "#import \"Basic\";\n#import \"Extensions/Testing\";\nhelper :: () -> int {\n    require_equal(1 + 1, 2);\n    return 5;\n}\nmain :: () { print(\"%\\n\", helper()); }\n",
        "-check",
        &[],
    );

    assert_in_order(
        &stderr(&output),
        &[
            "r.jai:4:5: error[missing-return-value-2]: missing return value",
            "require_equal(1 + 1, 2);",
            "checks.jai",
            "note: in the expansion of `require_equal`",
            "help: the procedure returns `s64`",
            "help: `require_equal` expands to a `return` from the procedure that calls it",
        ],
    );
}

#[test]
fn a_bare_return_that_leaves_only_the_macro_is_not_said_to_leave_the_caller() {
    let dir = TempDir::new("macro-own-return");
    let output = jaic_on(
        &dir,
        "r.jai",
        "m :: () -> int #expand {\n    return;\n}\nmain :: () { x := m(); }\n",
        "-check",
        &[],
    );
    let text = stderr(&output);

    assert_in_order(
        &text,
        &[
            "r.jai:4:19: error[missing-return-value-2]: missing return value",
            "help: the macro returns `s64`",
        ],
    );
    assert!(!text.contains("procedure"), "{text}");
}

#[test]
fn a_main_that_cannot_be_the_entry_point_is_an_error_in_every_mode() {
    let cases = [
        (
            "params.jai",
            "main :: (x: int) {}\n",
            "params.jai:1:9: error[proc-must]: `main` must not take parameters",
        ),
        (
            "nobody.jai",
            "libc :: #system_library \"libc\";\nmain :: () #foreign libc;\n",
            "nobody.jai:2:9: error[proc-must-body]: `main` must have a body",
        ),
        (
            "text.jai",
            "main :: () -> string { return \"one\"; }\n",
            "text.jai:1:9: error[proc-must]: `main` must return nothing or one integer",
        ),
        (
            "pair.jai",
            "main :: () -> s32, s32 { return 1, 2; }\n",
            "pair.jai:1:9: error[proc-must]: `main` must return nothing or one integer",
        ),
    ];

    for (file, source, want) in cases {
        for mode in ["-check", "-interp"] {
            let dir = TempDir::new("bad-main");
            let output = jaic_on(&dir, file, source, mode, &[]);
            let text = stderr(&output);

            assert_ne!(output.status.code(), Some(0), "{mode} {file}: {text}");
            assert!(text.contains(want), "{mode} {file}: {text}");
            assert!(!text.contains("never lowered"), "{mode} {file}: {text}");
        }
    }

    // A build has no program to write without `main`; under `-interp` the file's work is its
    // compile-time code, which already ran, so it succeeds.
    let dir = TempDir::new("no-main");
    let output = jaic_on(&dir, "none.jai", "X :: #run 1;\n", "", &[]);
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(3), "{text}");
    assert!(
        text.contains("has no `main` procedure, so there is no program to write"),
        "{text}"
    );
    let output = jaic_on(&dir, "none.jai", "X :: #run 1;\n", "-interp", &[]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "-interp: {}",
        stderr(&output)
    );
    // A build file turns its own output off, so it has nothing to run either way.
    let dir = TempDir::new("build-file");
    let source = "#import \"Compiler\";\n#run set_build_options_dc(.{do_output = false});\n";

    for mode in ["", "-interp"] {
        let output = jaic_on(&dir, "build.jai", source, mode, &[]);

        assert_eq!(output.status.code(), Some(0), "{mode}: {}", stderr(&output));
    }
}

#[test]
fn an_integer_from_main_is_the_exit_status() {
    let dir = TempDir::new("main-status");
    let output = jaic_on(
        &dir,
        "status.jai",
        "#import \"Basic\";\nmain :: () { exit(7); }\n",
        "-interp",
        &[],
    );

    assert_eq!(output.status.code(), Some(7), "{}", stderr(&output));
}

#[test]
fn a_main_inserted_by_compile_time_code_is_the_entry_point() {
    let dir = TempDir::new("late-main");
    let source = "#import \"Basic\";\n#insert #run make();\nmake :: () -> string { return \"main :: () { print(\\\"late\\\\n\\\"); }\"; }\n";
    let output = jaic_on(&dir, "late.jai", source, "-interp", &[]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "late\n");
}

/// A library the installation ships built (`bindings/<os>-<cpu>` beside the standard library) is
/// imported with no entry, and nothing in the project.
#[cfg(unix)]
#[test]
fn a_library_shipped_beside_the_stdlib_is_imported() {
    let install = test_support::TempDir::new("shipped-library");
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let cpu = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let module = install
        .path()
        .join(format!("bindings/{os}-{cpu}/Extensions/Bindings/Tiny"));

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(
        module.join("module.jai"),
        "tiny_answer :: () -> int { return 42; }\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
        install.path().join("stdlib"),
    )
    .unwrap();

    let program = install.path().join("main.jai");

    std::fs::write(
        &program,
        "#import \"Basic\";\n#import \"Extensions/Bindings/Tiny\";\nmain :: () { print(\"%\\n\", tiny_answer()); }\n",
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(&program)
        .arg("-interp")
        .env("JAIC_STDLIB", install.path().join("stdlib"))
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "42\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A module of the standard library imports a library the installation ships, which a checkout holds only once it has
/// been filled: the help is the command that fills it. A project's own import is built by the project.
#[cfg(unix)]
#[test]
fn a_shipped_library_a_checkout_lacks_names_the_command_that_builds_it() {
    let install = test_support::TempDir::new("unfilled-checkout");

    std::os::unix::fs::symlink(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
        install.path().join("stdlib"),
    )
    .unwrap();

    let said = |module: &str| {
        let program = install.path().join("main.jai");

        std::fs::write(
            &program,
            format!("#import \"{module}\";\nmain :: () {{}}\n"),
        )
        .unwrap();

        let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
            .arg(&program)
            .args(["-check", "-target", "aarch64-apple-macosx11.0"])
            .env("JAIC_STDLIB", install.path().join("stdlib"))
            .output()
            .unwrap();

        assert!(!output.status.success());
        stderr(&output)
    };
    let fill = format!(
        "jacket dep fill metal --out {}",
        install.path().join("bindings").display()
    );
    let imported = said("Metal");

    assert!(imported.contains(&fill), "{imported}");
    assert!(!imported.contains("jacket dep sync"), "{imported}");

    let direct = said("Extensions/Bindings/Metal");

    assert!(direct.contains("jacket dep sync"), "{direct}");
}

/// Each target has its own build of a library: the project's for it, else the shipped one,
/// which never stands for a version the project pins.
#[test]
fn a_build_of_a_library_serves_only_its_own_target() {
    let dir = test_support::TempDir::new("bindings-per-target");
    let tiny = |folder: &str, value: &str| {
        let module = dir.path().join(folder).join("Extensions/Bindings/Tiny");

        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(module.join("module.jai"), format!("WHICH :: {value};\n")).unwrap();
        dir.path().join(folder)
    };
    let arm = format!("linux-arm64={}", tiny("arm", "1").display());
    let x64 = format!("linux-x64={}", tiny("x64", "2").display());
    let program = dir.path().join("main.jai");

    std::fs::write(
        &program,
        "#import \"Extensions/Bindings/Tiny\";\n#assert WHICH == ifx CPU == .ARM64 then 1 else 2;\nmain :: () {}\n",
    )
    .unwrap();

    let check = |target: &str, extra: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
            .arg(&program)
            .args(["-check", "-target", target])
            .args(extra)
            .output()
            .unwrap()
    };
    let both = ["-bindings_dir", &arm, "-bindings_dir", &x64];

    for target in ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"] {
        let output = check(target, &both);

        assert!(output.status.success(), "{target}: {}", stderr(&output));
    }

    // This target has no build of its own.
    let (absent, built) = if cfg!(target_arch = "x86_64") {
        ("aarch64-unknown-linux-gnu", &both[2..])
    } else {
        ("x86_64-unknown-linux-gnu", &both[..2])
    };
    let output = check(absent, built);
    let said = stderr(&output);

    // No recipe writes `Tiny`, so no command is suggested for it.
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("jacket has no recipe for `Tiny`"), "{said}");
    assert!(!said.contains("jacket dep sync"), "{said}");
}

/// Run directly, jaic reads what `jacket dep sync` recorded: in the file's project, else beside the file. A library
/// with no build yet names the command with the file, which needs no project.
#[test]
fn plain_jaic_reads_the_libraries_dep_sync_built() {
    let dir = test_support::TempDir::new("synced-single");
    // Never this machine's own target, which the command would leave out.
    let (target, platform) = if cfg!(target_arch = "aarch64") {
        ("x86_64-unknown-linux-gnu", "linux-x64")
    } else {
        ("aarch64-unknown-linux-gnu", "linux-arm64")
    };
    let program = dir.path().join("main.jai");
    let check = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
            .args([program.to_str().unwrap(), "-check", "-target", target])
            .env_remove("JACKET_DRIVER")
            .env_remove("JACKET_RECIPES")
            .output()
            .unwrap()
    };

    std::fs::write(
        &program,
        "#import \"Extensions/Bindings/LZ4\";\nmain :: () {}\n",
    )
    .unwrap();

    let said = stderr(&check());

    assert!(
        said.contains(&format!(
            "run `jacket dep sync {} --target {target}`",
            program.display()
        )),
        "{said}"
    );

    let built = dir.path().join("built");
    let module = built.join("Extensions/Bindings/LZ4");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("module.jai"), "").unwrap();

    let record = jacket_config::bindings::Built {
        version: "1.11.1".into(),
        sha256: "ab".into(),
        shipped: true,
        target: target.into(),
        dir: built,
    };
    let file = jacket_config::bindings::Built::file(dir.path(), "lz4", platform);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, record.to_text()).unwrap();

    let output = check();

    assert!(output.status.success(), "{}", stderr(&output));
}

/// A recipe can write a second module under its own (`Extensions/Bindings/LZ4/Extra`). It is the same library: a
/// version the project pins keeps the shipped build of both out, and the help names the library.
#[cfg(unix)]
#[test]
fn a_module_under_a_library_is_pinned_and_built_with_it() {
    let dir = test_support::TempDir::new("nested-binding");
    // Never this machine's own target, which the help would leave out.
    let target = if cfg!(target_arch = "aarch64") {
        "x86_64-unknown-linux-gnu"
    } else {
        "aarch64-unknown-linux-gnu"
    };
    let program = dir.path().join("main.jai");

    std::fs::write(
        &program,
        "#import \"Extensions/Bindings/LZ4/Extra\";\nmain :: () {}\n",
    )
    .unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
        .args([program.to_str().unwrap(), "-check", "-target", target])
        .env_remove("JACKET_DRIVER")
        .env_remove("JACKET_RECIPES")
        .output()
        .unwrap();
    let said = stderr(&output);

    assert!(
        said.contains(&format!("jacket builds LZ4 for {target}")),
        "{said}"
    );

    // The shipped one of this machine serves only while no version is pinned.
    let platform = jaic::target::Target::host().bindings_platform().unwrap();
    let extra = dir.path().join(format!(
        "bindings/{platform}/Extensions/Bindings/Tiny/Extra"
    ));
    let stdlib = dir.path().join("stdlib");

    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(extra.join("module.jai"), "").unwrap();
    std::os::unix::fs::symlink(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
        &stdlib,
    )
    .unwrap();
    std::fs::write(
        &program,
        "#import \"Extensions/Bindings/Tiny/Extra\";\nmain :: () {}\n",
    )
    .unwrap();

    let check = |flags: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
            .args([program.to_str().unwrap(), "-check"])
            .args(flags)
            .env("JAIC_STDLIB", &stdlib)
            .output()
            .unwrap()
    };

    assert!(check(&[]).status.success(), "{}", stderr(&check(&[])));
    assert!(!check(&["-pinned_binding", "tiny"]).status.success());
}

#[test]
fn ifx_branches_that_give_several_values_must_agree() {
    let dir = TempDir::new("ifx-value-counts");

    for (body, expected) in [
        (
            "a, b := ifx c then two() else 5;",
            "the `then` branch of this `ifx` gives 2 values and the `else` branch gives 1 value",
        ),
        (
            "a, b: int; a, b = ifx c then 1 else two();",
            "the `then` branch of this `ifx` gives 1 value and the `else` branch gives 2 values",
        ),
        (
            "a, b := ifx true then two() else 5;",
            "the `then` branch of this `ifx` gives 2 values and the `else` branch gives 1 value",
        ),
        (
            "a, b := ifx c then two() else other();",
            "the `else` value is `string`",
        ),
    ] {
        let source = format!(
            "two :: () -> int, int {{ return 1, 2; }}\nother :: () -> int, string {{ return 1, \"\"; }}\nmain :: () {{ c := true; {body} }}\n"
        );
        let output = jaic_on(&dir, "i.jai", &source, "-check", &[]);

        assert_in_order(
            &stderr(&output),
            &["error[branches-ifx-different]", expected],
        );
    }
}
