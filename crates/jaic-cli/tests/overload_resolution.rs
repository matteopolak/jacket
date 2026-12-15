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
