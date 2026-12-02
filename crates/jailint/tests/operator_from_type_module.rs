//! `operator_from_type_module`: operators found only through their operand's type, in programs
//! with a module of types and a module of generic procedures.
use std::process::Command;

use test_support::TempDir;

const SHAPES: &str = "\
Vec2 :: struct {
    x: float32;
    y: float32;
}

operator + :: (a: Vec2, b: Vec2) -> Vec2 {
    return .{a.x + b.x, a.y + b.y};
}

operator - :: (a: Vec2) -> Vec2 {
    return .{-a.x, -a.y};
}

operator += :: (a: *Vec2, b: Vec2) {
    a.x += b.x;
    a.y += b.y;
}

operator [] :: (v: Vec2, i: int) -> float32 {
    return ifx i == 0 then v.x else v.y;
}
";

/// A module that applies operators to its parameters and never imports `shapes`.
const GENERIC: &str = "\
sum_of :: (a: $T, b: $U) -> T {
    return a + b;
}

second :: (v: $T) -> float32 {
    return v[1];
}
";

/// A project with the two modules, and the standard library stubs the compiler needs.
fn project(name: &str, main: &str) -> TempDir {
    let root = TempDir::new(name);

    for dir in [
        "stdlib/prelude",
        "stdlib/Runtime_Support",
        "shapes",
        "generic",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }

    let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();

    write("stdlib/prelude/module.jai", "");
    write(
        "stdlib/Runtime_Support/module.jai",
        "#module_parameters(DEFINE_SYSTEM_ENTRY_POINT:bool, DEFINE_INITIALIZATION:bool, ENABLE_BACKTRACE_ON_CRASH:bool);",
    );
    write("shapes/module.jai", SHAPES);
    write("generic/module.jai", GENERIC);
    write("main.jai", main);
    root
}

/// The findings of the rule over `main.jai` and the generic module (checked as part of the
/// program `main.jai`), with the lines they point at.
fn findings(root: &TempDir) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(root)
        .env("JAIC_STDLIB", root.join("stdlib"))
        .args([
            "--color",
            "never",
            "-A",
            "all",
            "-W",
            "operator_from_type_module",
            "--context",
            "main.jai",
            "main.jai",
            "generic/module.jai",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();

    assert!(output.status.code().is_some_and(|c| c <= 1), "{stderr}");

    let mut found = Vec::new();
    let mut lines = stdout.lines();

    while let Some(line) = lines.next() {
        if line.starts_with("warning[operator_from_type_module]") {
            let at = lines.next().unwrap_or_default().trim().to_string();
            let code = lines
                .find(|l| l.contains(" | ") && !l.trim_start().starts_with('|'))
                .unwrap_or_default();

            found.push(format!(
                "{} {}",
                at.trim_start_matches("--> "),
                code.split(" | ").nth(1).unwrap_or_default().trim()
            ));
        }
    }

    found
}

#[test]
fn namespaced_import_reaches_binary_unary_compound_and_index_operators() {
    let root = project(
        "namespaced",
        "\
S :: #import,dir \"shapes\";

main :: () {
    a := S.Vec2.{1, 2};
    b := S.Vec2.{3, 4};
    c := a + b;
    d := -a;
    a += b;
    e := a[1];
}
",
    );

    assert_eq!(
        findings(&root),
        [
            "main.jai:6:10 c := a + b;",
            "main.jai:7:10 d := -a;",
            "main.jai:8:5 a += b;",
            "main.jai:9:10 e := a[1];",
        ]
    );
}

#[test]
fn generic_body_in_a_module_that_does_not_import_the_types_reports_once() {
    let root = project(
        "generic",
        "\
S :: #import,dir \"shapes\";
#import,dir \"generic\";

main :: () {
    a := S.Vec2.{1, 2};
    b := S.Vec2.{3, 4};
    c := sum_of(a, b);
    d := sum_of(b, a);
    e := second(a);
}
",
    );

    assert_eq!(
        findings(&root),
        [
            "generic/module.jai:2:12 return a + b;",
            "generic/module.jai:6:12 return v[1];",
        ]
    );
}

#[test]
fn visible_overloads_are_not_reported() {
    let root = project(
        "visible",
        "\
#import,dir \"shapes\";

Meters :: struct {
    value: float32;
}

operator + :: (a: Meters, b: Meters) -> Meters {
    return .{a.value + b.value};
}

main :: () {
    a := Vec2.{1, 2};
    b := Vec2.{3, 4};
    c := a + b;
    d := -a;
    a += b;
    e := a[1];
    m := Meters.{1} + Meters.{2};
}
",
    );

    assert_eq!(findings(&root), Vec::<String>::new());
}

#[test]
fn using_a_namespaced_import_and_naming_the_overload_are_not_reported() {
    let root = project(
        "named",
        "\
S :: #import,dir \"shapes\";
using S;

main :: () {
    a := Vec2.{1, 2};
    b := Vec2.{3, 4};
    c := a + b;
    d := S.operator +(a, b);
}
",
    );

    assert_eq!(findings(&root), Vec::<String>::new());
}
