//! Two static libraries can be linked into one program, whichever code generator wrote them and
//! however many objects each has. Both hold the same procedures of the standard library, which are
//! no symbols of the program's.
#![cfg(unix)]
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, jaic};

/// A module both libraries use, with a variable that each has of its own.
const SHARED: &str = r#"#import "Basic";
calls: s64;
count_call :: no_inline (name: string) -> string { calls += 1; return tprint("% %", name, calls); }
"#;

const LIBRARY: &str = r#"#import "Basic";
#import,file "shared.jai";

work :: no_inline (n: s64) -> s64 {
    table: [10] s64;
    for * table it.* = it_index * n;
    return table[n];
}

#program_export
NAME :: (n: s64) -> s64 #c_call {
    push_context,defer_pop {};
    print("% %\n", count_call("NAME"), work(n));
    return calls;
}
"#;

const PROGRAM: &str = r#"#include <stdio.h>
long first(long), second(long);
int main(void) {
    long total = first(3) + first(4) + second(5);
    fflush(stdout);
    printf("%ld\n", total);
    return 0;
}
"#;

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();

    assert!(
        output.status.success(),
        "{command:?}\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Builds the library `name` with `level` and the compiler arguments `args`.
fn build_library(dir: &Path, name: &str, level: &str, args: &[&str]) {
    let meta = format!(
        "#import \"Basic\";\n#import \"Compiler\";\n\n#run {{\n\
         \x20   w := compiler_create_workspace();\n\
         \x20   options := get_build_options(w);\n\
         \x20   options.output_type = .STATIC_LIBRARY;\n\
         \x20   options.output_executable_name = \"{name}\";\n\
         \x20   set_optimization(*options, .{level});\n\
         \x20   set_build_options(options, w);\n\
         \x20   add_build_file(\"{name}.jai\", w);\n\
         \x20   set_build_options_dc(.{{do_output = false}});\n\
         }}\n"
    );

    std::fs::write(
        dir.join(format!("{name}.jai")),
        LIBRARY.replace("NAME", name),
    )
    .unwrap();
    std::fs::write(dir.join("build.jai"), meta).unwrap();
    run(jaic!().arg("build.jai").args(args).current_dir(dir));
}

/// Two libraries built with `level` and `args`, linked by the C compiler and run.
fn link_two(level: &str, args: &[&str]) {
    let dir = TempDir::new(&format!("static-libraries-{level}{}", args.concat()));

    std::fs::write(dir.join("shared.jai"), SHARED).unwrap();
    std::fs::write(dir.join("main.c"), PROGRAM).unwrap();
    build_library(&dir, "first", level, args);
    build_library(&dir, "second", level, args);

    run(Command::new("cc")
        .args([
            "main.c",
            "first.a",
            "second.a",
            "-o",
            "program",
            "-lm",
            "-lpthread",
        ])
        .current_dir(&dir));

    assert_eq!(
        run(&mut Command::new(dir.join("program"))),
        "first 1 9\nfirst 2 16\nsecond 1 25\n4\n"
    );
}

#[test]
fn optimized_libraries_link_into_one_program() {
    link_two("OPTIMIZED", &[]);
}

/// More objects than the size of the program asks for, divided after and before the optimizer.
#[test]
fn optimized_libraries_of_many_objects_link_into_one_program() {
    link_two("OPTIMIZED", &["-dev_split_units", "6"]);
    link_two("OPTIMIZED", &["-codegen_units", "4"]);
}

#[test]
fn unoptimized_libraries_link_into_one_program() {
    link_two("DEBUG", &[]);
    link_two("DEBUG", &["-backend", "llvm", "-codegen_units", "4"]);
}

/// GNU `ld`, which an optimized Linux build links with, reads an archive only for what is missing
/// when it gets there: `needed` comes first here, before anything has asked for it.
#[test]
fn a_library_can_need_one_declared_before_it() {
    let dir = TempDir::new("static-libraries-order");

    for (name, code) in [
        ("needed", "int needed(void) { return 5; }\n"),
        (
            "outer",
            "int needed(void);\nint outer(void) { return needed() + 1; }\n",
        ),
    ] {
        std::fs::write(dir.join(format!("{name}.c")), code).unwrap();
        run(Command::new("cc")
            .args(["-c", &format!("{name}.c"), "-o", &format!("{name}.o")])
            .current_dir(&dir));
        run(Command::new("ar")
            .args(["rcs", &format!("{name}.a"), &format!("{name}.o")])
            .current_dir(&dir));
    }

    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n\
         needed :: #library,link_always \"needed\";\n\
         library :: #library \"outer\";\n\
         outer :: () -> s32 #foreign library;\n\
         main :: () { print(\"%\\n\", outer()); }\n",
    )
    .unwrap();
    run(jaic!()
        .args(["main.jai", "-O2", "-exe", "program"])
        .current_dir(&dir));
    assert_eq!(run(&mut Command::new(dir.join("program"))), "6\n");
}
