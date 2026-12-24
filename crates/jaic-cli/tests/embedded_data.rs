//! Byte data in globals (string literals, constant tables, zero-padded arrays and pointers between
//! them) reaches the executable intact at every optimization level.
use std::process::Command;

use test_support::TempDir;
use test_support::jaic;

const SOURCE: &str = r#"#import "Basic";

Table :: struct {
    head: [4] u8;
    name: *u8;
    tail: [6] u8;
    wide: [3] u16;
}

bytes := u8.[0, 1, 2, 254, 255, 0, 0, 128];
zeros: [64] u8;
partial := u8.[0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0];
text := "a\0b\xffc";
table := Table.{ .[1, 2, 3, 4], "name".data, .[0, 0, 7, 0, 0, 0], .[1, 65535, 3] };
words : [5] s32 = .[-1, 0, 2, 0, 100000];

main :: () {
    sum := 0;
    for bytes sum = sum * 31 + it;
    print("bytes %\n", sum);
    zero_sum := 0;
    for zeros zero_sum += it;
    print("zeros % %\n", zeros.count, zero_sum);
    print("partial % %\n", partial[7], partial[11]);
    print("text % % % % % %\n", text.count, text[0], text[1], text[2], text[3], text[4]);
    print("table % % % %\n", table.head[3], table.name[2], table.tail[2], table.wide[1]);
    print("words % % %\n", words[0], words[2], words[4]);
}
"#;

fn build_and_run(level: &str) -> String {
    let dir = TempDir::new(&format!("embedded-data-{level}"));

    std::fs::write(dir.join("main.jai"), SOURCE).unwrap();
    let exe = dir.join(if cfg!(windows) {
        "out.exe"
    } else {
        "out"
    });
    let build = jaic!()
        .args(["main.jai", level, "-exe"])
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());
    String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n")
}

#[test]
fn global_byte_data_survives_unoptimized_and_optimized_builds() {
    let mut sum: i64 = 0;

    for b in [0, 1, 2, 254, 255, 0, 0, 128] {
        sum = sum * 31 + b;
    }

    let expected = format!(
        "bytes {sum}\nzeros 64 0\npartial 9 0\ntext 5 97 0 98 255 99\n\
         table 4 109 7 65535\nwords -1 2 100000\n"
    );

    assert_eq!(build_and_run("-O0"), expected);
    assert_eq!(build_and_run("-O2"), expected);
}

/// Data that compile-time code placed in the program points at other such data (the import path
/// list of the build options names its strings). Each pointer is a relocation to that data, not the
/// address the compiler's own memory held it at, so two builds of one program in one folder produce
/// the same code in every unit.
#[test]
fn compile_time_data_pointers_name_their_targets_in_every_unit() {
    let dir = TempDir::new("embedded-data-pointers");

    std::fs::write(
        dir.join("main.jai"),
        r#"#import "Basic";
#import "Compiler";

folders :: #run get_build_options().import_path;

main :: () {
    for folders print("%\n", it.count > 0);
}
"#,
    )
    .unwrap();

    let build = || {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();

            if path.extension().is_some_and(|e| e == "ll") {
                std::fs::remove_file(path).unwrap();
            }
        }

        let output = jaic!()
            .args([
                "main.jai",
                "-O2",
                "-codegen_units",
                "3",
                "-backend",
                "llvm",
                "-threads",
                "1",
                "-no_color",
                "-exe",
                "out",
                "-emit_ir",
                "main.ll",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut units: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "ll"))
            .collect();

        units.sort();
        units
            .into_iter()
            .map(|path| (path.clone(), std::fs::read_to_string(path).unwrap()))
            .collect::<Vec<_>>()
    };
    let first = build();
    let second = build();

    assert!(first.len() > 1, "the build was not divided: {first:?}");
    assert!(
        first
            .iter()
            .any(|(_, ir)| ir.contains("ptr @compiler.global_data.")),
        "no compile-time data points at other compile-time data"
    );
    assert_eq!(first, second);
}

/// Fails if the executable `exe` holds a global that only compile-time code uses: its context, its
/// temporary storage or the result of a `#run`.
#[cfg(not(windows))]
fn assert_no_compile_time_globals(exe: &std::path::Path) {
    let names = test_support::toolchain::symbols(exe);
    let kept: Vec<_> = names
        .iter()
        .filter(|name| {
            [
                "compile_time_context",
                "compile_time_temporary",
                "run.result",
            ]
            .iter()
            .any(|global| name.contains(global))
        })
        .collect();

    assert!(names.len() > 10, "{names:?}");
    assert!(kept.is_empty(), "{}: {kept:?}", exe.display());
}

/// A program that lists its globals describes the ones it has, not those of its compile-time code,
/// and so does one that a metaprogram builds in a workspace of its own.
#[test]
#[cfg(not(windows))]
fn a_program_that_lists_its_globals_holds_none_of_its_compile_time_code() {
    const LISTS: &str = r#"#import "Basic";
#import "Compiler";

squares :: #run make();

make :: () -> [4] int {
    context.allocator = context.allocator;
    text := tprint("%", 3);
    result: [4] int;
    for * result it.* = it_index * it_index + text.count;
    return result;
}

main :: () {
    print("% %\n", get_runtime_info().global_data_info.segment_info.count > 0, squares[2]);
}
"#;

    const BUILDS: &str = r#"
#run {
    w := compiler_create_workspace("inner");
    options := get_build_options();
    options.output_executable_name = "inner";
    options.output_path = #filepath;
    set_build_options(options, w);
    add_build_file(tprint("%/inner.jai", #filepath), w);
}
"#;

    for backend in ["llvm", "cranelift", "direct"] {
        let dir = TempDir::new(&format!("compile-time-globals-{backend}"));

        std::fs::write(dir.join("inner.jai"), LISTS).unwrap();
        std::fs::write(dir.join("main.jai"), format!("{LISTS}{BUILDS}")).unwrap();

        let build = jaic!()
            .args(["-backend", backend, "main.jai", "-exe"])
            .arg(dir.join("outer"))
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );

        for name in ["outer", "inner"] {
            let exe = dir.join(name);
            let run = Command::new(&exe).output().unwrap();

            assert_eq!(String::from_utf8_lossy(&run.stdout), "true 5\n", "{name}");
            assert_no_compile_time_globals(&exe);
        }
    }
}
