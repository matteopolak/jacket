//! Ours: a build with `-cache` after an edit gives the functions, the output and the diagnostics
//! a build without a cache gives, whatever kind of declaration was edited, and what it kept
//! before the edit does not show in it. The data of the two is not compared: a build that took
//! an answer from the cache does not make the constants that computing it made. With
//! `-module_units` nothing of that reaches the code generator, and the whole executables are
//! compared.
use std::path::{Path, PathBuf};

/// A variable every C library of the OS exports: Windows's has no `environ` to link.
#[cfg(not(windows))]
macro_rules! data_symbol {
    () => {
        "environ"
    };
}

#[cfg(windows)]
macro_rules! data_symbol {
    () => {
        "__security_cookie"
    };
}

/// The library module the edits change. It is cached with the rest of the library.
const MODULE: &str = concat!(
    r#"#import "Basic";
libc :: #library,system "libc";

LIMIT :: 10;
TABLE :: #run make_table();
Name :: "first";

using Color :: enum u8 {
    RED :: 1;
    GREEN;
    BLUE :: GREEN + 5;
}

Point :: struct {
    x: s32;
    y: s32 = 7;
}

environ_a: **u8 #elsewhere libc ""#,
    data_symbol!(),
    r#"";

make_table :: () -> [4] s64 {
    t: [4] s64;
    for *t { it.* = it_index * 3; }
    return t;
}

plain :: (a: s64) -> s64 {
    return a + 1;
}

small :: inline (a: s64) -> s64 {
    return a * 2;
}

twice :: (code: Code) #expand {
    #insert code;
    #insert code;
}

pick :: (a: s64) -> string { return "s64"; }

generic :: (a: $T) -> T {
    return a + 1;
}
"#
);

/// The program: it reads each thing [`MODULE`] declares, and `extra` is there to be reached or not.
const PROGRAM: &str = r#"#import "Basic";
#import "Edited";

main :: () {
    p: Point;
    n := 0;
    twice(#code { n += 1; });
    print("% % %\n", LIMIT, TABLE, Name);
    print("% % % %\n", RED, GREEN, BLUE, cast(int) BLUE);
    print("% % %\n", p, size_of(Point), environ_a != null);
    print("% % % % %\n", plain(3), small(4), n, pick(cast(u8) 3), generic(5));
}
"#;

type Edit = (&'static str, &'static str, &'static str, &'static str);

/// Each edit: what it is, the text it replaces in the module, and what the program then prints
/// that it did not before (or the error it gives).
const EDITS: &[Edit] = &[
    (
        "a body",
        "return a + 1;\n}\n\nsmall",
        "return a + 100;\n}\n\nsmall",
        "103 8 2",
    ),
    (
        "a longer body",
        "return a + 1;\n}\n\nsmall",
        "b := a;\n    return b + 200;\n}\n\nsmall",
        "203 8 2",
    ),
    (
        "a signature",
        "plain :: (a: s64) -> s64 {",
        "plain :: (a: s64, b := 40) -> s64 { a += b;",
        "44 8 2",
    ),
    (
        "a constant",
        "LIMIT :: 10;",
        "LIMIT :: 11;",
        "11 [0, 3, 6, 9]",
    ),
    ("a string", "\"first\"", "\"other\"", "] other"),
    (
        "a struct's layout",
        "    x: s32;\n",
        "    w: s64;\n    x: s32;\n",
        "{0, 0, 7} 16",
    ),
    (
        "a member's default",
        "y: s32 = 7;",
        "y: s32 = 8;",
        "{0, 8} 8",
    ),
    ("an inline body", "return a * 2;", "return a * 3;", "4 12 2"),
    (
        "a macro's body",
        "    #insert code;\n    #insert code;\n",
        "    #insert code;\n    #insert code;\n    #insert code;\n",
        "4 8 3",
    ),
    (
        "what a `#run` calls",
        "it_index * 3",
        "it_index * 5",
        "[0, 5, 10, 15]",
    ),
    (
        "a new overload",
        "pick :: (a: s64)",
        "pick :: (a: u8) -> string { return \"u8\"; }\npick :: (a: s64)",
        "4 8 2 u8 6",
    ),
    (
        "a polymorphic body",
        "-> T {\n    return a + 1;",
        "-> T {\n    return a + 30;",
        "s64 35",
    ),
    (
        "a member's value",
        "RED :: 1;",
        "RED :: 3;",
        "RED GREEN BLUE 9",
    ),
    (
        "a member's name",
        "    GREEN;\n    BLUE :: GREEN + 5;",
        "    GREY;\n    BLUE :: GREY + 5;",
        "error",
    ),
    (
        "a new member",
        "    GREEN;\n",
        "    TEAL;\n    GREEN;\n",
        "RED GREEN BLUE 8",
    ),
    (
        "a member moved to a constant",
        "    GREEN;\n    BLUE :: GREEN + 5;\n}",
        "    BLUE :: 9;\n}\nGREEN :: \"no member\";",
        "RED no member BLUE 9",
    ),
    (
        "`using` taken off the enum",
        "using Color ::",
        "Color ::",
        "error",
    ),
    (
        "a foreign symbol",
        concat!("libc \"", data_symbol!(), "\""),
        "libc \"no_such_symbol_here\"",
        "error",
    ),
    (
        "a foreign variable's type",
        "environ_a: **u8",
        "environ_a: Point",
        "error",
    ),
    (
        "a foreign variable's library",
        concat!("#elsewhere libc \"", data_symbol!(), "\""),
        concat!("#elsewhere missing \"", data_symbol!(), "\""),
        "error",
    ),
    ("a deleted declaration", "LIMIT :: 10;\n", "", "error"),
];

struct Built {
    /// The executable's functions in the order they are placed, when there is one that lists
    /// them ([`lists_functions`]).
    functions: Vec<String>,
    /// The executable, for a build whose bytes do not depend on what was cached.
    bytes: Vec<u8>,
    /// What the compiler wrote, and what the program printed.
    text: String,
}

/// Whether an executable built with `flags` lists its functions. A Windows one holds no symbol
/// table: they are listed in its PDB, which a build without debug information does not write.
fn lists_functions(flags: &[&str]) -> bool {
    !(cfg!(windows) && flags.contains(&"-no_debug_info"))
}

fn build(dir: &Path, library: &Path, cache: Option<&Path>, flags: &[&str]) -> Built {
    // One path for every build: the executable may hold it.
    let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));

    std::fs::remove_file(&exe).ok();
    // Windows's linker counts up a number in the executable for every write of an old PDB.
    std::fs::remove_file(exe.with_extension("pdb")).ok();
    let mut command = test_support::jaic!();

    command
        .env("JAIC_STDLIB", library)
        .args(["-quiet", "-exe"])
        .arg(&exe)
        .args(flags)
        .arg(dir.join("program.jai"))
        .current_dir(dir);

    if let Some(cache) = cache {
        command.arg("-cache").arg(cache);
    }

    let output = command.output().unwrap();
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();

    if !output.status.success() {
        return Built {
            functions: Vec::new(),
            bytes: Vec::new(),
            text: format!("error\n{text}"),
        };
    }

    let ran = std::process::Command::new(&exe).output().unwrap();

    text += &String::from_utf8_lossy(&ran.stdout);
    Built {
        functions: if lists_functions(flags) {
            test_support::toolchain::function_symbols(&exe)
        } else {
            Vec::new()
        },
        bytes: if flags.contains(&"-module_units") && flags.iter().any(|f| f.starts_with("-O")) {
            std::fs::read(&exe).unwrap()
        } else {
            Vec::new()
        },
        text,
    }
}

/// A library that holds what `PROGRAM` reads of the standard library, and the module `Edited`.
pub(crate) fn library(dir: &Path) -> PathBuf {
    let real = std::fs::canonicalize(test_support::repo::root().join("stdlib")).unwrap();
    let library = dir.join("stdlib");
    let probe = dir.join("probe.jai");

    // The files of a program that a build program makes are listed as well.
    std::fs::write(&probe, WORKSPACE).unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n#import \"File\";\nmain :: () { print(\"%\", 1); }\n",
    )
    .unwrap();
    let out = test_support::jaic!()
        .env("JAIC_STDLIB", &real)
        .args(["-deps", "-exe", "unused"])
        .arg(&probe)
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&out.stdout);
    let mut files: Vec<PathBuf> = listed.lines().map(PathBuf::from).collect();
    let mut copied = 0;

    // An optimized build's settings are read by the metaprogram the compiler adds itself, and a
    // Windows program links the crash provider built into the library: `-deps` lists neither.
    for dir in ["internal/build-settings", "internal/runtime/crash-native"] {
        for file in std::fs::read_dir(real.join(dir)).unwrap() {
            files.push(file.unwrap().path());
        }
    }

    for file in files {
        let Ok(path) = std::fs::canonicalize(file) else {
            continue;
        };
        let Ok(below) = path.strip_prefix(&real) else {
            continue;
        };
        let to = library.join(below);

        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(&path, to).unwrap();
        copied += 1;
    }

    assert!(copied > 20, "{copied} files copied: {out:?}");
    std::fs::create_dir_all(library.join("Edited")).unwrap();
    library
}

/// Builds each edit over a cache that was filled before it, and again without a cache.
fn edits_agree(edits: &[Edit], flags: &[&str]) {
    let dir = test_support::TempDir::new("cache-edits");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let module = library.join("Edited/module.jai");
    let cache = dir.join("cache");
    let write = |text: &str| std::fs::write(&module, text).unwrap();

    std::fs::write(dir.join("program.jai"), PROGRAM).unwrap();
    write(MODULE);

    let clean = build(&dir, &library, None, flags);

    // A build keeps a share of what it read: the cache is full after a few.
    for _ in 0..4 {
        let kept = build(&dir, &library, Some(&cache), flags);

        assert_eq!(kept.text, clean.text);
        assert!(
            kept.functions == clean.functions && kept.bytes == clean.bytes,
            "{flags:?}: a cached build differs"
        );
    }

    assert!(clean.functions.len() > 10, "{}", clean.text);

    for (what, from, to, shows) in edits {
        assert_eq!(MODULE.matches(from).count(), 1, "{what}");
        assert!(
            !clean.text.contains(shows),
            "{what}: `{shows}` always shows"
        );
        write(&MODULE.replace(from, to));

        let cached = build(&dir, &library, Some(&cache), flags);
        let alone = build(&dir, &library, None, flags);

        assert!(
            alone.text.contains(shows),
            "{what}: no `{shows}` in {}",
            alone.text
        );
        assert_eq!(cached.text, alone.text, "{flags:?}: {what}");
        assert!(
            cached.functions == alone.functions && cached.bytes == alone.bytes,
            "{flags:?}: {what}: the functions differ"
        );

        write(MODULE);
        let back = build(&dir, &library, Some(&cache), flags);

        assert_eq!(back.text, clean.text, "{flags:?}: {what} taken back");
        assert!(
            back.functions == clean.functions && back.bytes == clean.bytes,
            "{flags:?}: {what} taken back differs"
        );
    }
}

/// A module that reads another's `using` enum and foreign variable, cached beside it: an edit of
/// either reaches the module and the program that only imports it.
#[test]
fn an_edit_reaches_a_cached_module_that_uses_the_edited_one() {
    const RELAY: &str = "#import \"Basic\";\n#import \"Edited\";\n\
        relayed :: () { print(\"% % %\\n\", RED, cast(int) BLUE, size_of(type_of(environ_a))); }\n";

    let dir = test_support::TempDir::new("cache-relay");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let module = library.join("Edited/module.jai");
    let cache = dir.join("cache");

    std::fs::create_dir_all(library.join("Relay")).unwrap();
    std::fs::write(library.join("Relay/module.jai"), RELAY).unwrap();
    std::fs::write(
        dir.join("program.jai"),
        "#import \"Relay\";\nmain :: () { relayed(); }\n",
    )
    .unwrap();
    std::fs::write(&module, MODULE).unwrap();

    let clean = build(&dir, &library, None, &[]);

    assert!(clean.text.contains("RED 7 8"), "{}", clean.text);

    for _ in 0..6 {
        assert_eq!(build(&dir, &library, Some(&cache), &[]).text, clean.text);
    }

    for (from, to, shows) in [
        ("BLUE :: GREEN + 5;", "BLUE :: GREEN + 7;", "RED 9 8"),
        ("    RED :: 1;", "    PINK :: 1;", "error"),
        ("environ_a: **u8", "environ_a: [3] s32", "RED 7 12"),
        (
            concat!("libc \"", data_symbol!(), "\""),
            concat!("missing \"", data_symbol!(), "\""),
            "error",
        ),
    ] {
        std::fs::write(&module, MODULE.replace(from, to)).unwrap();

        let cached = build(&dir, &library, Some(&cache), &[]);
        let alone = build(&dir, &library, None, &[]);

        assert!(alone.text.contains(shows), "{to}: {}", alone.text);
        assert_eq!(cached.text, alone.text, "{to}");
        std::fs::write(&module, MODULE).unwrap();
        assert_eq!(build(&dir, &library, Some(&cache), &[]).text, clean.text);
    }
}

/// The program a build program makes, in a workspace of its own.
const WORKSPACE: &str = r#"#import "Compiler";
#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "program";
    set_build_options(options, w);
    add_build_file("main.jai", w);
}
"#;

/// Builds a program that prints what `zed` of the module `Zed` prints, over a cache that was
/// filled before `edit` and again without one, both from its own file and through a build
/// program, and expects "old" before the edit and "new" after it. A path of `files` and `edit`
/// starts with `library/` or `project/`.
fn an_edit_shows_through_a_cache(files: &[(&str, &str)], edit: &[(&str, &str)]) {
    for (how, entry) in [("alone", "main.jai"), ("a workspace", "build.jai")] {
        let dir = test_support::TempDir::new("cache-workspace");
        let dir = std::fs::canonicalize(dir.path()).unwrap();
        let library = library(&dir);
        let project = dir.join("project");
        let cache = dir.join("cache");
        let write = |files: &[(&str, &str)]| {
            for (path, text) in files {
                let to = match path.strip_prefix("library/") {
                    Some(below) => library.join(below),
                    None => dir.join(path),
                };

                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, text).unwrap();
            }
        };
        let print = |cache: Option<&Path>| {
            let exe = project.join(format!("program{}", std::env::consts::EXE_SUFFIX));

            std::fs::remove_file(&exe).ok();
            let mut command = test_support::jaic!();

            command
                .env("JAIC_STDLIB", &library)
                .args(["-quiet", entry, "-exe", "program"])
                .current_dir(&project);

            if let Some(cache) = cache {
                command.arg("-cache").arg(cache);
            }

            let output = command.output().unwrap();

            assert!(output.status.success(), "{how}: {output:?}");
            let ran = std::process::Command::new(&exe).output().unwrap();

            String::from_utf8_lossy(&ran.stdout).trim().to_owned()
        };

        write(files);
        write(&[
            ("project/build.jai", WORKSPACE),
            (
                "project/main.jai",
                "#import \"Zed\";\nmain :: () { zed(); }\n",
            ),
        ]);

        for _ in 0..3 {
            assert_eq!(print(Some(&cache)), "old", "{how}");
        }

        write(edit);
        assert_eq!(print(None), "new", "{how}: without a cache");
        assert_eq!(print(Some(&cache)), "new", "{how}: over the cache");
        assert_eq!(print(Some(&cache)), "new", "{how}: once more");
    }
}

const OLD: &str = "#import \"Basic\";\nzed :: () { print(\"old\\n\"); }\n";
const NEW: &str = "#import \"Basic\";\nzed :: () { print(\"new\\n\"); }\n";

#[test]
fn an_edit_of_a_loaded_library_file_shows() {
    an_edit_shows_through_a_cache(
        &[
            ("library/Zed/module.jai", "#load \"part.jai\";\n"),
            ("library/Zed/part.jai", OLD),
        ],
        &[("library/Zed/part.jai", NEW)],
    );
}

#[test]
fn an_edit_of_a_library_file_a_loaded_file_loads_shows() {
    an_edit_shows_through_a_cache(
        &[
            ("library/Zed/module.jai", "#load \"a.jai\";\n"),
            ("library/Zed/a.jai", "#load \"b.jai\";\n"),
            ("library/Zed/b.jai", OLD),
        ],
        &[("library/Zed/b.jai", NEW)],
    );
}

#[test]
fn an_edit_of_a_loaded_file_of_the_projects_own_module_shows() {
    an_edit_shows_through_a_cache(
        &[
            ("project/modules/Zed/module.jai", "#load \"a.jai\";\n"),
            ("project/modules/Zed/a.jai", "#load \"b.jai\";\n"),
            ("project/modules/Zed/b.jai", OLD),
        ],
        &[("project/modules/Zed/b.jai", NEW)],
    );
}

const READS: &str = "#import \"Basic\";\n#import \"File\";\nTEXT :: #run read_entire_file(\"data.txt\");\n\
    zed :: () { print(\"%\\n\", TEXT); }\n";

#[test]
fn an_edit_of_a_file_a_run_of_the_library_reads_shows() {
    an_edit_shows_through_a_cache(
        &[
            ("library/Zed/module.jai", READS),
            ("project/data.txt", "old"),
        ],
        &[("project/data.txt", "new")],
    );
}

#[test]
fn an_edit_of_a_file_a_run_of_the_projects_own_module_reads_shows() {
    an_edit_shows_through_a_cache(
        &[
            ("project/modules/Zed/module.jai", READS),
            ("project/data.txt", "old"),
        ],
        &[("project/data.txt", "new")],
    );
}

const ASKS: &str = "#import \"Basic\";\n#load \"names.jai\";\n#if #exists(EXTRA) { WORD :: \"new\"; } \
    else { WORD :: \"old\"; }\nzed :: () { print(\"%\\n\", WORD); }\n";

#[test]
fn a_name_added_to_a_loaded_library_file_is_seen_by_what_asks_for_it() {
    an_edit_shows_through_a_cache(
        &[
            ("library/Zed/module.jai", ASKS),
            ("library/Zed/names.jai", "OTHER :: 1;\n"),
        ],
        &[("library/Zed/names.jai", "EXTRA :: 1;\n")],
    );
}

/// What `Yan` says shows in no name `zed` refers to.
const FOLDS: &str = "#import \"Yan\";\n#import \"Basic\";\n\
    #if WORD == \"old\" { zed :: () { print(\"old\\n\"); } } else { zed :: () { print(\"new\\n\"); } }\n";

/// `zed` of the library's `Zed` prints what `yan` of whichever `Yan` it finds gives.
const RELAYS: &str =
    "#import \"Yan\";\n#import \"Basic\";\nzed :: () { print(\"%\\n\", yan()); }\n";

#[test]
fn a_module_added_that_shadows_a_library_module_is_the_one_used() {
    an_edit_shows_through_a_cache(
        &[("library/Zed/module.jai", OLD)],
        &[("project/modules/Zed/module.jai", NEW)],
    );
    an_edit_shows_through_a_cache(
        &[
            ("library/Zed/module.jai", RELAYS),
            (
                "library/Yan/module.jai",
                "yan :: () -> string { return \"old\"; }\n",
            ),
        ],
        &[(
            "library/Zed/modules/Yan/module.jai",
            "yan :: () -> string { return \"new\"; }\n",
        )],
    );

    // The project's own comes before the library's for a module of the library too.
    for zed in [RELAYS, FOLDS] {
        an_edit_shows_through_a_cache(
            &[
                ("library/Zed/module.jai", zed),
                (
                    "library/Yan/module.jai",
                    "yan :: () -> string { return \"old\"; }\nWORD :: \"old\";\n",
                ),
            ],
            &[(
                "project/modules/Yan/module.jai",
                "yan :: () -> string { return \"new\"; }\nWORD :: \"new\";\n",
            )],
        );
    }
}

/// `zed` prints "old" where both of its procedures see the old value, "new" where both see the
/// new one, and "mixed" where one was kept from before the edit. The first of them to need a value
/// that compile-time code makes is never kept, so there are two.
const COMPARES: &str = "#import \"Basic\";\n\
    zed :: () { a := one(); b := two(); print(\"%\\n\", ifx a != b then \"mixed\" else ifx a then \"new\" else \"old\"); }\n";

/// An edit of `edited`, a path below the project's own module `Zed` (whose `module.jai` is
/// [`COMPARES`] and `module`) or below the project, from `old` to `new` shows.
fn both_bodies_see(module: &str, more: &[(&str, &str)], edited: &str, old: &str, new: &str) {
    let module = format!("{COMPARES}{module}");
    let mut files = vec![("project/modules/Zed/module.jai", module.as_str())];

    files.extend(more);
    files.push((edited, old));
    an_edit_shows_through_a_cache(&files, &[(edited, new)]);
}

#[test]
fn a_constant_from_a_file_that_changed_is_new_in_every_body() {
    both_bodies_see(
        "#import \"File\";\n\
         COUNT :: #run read_entire_file(\"data.txt\").count;\n\
         one :: () -> bool { return COUNT > 3; }\n\
         two :: () -> bool { return COUNT > 3; }\n",
        &[],
        "project/data.txt",
        "abc",
        "abcdef",
    );
}

#[test]
fn a_type_a_run_picked_by_a_file_that_changed_is_new_in_every_body() {
    // `two` names nothing a run made: it sees the type through its parameter.
    both_bodies_see(
        "#import \"File\";\n\
         pick :: () -> Type { if read_entire_file(\"data.txt\").count > 3 return u8; return s64; }\n\
         T :: #run pick();\n\
         S :: struct { x: T; }\n\
         size :: (s: *S) -> int { return size_of(type_of(s.x)); }\n\
         one :: () -> bool { return size_of(T) == 1; }\n\
         two :: () -> bool { s: S; return size(*s) == 1; }\n",
        &[],
        "project/data.txt",
        "abc",
        "abcdef",
    );
}

#[test]
fn texts_from_a_file_that_changed_are_new_in_every_body() {
    // An array of strings: only what its pointers lead to changes.
    both_bodies_see(
        "#import \"File\";\n\
         words :: () -> [2] string { return .[\"first\", read_entire_file(\"data.txt\")]; }\n\
         WORDS :: #run words();\n\
         one :: () -> bool { return WORDS[1] == \"new\"; }\n\
         two :: () -> bool { return WORDS[1] == \"new\"; }\n",
        &[],
        "project/data.txt",
        "old",
        "new",
    );
}

const COUNT_OLD: &str = "count :: () -> int { return 4; }\n";
const COUNT_NEW: &str = "count :: () -> int { return 9; }\n";

#[test]
fn a_length_a_procedure_of_another_file_gives_is_new_in_every_body() {
    both_bodies_see(
        "#load \"types.jai\";\n#load \"count.jai\";\n",
        &[(
            "project/modules/Zed/types.jai",
            "Buffer :: struct { bytes: [count()] u8; last: int = count(); }\n\
             global: [count()] u8;\n\
             one :: () -> bool { b: Buffer; assert(b.last == b.bytes.count); return b.last == 9; }\n\
             two :: () -> bool { b: Buffer; assert(b.last == b.bytes.count); return global.count == 9; }\n",
        )],
        "project/modules/Zed/count.jai",
        COUNT_OLD,
        COUNT_NEW,
    );
}

#[test]
fn a_run_of_a_procedure_given_to_the_library_is_new_in_every_body() {
    both_bodies_see(
        "#import \"Apply\";\n#load \"uses.jai\";\n#load \"count.jai\";\n",
        &[
            (
                "library/Apply/module.jai",
                "apply :: (f: () -> int) -> int { return f(); }\n",
            ),
            (
                "project/modules/Zed/uses.jai",
                "K :: #run apply(count);\n\
                 one :: () -> bool { return K == 9; }\n\
                 two :: () -> bool { return K == 9; }\n",
            ),
        ],
        "project/modules/Zed/count.jai",
        COUNT_OLD,
        COUNT_NEW,
    );
}

#[test]
fn a_place_in_another_file_that_moved_is_new_in_every_body() {
    both_bodies_see(
        "#load \"place.jai\";\n\
         one :: () -> bool { return PLACE.line_number == 4; }\n\
         two :: () -> bool { return PLACE.line_number == 4; }\n",
        &[],
        "project/modules/Zed/place.jai",
        "PLACE :: #location();\n",
        "// Moved.\n\n\nPLACE :: #location();\n",
    );
}

/// A module of the library whose compile-time code reaches a module of the project: nothing the
/// library is known by says what that module holds.
#[test]
fn an_edit_of_a_project_module_the_librarys_compile_time_code_calls_shows() {
    let yan = |ty: &str, text: &str| {
        format!(
            "pick :: () -> Type {{ return {ty}; }}\nyan :: () -> string {{ return \"{text}\"; }}\nWORD :: \"{text}\";\n"
        )
    };

    for zed in [
        "#import \"Yan\";\n#import \"Basic\";\n\
         as_picked :: (x: $T) -> int #modify { T = pick(); return true; } { return size_of(T); }\n\
         zed :: () { x: u8 = 1; print(\"%\\n\", ifx as_picked(x) == 8 then \"old\" else \"new\"); }\n",
        "#import \"Yan\";\n#import \"Basic\";\nK :: #run yan();\n\
         zed :: () { print(\"%\\n\", K); }\n",
        FOLDS,
        "#import \"Basic\";\nzed :: () { Y :: #import \"Yan\"; print(\"%\\n\", Y.WORD); }\n",
    ] {
        an_edit_shows_through_a_cache(
            &[
                ("library/Zed/module.jai", zed),
                ("project/modules/Yan/module.jai", &yan("s64", "old")),
            ],
            &[("project/modules/Yan/module.jai", &yan("s16", "new"))],
        );
    }
}

/// The bodies of the program's own files are lowered under the options of their workspace.
#[test]
fn a_changed_build_option_shows_in_the_programs_bodies() {
    let dir = test_support::TempDir::new("cache-options");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));
    let succeeds = |check: &str, cache: Option<&str>| {
        let checked = WORKSPACE.replace(
            "    set_build_options(options, w);",
            &format!(
                "    options.arithmetic_overflow_check = {check};\n    set_build_options(options, w);"
            ),
        );

        std::fs::write(dir.join("build.jai"), checked).unwrap();
        std::fs::remove_file(&exe).ok();

        let mut command = test_support::jaic!();

        command
            .env("JAIC_STDLIB", &library)
            .args(["-quiet", "build.jai"])
            .current_dir(&dir);

        if let Some(cache) = cache {
            command.args(["-cache", cache]);
        }

        let output = command.output().unwrap();

        assert!(output.status.success(), "{output:?}");
        std::process::Command::new(&exe)
            .output()
            .unwrap()
            .status
            .success()
    };

    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n\
         add :: (a: s32, b: s32) -> s32 { return a + b; }\n\
         main :: () { x: s32 = 0x7fff_ffff; print(\"%\\n\", add(x, 1)); }\n",
    )
    .unwrap();

    for cache in [None, Some("cache"), Some("cache")] {
        assert!(succeeds(".OFF", cache), "{cache:?}");
        assert!(!succeeds(".FATAL", cache), "{cache:?}");
    }
}

/// The tests and examples of a module lie in the library's folder, and are programs all the same.
#[test]
fn two_programs_in_the_librarys_folder_do_not_take_each_others_bodies() {
    let dir = test_support::TempDir::new("cache-library-programs");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let tests = library.join("Zed/tests");
    let cache = dir.join("cache");

    std::fs::create_dir_all(&tests).unwrap();

    for name in ["first", "second"] {
        std::fs::write(
            tests.join(format!("{name}.jai")),
            format!("#import \"Basic\";\nmain :: () {{ print(\"{name}\\n\"); }}\n"),
        )
        .unwrap();
    }

    for name in ["first", "second", "first"] {
        let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));

        std::fs::remove_file(&exe).ok();

        let output = test_support::jaic!()
            .env("JAIC_STDLIB", &library)
            .arg(tests.join(format!("{name}.jai")))
            .args(["-quiet", "-exe"])
            .arg(&exe)
            .arg("-cache")
            .arg(&cache)
            .output()
            .unwrap();

        assert!(output.status.success(), "{output:?}");
        let ran = std::process::Command::new(&exe).output().unwrap();

        assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), name);
    }
}

/// What a build keeps is tied to what it read, not to what the file is when the build ends.
#[test]
fn a_library_file_that_changes_during_a_build_shows_in_the_next() {
    let dir = test_support::TempDir::new("cache-during");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let cache = dir.join("cache");

    std::fs::create_dir_all(library.join("Zed")).unwrap();
    std::fs::write(library.join("Zed/module.jai"), "#load \"part.jai\";\n").unwrap();
    std::fs::write(library.join("Zed/part.jai"), OLD).unwrap();
    std::fs::write(dir.join("new.txt"), NEW).unwrap();
    std::fs::write(
        dir.join("program.jai"),
        "#import \"File\";\n#import \"Zed\";\n#run {\n    text := read_entire_file(\"new.txt\");\n    \
            write_entire_file(\"stdlib/Zed/part.jai\", text);\n}\nmain :: () { zed(); }\n",
    )
    .unwrap();

    assert_eq!(build(&dir, &library, Some(&cache), &[]).text, "old\n");
    assert_eq!(build(&dir, &library, Some(&cache), &[]).text, "new\n");
}

#[test]
fn a_cached_debug_build_after_each_edit_is_the_clean_build() {
    edits_agree(EDITS, &[]);
}

// An optimized build takes several times longer: two tests, which run beside each other.
#[test]
fn a_cached_optimized_build_after_an_early_edit_is_the_clean_build() {
    edits_agree(&EDITS[..EDITS.len() / 2], &["-O2"]);
}

#[test]
fn a_cached_optimized_build_after_a_late_edit_is_the_clean_build() {
    edits_agree(&EDITS[EDITS.len() / 2..], &["-O2"]);
}

#[test]
fn module_units_after_an_early_edit_are_the_clean_build() {
    edits_agree(&EDITS[..EDITS.len() / 2], &["-O2", "-module_units"]);
}

#[test]
fn module_units_after_a_late_edit_are_the_clean_build() {
    edits_agree(&EDITS[EDITS.len() / 2..], &["-O2", "-module_units"]);
}

/// A library procedure made for a type of the program goes by a number that says where the type
/// is written: a cached build after an edit above the type names it as a clean build does.
#[test]
fn a_library_procedure_for_a_type_that_moved_has_the_name_of_the_clean_build() {
    let dir = test_support::TempDir::new("cache-moved-type");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let cache = dir.join("cache");
    let write = |above: &str| {
        let program = format!(
            "#import \"Basic\";\n\
             above :: () {{ print(\"{above}\\n\"); }}\n\
             Moved :: struct {{ x: float64; y: u32; }}\n\
             main :: () {{ all: [..] Moved; array_add(*all, .{{}}); \
             array_ordered_remove_by_index(*all, 0); print(\"%\\n\", all.count); }}\n"
        );

        std::fs::write(dir.join("program.jai"), program).unwrap();
    };
    let instances = |built: &Built| -> Vec<String> {
        built
            .functions
            .iter()
            .filter(|name| name.contains("array_ordered_remove"))
            .cloned()
            .collect()
    };

    write("short");
    let before = build(&dir, &library, Some(&cache), &[]);

    write("a longer text");
    let cached = build(&dir, &library, Some(&cache), &[]);
    let alone = build(&dir, &library, None, &[]);

    assert_eq!(alone.text, "0\n");
    assert!(!instances(&alone).is_empty(), "{:?}", alone.functions);
    assert_ne!(instances(&alone), instances(&before));
    assert_eq!(cached.functions, alone.functions);
}

/// How many objects a `-module_units` build took from the cache and how many it made.
fn objects(dir: &Path, library: &Path, cache: &Path, scramble: Option<&str>) -> (u64, u64) {
    let mut command = test_support::jaic!();

    command
        .env("JAIC_STDLIB", library)
        .args(["-O2", "-module_units", "-verbose", "-exe"])
        .arg(dir.join("program"))
        .arg("-cache")
        .arg(cache)
        .arg(dir.join("program.jai"))
        .current_dir(dir);

    if let Some(seed) = scramble {
        command.env("JAIC_PROC_SCRAMBLE", seed);
    }

    let output = command.output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .find(|line| line.contains(" kept, "))
        .unwrap_or_else(|| panic!("no count of objects in {text}"));
    let numbers: Vec<u64> = line
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();

    assert_eq!(numbers.len(), 2, "{line}");
    (numbers[0], numbers[1])
}

/// An object is made again only when its own module changed: not for an edit elsewhere, for the
/// numbers the compiler gave the procedures, or for a line that moved.
#[test]
fn an_edit_makes_the_objects_it_changes() {
    let dir = test_support::TempDir::new("cache-objects");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let cache = dir.join("cache");
    let write = |text: &str| std::fs::write(library.join("Edited/module.jai"), text).unwrap();
    let count = |scramble| objects(&dir, &library, &cache, scramble);

    std::fs::write(dir.join("program.jai"), PROGRAM).unwrap();
    write(MODULE);

    let (kept, all) = count(None);

    assert_eq!(kept, 0);
    assert!(all >= 5, "{all} modules");
    assert_eq!(count(None), (all, 0), "nothing changed");
    assert_eq!(count(Some("7")), (all, 0), "other procedure numbers");

    // The edited body is small: it is in its caller's module, and in no other.
    write(&MODULE.replace("return a + 1;\n}\n\nsmall", "return a + 9;\n}\n\nsmall"));
    let (_, made) = count(None);

    assert!((1..=2).contains(&made), "a body: {made} of {all} made");

    // Lines the program does not name in its messages.
    write(&format!("// A line.\n// Another.\n{MODULE}"));
    let (_, made) = count(None);

    assert!(made <= 2, "moved lines: {made} of {all} made");

    write(MODULE);
    assert_eq!(count(None), (all, 0), "the edits taken back");
}

/// A body that is copied into other modules is part of each: all of them are made again when it
/// changes. So is a module whose function stops being called from outside it.
#[test]
fn a_changed_import_or_export_makes_every_module_it_reaches() {
    const FLAGS: &[&str] = &["-O2", "-module_units"];

    let dir = test_support::TempDir::new("cache-imports");
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    let library = library(&dir);
    let cache = dir.join("cache");
    let module = library.join("Edited/module.jai");
    let more = dir.join("more/more.jai");
    let shared = "shared :: (a: s64) -> s64 { return a * 7 + 1; }\n";
    // Data points at `more`, so it stays in its own module and does not move to its caller's.
    let calls = "#scope_export\ntable := more;\n\
                 more :: (a: s64) -> s64 { return shared(a) ^ 5; }\n";
    let same = |what: &str| {
        let cached = build(&dir, &library, Some(&cache), FLAGS);
        let alone = build(&dir, &library, None, FLAGS);

        assert_eq!(cached.text, alone.text, "{what}");
        assert!(
            cached.bytes == alone.bytes,
            "{what}: a cached build differs"
        );
        cached.text
    };

    std::fs::create_dir_all(dir.join("more")).unwrap();
    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\n#import \"Edited\";\n#load \"more/more.jai\";\n\
         main :: () { n := get_command_line_arguments().count; print(\"% %\\n\", shared(n), table(n)); }\n",
    )
    .unwrap();
    std::fs::write(&module, shared).unwrap();
    std::fs::write(&more, calls).unwrap();

    let (_, all) = objects(&dir, &library, &cache, None);

    assert!(same("nothing changed").contains("8 13"));

    // The function's own module, the program's and `more`'s.
    std::fs::write(&module, shared.replace("+ 1", "+ 2")).unwrap();
    assert_eq!(objects(&dir, &library, &cache, None), (all - 3, 3));
    assert!(same("a copied body").contains("9 12"));

    // Only the program calls it now, so it is the program's own and its module has nothing.
    std::fs::write(&module, shared).unwrap();
    std::fs::write(&more, calls.replace("shared(a)", "(a + 1)")).unwrap();

    let (_, made) = objects(&dir, &library, &cache, None);

    assert_eq!(made, 2, "the program and `more`");
    assert!(same("a function no longer exported").contains("8 7"));
}

/// One cache serves builds with different flags, and none takes what another's flags made.
#[test]
fn builds_with_other_flags_over_one_cache_are_the_clean_builds() {
    let dir = test_support::TempDir::new("cache-flags");
    let library = library(dir.path());
    let cache = dir.path().join("cache");

    std::fs::write(dir.path().join("program.jai"), PROGRAM).unwrap();
    std::fs::write(library.join("Edited/module.jai"), MODULE).unwrap();

    let flags: [&[&str]; 10] = [
        &[],
        &["-no_debug_info"],
        &["-O1"],
        &["-O2"],
        &["-O2", "-no_debug_info"],
        &["-O2", "-codegen_units", "3"],
        &["-module_units"],
        &["-O1", "-module_units"],
        &["-O2", "-module_units"],
        &["-O2", "-module_units", "-no_debug_info"],
    ];
    let clean: Vec<Built> = flags
        .iter()
        .map(|flags| build(dir.path(), &library, None, flags))
        .collect();

    for _ in 0..2 {
        for (flags, clean) in flags.iter().zip(&clean) {
            let cached = build(dir.path(), &library, Some(&cache), flags);

            assert!(
                clean.functions.len() > 10 || !lists_functions(flags),
                "{flags:?}: {}",
                clean.text
            );
            assert_eq!(cached.text, clean.text, "{flags:?}");
            assert!(
                cached.functions == clean.functions && cached.bytes == clean.bytes,
                "{flags:?}: the functions differ"
            );
        }
    }
}

/// A named complement is a pattern until something types it, so the record of the constant in a
/// cached library module has to say that it is one.
#[test]
fn a_cached_complement_takes_the_type_it_meets() {
    let dir = test_support::TempDir::new("cache-complement");
    let library = library(dir.path());
    let cache = dir.path().join("cache");

    std::fs::create_dir(library.join("Masks")).unwrap();
    std::fs::write(
        library.join("Masks/module.jai"),
        "ALL :: ~0;\nNOT_THREE :: ~3;\n",
    )
    .unwrap();

    // A new `main` every time: one taken from the cache would read neither constant, and only a
    // constant that was read has an answer in the module's record.
    for round in 0..8 {
        let program = format!(
            r#"#import "Basic";
#import "Masks";

main :: () {{
    wide: s64 = ALL;
    narrow: u8 = ALL;
    mask: u16 = NOT_THREE;
    print("% % % % %\n", wide, narrow, mask, ALL, {round});
}}
"#
        );

        std::fs::write(dir.path().join("program.jai"), program).unwrap();

        let built = build(dir.path(), &library, Some(&cache), &[]);

        assert_eq!(built.text, format!("-1 255 65532 -1 {round}\n"));
    }
}
