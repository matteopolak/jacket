//! `jaic -check -emit_references`: the standard library declarations a program's own files use.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

const PROGRAM: &str = r#"#import "Basic";
#import "Math";
M :: #import "Math";

walk :: (using v: Vector3) -> float { return x + y; }
mode_of :: (m: Allocator_Mode) -> bool { return m == .FREE; }
Root :: #run M.sqrt(4.0);

main :: () {
    v: Vector3;
    print("%\n", walk(v));
    a: [..] s32;
    array_add(*a, 1);
    f := mode_of(.ALLOCATE);
    print("%\n", M.PI);
}
"#;

fn jaic(file: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(file)
        .args(extra)
        .current_dir(file.parent().unwrap())
        .output()
        .unwrap()
}

/// The `module name kind line` of each reference to a declaration, one per use, sorted.
fn references(list: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(list).unwrap();

    text.lines()
        .map(|line| {
            let field = |key: &str| {
                let at = line.find(&format!("\"{key}\":")).unwrap() + key.len() + 3;
                let rest = &line[at..];
                let rest = rest.strip_prefix('"').unwrap_or(rest);

                rest[..rest.find(['"', ',', '}']).unwrap()].to_string()
            };
            let used = &line[line.find("\"used\"").unwrap()..];
            let used_line = used[used.find("\"line\":").unwrap() + 7..]
                .split(',')
                .next()
                .unwrap();

            format!(
                "{} {} {} used on line {used_line}",
                field("module"),
                field("name"),
                field("kind")
            )
        })
        .collect()
}

fn checked(name: &str, source: &str) -> (TempDir, Vec<String>) {
    let dir = TempDir::new(name);

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let list = dir.join("refs.jsonl");
    let output = jaic(
        &dir.join("main.jai"),
        &["-check", "-emit_references", list.to_str().unwrap()],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let found = references(&list);

    (dir, found)
}

#[test]
fn lists_what_the_program_uses_from_the_library() {
    let (_dir, found) = checked("emit-references", PROGRAM);
    let has = |entry: &str| {
        assert!(
            found.iter().any(|f| f == entry),
            "{entry}\n{}",
            found.join("\n")
        );
    };

    has("Basic print procedure used on line 11");
    has("Basic array_add procedure used on line 13");
    has("Math Vector3 struct used on line 5");
    has("Math sqrt procedure used on line 7");
    has("Math PI constant used on line 15");
    has("prelude Allocator_Mode enum used on line 6");
}

#[test]
fn names_a_field_through_using_and_an_enum_value_by_inference() {
    let (_dir, found) = checked("emit-references-members", PROGRAM);
    let has = |entry: &str| {
        assert!(
            found.iter().any(|f| f == entry),
            "{entry}\n{}",
            found.join("\n")
        );
    };

    has("Math Vector3.x field used on line 5");
    has("prelude Allocator_Mode.FREE enum value used on line 6");
    has("prelude Allocator_Mode.ALLOCATE enum value used on line 14");
}

#[test]
fn leaves_out_the_programs_own_declarations_and_modules() {
    let (_dir, found) = checked("emit-references-own", PROGRAM);

    assert!(
        !found
            .iter()
            .any(|f| f.contains(" walk ") || f.contains(" Root "))
    );
    assert!(!found.iter().any(|f| f.split(' ').nth(1) == Some("")));
}

#[test]
fn a_failed_compile_writes_nothing() {
    let dir = TempDir::new("emit-references-error");

    std::fs::write(dir.join("main.jai"), "main :: () { missing(); }\n").unwrap();
    let list = dir.join("refs.jsonl");
    let output = jaic(
        &dir.join("main.jai"),
        &["-check", "-emit_references", list.to_str().unwrap()],
    );

    assert!(!output.status.success());
    assert!(!list.exists());
}

#[test]
fn lists_the_operator_overload_an_operator_runs() {
    let source = "#import \"Basic\";\n#import \"Math\";\nmain :: () {\n    a := Vector3.{1, 2, 3};\n    b := a + a;\n    print(\"%\\n\", b == a);\n}\n";
    let (_dir, found) = checked("emit-references-operators", source);
    let has = |entry: &str| {
        assert!(
            found.iter().any(|f| f == entry),
            "{entry}\n{}",
            found.join("\n")
        );
    };

    has("Math operator+ procedure used on line 5");
    has("Math operator== procedure used on line 6");
}

#[test]
fn only_a_check_writes_the_list() {
    let dir = TempDir::new("emit-references-interp");

    std::fs::write(dir.join("main.jai"), PROGRAM).unwrap();
    let list = dir.join("refs.jsonl");
    let output = jaic(
        &dir.join("main.jai"),
        &["-interp", "-emit_references", list.to_str().unwrap()],
    );

    assert!(output.status.success());
    assert!(!list.exists());
}

#[test]
fn lists_unary_and_index_operator_overloads() {
    let source = "#import \"Basic\";\n#import \"Math\";\n#import \"Bit_Array\";\nmain :: () {\n    q: Quaternion;\n    n := -q;\n    bits := make_bit_array(8);\n    bits[2] = true;\n    print(\"%\\n\", bits[2]);\n}\n";
    let (_dir, found) = checked("emit-references-unary-index", source);
    let has = |entry: &str| {
        assert!(
            found.iter().any(|f| f == entry),
            "{entry}\n{}",
            found.join("\n")
        );
    };

    has("Math operator- procedure used on line 6");
    has("Bit_Array operator[]= procedure used on line 8");
    has("Bit_Array operator[] procedure used on line 9");
}

#[test]
fn lists_the_parameters_a_call_passes() {
    let source = "#import \"Basic\";\nmain :: () {\n    a: [..] s32;\n    array_reserve(*a, 4);\n    print(\"%\\n\", a.count);\n}\n";
    let dir = TempDir::new("emit-references-passed");

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let list = dir.join("refs.jsonl");
    let output = jaic(
        &dir.join("main.jai"),
        &["-check", "-emit_references", list.to_str().unwrap()],
    );

    assert!(output.status.success());
    let text = std::fs::read_to_string(&list).unwrap();
    let row = text
        .lines()
        .find(|l| l.contains("\"name\":\"array_reserve\""))
        .unwrap_or_else(|| panic!("{text}"));

    assert!(
        row.contains("\"passed\":[\"array\",\"desired_items\"]"),
        "{row}"
    );
}
