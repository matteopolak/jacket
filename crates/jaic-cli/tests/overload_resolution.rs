//! A call among many procedures of one name is matched against the few that can take its
//! arguments, not against every one.
use std::{fs, process::Command};

/// Overload candidates matched while checking a program of `n` procedures named `area`, each
/// taking its own struct, and one call to each. `extra` adds procedures of the same name that
/// take other kinds of parameter, which a call cannot rule out by its argument's type.
fn candidates(n: usize, extra: &str) -> u64 {
    let dir = std::env::temp_dir().join(format!("overload-resolution-{}-{n}", std::process::id()));

    fs::create_dir_all(&dir).unwrap();
    let mut text = String::new();

    for i in 0..n {
        text += &format!("Kind_{i} :: struct {{ v: s64; }}\n");
        text += &format!("area :: (x: Kind_{i}) -> s64 {{ return x.v + {i}; }}\n");
    }

    text += extra;
    text += "main :: () {\n    total: s64;\n";

    for i in 0..n {
        text += &format!("    total += area(Kind_{i}.{{ v = {i} }});\n");
    }

    text += "}\n";
    fs::write(dir.join("main.jai"), text).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(dir.join("main.jai"))
        .args(["-check", "-timings_raw", "-no_color"])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    fs::remove_dir_all(&dir).ok();
    assert!(output.status.success(), "{stderr}");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("jaic-stat: overload-candidates "))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `jaic-stat: overload-candidates` line in {stderr}"))
}

#[test]
fn a_call_is_not_matched_against_every_overload_of_its_name() {
    // Matching each call against each procedure would add 120 * 120 - 60 * 60 = 10,800 matches.
    let more = candidates(120, "") - candidates(60, "");

    assert!(more < 8 * 60, "{more} more candidates for 60 more calls");
}

#[test]
fn overloads_that_a_type_cannot_rule_out_are_still_tried() {
    // Two procedures that take other parameter types stay candidates of every call: the growth is
    // two matches per call more than the one that fits, not the whole set.
    let extra =
        "area :: (x: s64) -> s64 { return x; }\narea :: (x: string) -> s64 { return x.count; }\n";
    let more = candidates(120, extra) - candidates(60, extra);

    assert!(more < 8 * 60, "{more} more candidates for 60 more calls");
}

/// `jaic -check` of `main.jai` and `part.jai` (which `main.jai` loads) written beside each other.
fn check_two_files(main: &str, part: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join(format!("overload-two-files-{}", std::process::id()));

    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.jai"), main).unwrap();
    fs::write(dir.join("part.jai"), part).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(dir.join("main.jai"))
        .args(["-check", "-no_color"])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();

    fs::remove_dir_all(&dir).ok();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn polymorphic_overloads_in_two_files_of_a_module_are_ambiguous_like_those_in_one() {
    let poly = "f :: (a: $T) -> int {\n    return 1;\n}\n";
    let main = format!("#import \"Basic\";\n{poly}main :: () {{ f(1); }}\n#load \"part.jai\";\n");
    let (ok, stderr) = check_two_files(&main, poly);

    assert!(!ok, "{stderr}");
    assert!(stderr.contains("is ambiguous"), "{stderr}");
}

#[test]
fn a_constant_inserted_into_the_scope_of_a_code_of_another_file_is_seen_by_the_module() {
    let main = "#import \"Basic\";\n\nuses :: () -> int {\n    g: Generated;\n    g.value = 5;\n    return g.value;\n}\n\nmain :: () {\n    declares();\n    if uses() != 5 exit(1);\n}\n#load \"part.jai\";\n";
    let part = "Top :: #code();\n\ndeclares :: () {\n    #insert,scope(Top) \"Generated :: struct { value: int; }\";\n}\n";
    let (ok, stderr) = check_two_files(main, part);

    assert!(ok, "{stderr}");
}

#[test]
fn a_scope_file_polymorphic_overload_is_nearer_than_one_exported_from_another_file() {
    let main = "#import \"Basic\";\n#scope_file\nf :: (a: $T) -> int {\n    return 1;\n}\n\
                g :: () { f(1); }\n#scope_export\nmain :: () { g(); }\n#load \"part.jai\";\n";
    let part = "f :: (a: $T) -> int {\n    return 2;\n}\nh :: () { f(1); }\n";
    let (ok, stderr) = check_two_files(main, part);

    assert!(ok, "{stderr}");
}

#[test]
fn an_overload_for_a_nearer_as_base_beats_one_for_a_farther_base_across_files() {
    // `Reader` is a `Derived` is a `Base`: the overload written for `Derived` converts the
    // argument one step, the one for `Base` two, so the call is not ambiguous.
    let main = "#import \"Basic\";\n#load \"part.jai\";\n\nBase :: struct ($Flag: bool) {\n    pos: s64;\n}\n\nadvance :: (r: *Base, d: [] u8) {\n    r.pos += d.count;\n}\n\ngo :: (r: *$R) {\n    bytes: [4] u8;\n    advance(r, bytes);\n}\n\nmain :: () {\n    r: Reader;\n    go(*r);\n}\n";
    let part = "Derived :: struct ($Flag: bool) {\n    #as using base: Base(Flag);\n}\n\nReader :: struct {\n    #as using derived: Derived(true);\n}\n\nadvance :: (using r: *Derived, d: [] u8) {\n    pos += 100;\n}\n";
    let (ok, stderr) = check_two_files(main, part);

    assert!(ok, "{stderr}");
}
