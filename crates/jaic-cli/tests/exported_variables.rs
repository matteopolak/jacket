//! `#program_export` on a variable gives it the name written, for the linker and for a loader, and
//! `#elsewhere` of that name in the same program is that variable.
use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, jaic};

/// Every code generator that writes a native object, with an optimization level.
const BACKENDS: [&[&str]; 4] = [
    &["-backend", "direct"],
    &["-backend", "cranelift"],
    &["-backend", "llvm"],
    &["-O2"],
];

fn built(dir: &Path, args: &[&str]) -> Output {
    let output = jaic!()
        .arg("-quiet")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{args:?}\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

/// The module names two variables of the program: one by its own name, one by the name given.
/// Compile-time code goes through both names too.
#[test]
fn elsewhere_in_the_same_program_is_the_exported_variable() {
    const MODULE: &str = "counter: s32 #elsewhere;\n\
        renamed: s64 #elsewhere;\n\
        pointer: *s32 = *counter;\n\
        bump :: no_inline () { counter += 1; renamed += 10; }\n\
        address :: no_inline () -> *s32 { return *counter; }\n";

    const MAIN: &str = "#import \"Basic\";\n\
        M :: #import,file \"module.jai\";\n\
        #program_export\ncounter: s32 = 41;\n\
        #program_export \"renamed\"\ninternal_name := 5;\n\
        check :: () {\n\
            M.bump();\n\
            print(\"% % % %\\n\", counter, internal_name, *counter == M.address(), *counter == M.pointer);\n\
        }\n\
        #run check();\n\
        main :: () { check(); }\n";

    const EXPECTED: &str = "42 15 true true\n";

    let dir = TempDir::new("exported-variable-elsewhere");

    dir.write("module.jai", MODULE);
    dir.write("main.jai", MAIN);
    // The `#run`, then the program.
    assert_eq!(
        stdout(&built(&dir, &["-interp", "main.jai"])),
        EXPECTED.repeat(2)
    );

    let program = format!("program{}", std::env::consts::EXE_SUFFIX);

    for backend in BACKENDS {
        built(&dir, &[backend, &["main.jai", "-exe", &program]].concat());

        let run = Command::new(dir.join(&program)).output().unwrap();

        assert!(run.status.success(), "{backend:?}");
        assert_eq!(stdout(&run), EXPECTED, "{backend:?}");
    }
}

/// A C program finds the variables of a shared library by name, and reads and writes what the
/// library reads and writes. Nothing in the library names `unused`.
#[cfg(unix)]
#[test]
fn a_loader_finds_the_variables_of_a_shared_library() {
    const LIBRARY: &str = "#program_export\nvalue: s32 = 41;\n\
        #program_export \"unused_by_the_library\"\nunused: [3] s64 = .[1, 2, 3];\n\
        #program_export\nconstants :: () -> *s32 #c_call #no_context { return *value; }\n\
        #program_export\nread_value :: () -> s32 #c_call #no_context { value += 1; return value; }\n";

    const HOST: &str = r#"#include <dlfcn.h>
#include <stdio.h>
int main(void) {
    void *library = dlopen("./library.so", RTLD_NOW);
    if (!library) { puts(dlerror()); return 1; }
    int *value = dlsym(library, "value");
    long long *unused = dlsym(library, "unused_by_the_library");
    int *(*address)(void) = (int *(*)(void))dlsym(library, "constants");
    int (*read_value)(void) = (int (*)(void))dlsym(library, "read_value");
    if (!value || !unused) { puts("not exported"); return 1; }
    printf("%d %d ", *value, address() == value);
    *value = 6;
    int after = read_value();
    printf("%d %d %lld\n", after, *value, unused[2]);
    return 0;
}
"#;

    let dir = TempDir::new("exported-variable-library");

    dir.write("library.jai", LIBRARY);
    dir.write("host.c", HOST);
    assert!(
        Command::new("cc")
            .args(["host.c", "-o", "host", "-ldl"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );

    for backend in BACKENDS {
        built(
            &dir,
            &[backend, &["library.jai", "-shared", "-exe", "library.so"]].concat(),
        );

        let run = Command::new(dir.join("host"))
            .current_dir(&dir)
            .output()
            .unwrap();

        assert_eq!(stdout(&run), "41 1 7 7 3\n", "{backend:?}");
    }
}

/// The objects of the other systems say it too: a Windows one lists the variable for a DLL's export
/// table, as data, and a macOS one has the plain name.
#[test]
fn objects_for_windows_and_macos_export_the_variable() {
    const SOURCE: &str = "#program_export\nvalue: s32 = 41;\n\
        #program_export\nget :: () -> s32 #c_call #no_context { return value; }\n\
        #run {\n\
            b :: #import \"Compiler\";\n\
            options := b.get_build_options();\n\
            options.output_type = .OBJECT_FILE;\n\
            b.set_build_options(options);\n\
        }\n";

    let dir = TempDir::new("exported-variable-objects");

    dir.write("library.jai", SOURCE);

    for (backend, target) in [
        ("direct", "x86_64-pc-windows-msvc"),
        ("cranelift", "x86_64-pc-windows-msvc"),
        ("llvm", "x86_64-pc-windows-msvc"),
        ("direct", "aarch64-apple-darwin"),
        ("cranelift", "aarch64-apple-darwin"),
        ("llvm", "aarch64-apple-darwin"),
    ] {
        built(
            &dir,
            &[
                "-backend",
                backend,
                "-target",
                target,
                "library.jai",
                "-exe",
                "library.o",
            ],
        );

        let bytes = std::fs::read(dir.join("library.o")).unwrap();
        let holds = |text: &str| bytes.windows(text.len()).any(|at| at == text.as_bytes());

        if target.contains("windows") {
            assert!(holds("/EXPORT:value,DATA"), "{backend}");
            assert!(holds("/EXPORT:get"), "{backend}");
        } else {
            // A variable of the object's own has a hash after its name.
            assert!(holds("\0_value\0"), "{backend}");
        }
    }
}

/// A build that takes the declarations from a cache exports what the first one did.
#[test]
fn a_warm_cache_keeps_the_export() {
    let dir = TempDir::new("exported-variable-cache");

    std::fs::create_dir_all(dir.join("modules/Shared")).unwrap();
    dir.write(
        "modules/Shared/module.jai",
        "#program_export \"shared_total\"\ntotal: s64 = 7;\n",
    );
    dir.write(
        "main.jai",
        "#import \"Basic\";\n#import \"Shared\";\nshared_total: s64 #elsewhere;\n\
         main :: () { shared_total += 1; print(\"%\\n\", total); }\n",
    );

    let program = format!("program{}", std::env::consts::EXE_SUFFIX);

    for backend in BACKENDS {
        let cache = format!("cache{}", backend.concat());
        let build = |cache: &[&str]| {
            built(
                &dir,
                &[
                    backend,
                    cache,
                    &["-import_dir", "modules", "main.jai", "-exe", &program],
                ]
                .concat(),
            );
            std::fs::read(dir.join(&program)).unwrap()
        };
        let clean = build(&[]);
        let cold = build(&["-cache", &cache]);
        let warm = build(&["-cache", &cache]);

        assert!(clean == cold && cold == warm, "{backend:?}");

        let run = Command::new(dir.join(&program)).output().unwrap();

        assert_eq!(stdout(&run), "8\n", "{backend:?}");
    }
}

#[test]
fn what_has_no_storage_of_its_own_cannot_be_exported() {
    let dir = TempDir::new("exported-variable-errors");

    for (source, message) in [
        (
            "#program_export\nLIMIT :: 5;\n",
            "`#program_export` marks a procedure or a global variable, not a constant",
        ),
        (
            "#program_export\nPoint :: struct { x: s32; }\n",
            "`#program_export` marks a procedure or a global variable, not a constant",
        ),
        (
            "f :: () {\n#program_export\nlocal: s32;\n}\n#run f();\n",
            "`#program_export` marks a procedure or a global variable, not a local variable",
        ),
        (
            "Point :: struct {\n#program_export\nx: s32;\n}\n#run print(\"%\", size_of(Point));\n",
            "`#program_export` marks a procedure or a global variable, not a struct member",
        ),
        (
            "#program_export\nother: s32 #elsewhere;\n",
            "`#program_export` cannot mark `other`, which is declared `#elsewhere`",
        ),
        (
            "#program_export \"one\"\na, b: s32;\n",
            "`#program_export \"one\"` names one variable, not 2",
        ),
        (
            "#program_export\nsame: s32;\n#program_export \"same\"\nother: s32;\n",
            "`same` is exported twice",
        ),
        (
            "#program_export\nsame :: () #c_call {}\n#program_export \"same\"\nother: s32;\n",
            "`same` is exported twice",
        ),
    ] {
        dir.write(
            "main.jai",
            format!("#import \"Basic\";\n{source}main :: () {{}}\n"),
        );

        let output = jaic!()
            .args(["-check", "main.jai"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(!output.status.success(), "{source}");

        let code = if message.ends_with("exported twice") {
            "duplicate-program-export"
        } else {
            "misplaced-program-export"
        };

        assert!(
            stderr.contains(&format!("error[{code}]: {message}")),
            "{source}{stderr}"
        );
    }
}
