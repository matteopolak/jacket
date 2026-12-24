//! Ours: a file that names the type table and is loaded late, after the compile took things from
//! the module cache, finds the types a compile with no cache makes, in the same order; and
//! nothing the compile makes again for that is said twice.
use std::path::{Path, PathBuf};

use super::cache_edits::library;

/// Lists the type table in full.
const LATE: &str = r#"#import "Compiler";
#run {
    for get_type_table() {
        name := "";
        if it.type == .STRUCT name = (cast(*Type_Info_Struct) it).name;
        if it.type == .ENUM name = (cast(*Type_Info_Enum) it).name;
        if it.type == .PROCEDURE name = tprint("%", it.*);
        print("% % %\n", it.type, it.runtime_size, name);
    }
}
"#;

/// A module of the library, which is kept like the rest of it.
const ZED: &str = r"changed: int;
Box :: struct (T: Type) { t: T; }
small :: () -> int { b: Box(u8); return size_of(type_of(b)); }
large :: () -> int { b: Box(u16); return 2 * size_of(type_of(b)); }
pick :: () -> int { if changed == 0 return small(); return large(); }
ANSWER :: #run pick();
change :: () { changed = 1; }
same :: (a: int) -> int { unused := 3; return a; }
";

/// Programs that run something and then load [`LATE`]. What each is about is its name.
const PROGRAMS: &[(&str, &str)] = &[
    (
        "print",
        r##"#import "Basic";
yes :: () -> string { print("first %\n", 1.5); return "#load \"late.jai\";"; }
#insert #run yes();
main :: () { print("% %\n", 1, 2.5); }
"##,
    ),
    (
        "builder",
        r#"#import "Basic";
yes :: () -> bool { b: String_Builder; append(*b, "x"); s: [..] int; array_add(*s, 3); return builder_to_string(*b).count == s.count; }
#if #run yes() { #load "late.jai"; }
main :: () { print("%\n", 2); }
"#,
    ),
    // What the answer rests on has changed by the time the table is read.
    (
        "changed",
        r##"#import "Basic"; #import "Zed";
SMALL :: #run pick();
#if SMALL == 1 { #run change(); }
late :: () -> string { return "#load \"late.jai\";"; }
#insert #run late();
main :: () { print("%\n", SMALL); }
"##,
    ),
    // The late file declares an overload that fits a call checked before it came.
    (
        "overload",
        r#"#import "Basic";
Wrap :: struct (N: int) { d: [N] u8; }
of :: (a: s64) -> Wrap(3) { r: Wrap(3); return r; }
operator + :: (a: Wrap($N), b: Wrap(N)) -> Wrap(5) { r: Wrap(5); return r; }
yes :: () -> bool { x: s32 = 3; y := of(x); z := y + y; return z.d[0] == 0; }
#if #run yes() { #load "late_overload.jai"; }
main :: () { print("x\n"); }
"#,
    ),
    // The late file declares a name that a body found in a module.
    (
        "shadow",
        r#"#import "Basic"; #import "Zed";
yes :: () -> bool { return same(3) == 3; }
#if #run yes() { #load "late_shadow.jai"; }
main :: () { print("x\n"); }
"#,
    ),
    (
        "warnings",
        r#"#import "Basic"; #import "Zed";
yes :: () -> bool { unused := 3; same(3); return true; print("never\n"); }
short :: (x: int) -> int { if x > 0 return 1; }
#if #run yes() { #load "late.jai"; }
main :: () { v := 1; print("x\n"); short(2); }
"#,
    ),
    (
        "modify",
        r#"#import "Basic"; #import "Zed";
only :: (a: $T) -> T #modify { if T == float32 T = float64; return true; } { b: Box(T); b.t = a; return b.t; }
yes :: () -> bool { a: float32 = 1; return only(a) == 1; }
#if #run yes() { #load "late.jai"; }
main :: () { print("x\n"); }
"#,
    ),
    ("workspace", WORKSPACE),
];

/// A build program that takes the messages of a workspace whose program loads the late file.
const WORKSPACE: &str = r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("p");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("print.jai", w);

    while true {
        message := compiler_wait_for_message();
        print("message %\n", message.kind);
        if message.kind == .PHASE print("phase %\n", (cast(*Message_Phase) message).phase);
        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}
"#;

/// A program that names no type table, to fill the cache.
const ORDINARY: &str = r#"#import "Basic"; #import "Zed";
main :: () { print("% % %\n", ANSWER, 1.5, "x"); }
"#;

struct Folder {
    _temp: test_support::TempDir,
    dir: PathBuf,
    library: PathBuf,
}

fn folder(name: &str) -> Folder {
    let temp = test_support::TempDir::new(name);
    let dir = std::fs::canonicalize(temp.path()).unwrap();
    let library = library(&dir);
    let write = |path: &Path, text: &str| std::fs::write(path, text).unwrap();

    std::fs::create_dir_all(library.join("Zed")).unwrap();
    write(&library.join("Zed/module.jai"), ZED);
    write(&dir.join("late.jai"), LATE);
    write(&dir.join("ordinary.jai"), ORDINARY);
    write(
        &dir.join("late_overload.jai"),
        "#load \"late.jai\";\nof :: (a: s32) -> Wrap(4) { r: Wrap(4); return r; }\n\
         operator + :: (a: Wrap(3), b: Wrap(3)) -> Wrap(7) { r: Wrap(7); return r; }\n",
    );
    write(
        &dir.join("late_shadow.jai"),
        "#load \"late.jai\";\nsame :: (a: string, b: string) -> string { return a; }\n",
    );

    for (name, text) in PROGRAMS {
        write(&dir.join(format!("{name}.jai")), text);
    }

    Folder {
        _temp: temp,
        dir,
        library,
    }
}

impl Folder {
    /// Everything a check of `program` writes.
    fn check(&self, program: &str, cache: Option<&str>) -> String {
        let mut command = test_support::jaic!();

        command
            .env("JAIC_STDLIB", &self.library)
            .args(["-check", "-no_color", &format!("{program}.jai")])
            .current_dir(&self.dir);

        if let Some(cache) = cache {
            command.args(["-cache", cache]);
        }

        let output = command.output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{program}: {text}");
        text
    }

    /// Checks `program` over a cache that `warmers` filled, in order, against `clean`.
    fn compare(&self, program: &str, warmers: &[&str], clean: &str) {
        let cache = format!("cache-{program}");

        std::fs::remove_dir_all(self.dir.join(&cache)).ok();

        for warmer in warmers {
            self.check(warmer, Some(&cache));
        }

        let warm = self.check(program, Some(&cache));

        if warm == clean {
            return;
        }

        let missing: Vec<&str> = clean
            .lines()
            .filter(|l| !warm.lines().any(|w| w == *l))
            .collect();
        let extra: Vec<&str> = warm
            .lines()
            .filter(|l| !clean.lines().any(|c| c == *l))
            .collect();

        panic!(
            "{program} after {warmers:?} is not the check without a cache: missing {missing:?}, extra {extra:?}, or in another order"
        );
    }
}

/// The programs `which`, each over a cache of the ordinary program, of itself and of both.
fn programs_agree(name: &str, which: &[(&str, &str)]) {
    let folder = folder(name);

    for (program, _) in which {
        let clean = folder.check(program, None);

        assert!(
            clean.matches("STRUCT").count() > 50,
            "{program} lists nothing: {clean}"
        );

        for warmers in [
            &["ordinary", "ordinary"][..],
            &[program, program],
            &["ordinary", program, "ordinary", program],
        ] {
            folder.compare(program, warmers, &clean);
        }
    }
}

// Three tests, which run beside each other.
#[test]
fn a_late_file_finds_the_types_of_plain_runs() {
    programs_agree("late-plain", &PROGRAMS[..3]);
}

#[test]
fn a_late_file_does_not_change_what_was_checked_before_it() {
    programs_agree("late-names", &PROGRAMS[3..5]);
}

#[test]
fn a_late_file_has_nothing_said_twice() {
    programs_agree("late-said", &PROGRAMS[5..]);
}

/// Every program after every other one, and after mixes of them.
#[test]
#[ignore = "takes minutes: run it after a change to the module cache or the type table"]
fn every_late_file_after_every_program() {
    let folder = folder("late-all");
    let names: Vec<&str> = PROGRAMS
        .iter()
        .map(|(n, _)| *n)
        .chain(["ordinary"])
        .collect();
    let mut seed = 1_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };

    for (program, _) in PROGRAMS {
        let clean = folder.check(program, None);

        for warmer in &names {
            folder.compare(program, &[warmer], &clean);
        }

        for _ in 0..12 {
            let warmers: Vec<&str> = (0..2 + next(4)).map(|_| names[next(names.len())]).collect();

            folder.compare(program, &warmers, &clean);
        }
    }
}
