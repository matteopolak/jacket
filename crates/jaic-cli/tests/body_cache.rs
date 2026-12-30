//! `-cache` keeps the bodies of a program between runs, and an edit inside one procedure body
//! checks that body again and no other.
//! Ours: the counts `-verbose` prints for the cache after a run, on a program of three files.
use std::path::Path;

/// How many bodies a run took from the cache and how many it checked again.
fn run(dir: &Path, cache: &Path) -> (u32, u32) {
    // With the lint rules on, a body of the program is checked again (they read what checking
    // it saw), so the program's own bodies are kept only while they are off.
    run_with(dir, cache, &["-check", "-A", "warnings"])
}

/// [`run`] with the arguments `mode` picks: `-check`, or `-exe <path>` for a build.
fn run_with(dir: &Path, cache: &Path, mode: &[&str]) -> (u32, u32) {
    run_in(dir, cache, mode, None)
}

/// [`run_with`] with the library read from `library` when it is given.
fn run_in(dir: &Path, cache: &Path, mode: &[&str], library: Option<&Path>) -> (u32, u32) {
    let mut command = test_support::jaic!();

    if let Some(library) = library {
        command.env("JAIC_STDLIB", library);
    }

    let output = command
        .arg(dir.join("program.jai"))
        .args(mode)
        .args(["-verbose", "-cache"])
        .arg(cache)
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");

    let text = String::from_utf8_lossy(&output.stderr);
    let count = |name: &str| -> u32 {
        let from = text
            .find(name)
            .unwrap_or_else(|| panic!("no `{name}` in {text}"));

        text[from + name.len()..]
            .trim_start_matches([':', ' '])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap()
    };

    (count("body_hit"), count("body_miss"))
}

#[test]
fn an_edit_inside_one_body_checks_that_body_again_and_takes_the_rest() {
    let dir = test_support::TempDir::new("body-cache");
    let cache = dir.join("cache");

    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\n#load \"a.jai\";\n#load \"b.jai\";\n\
         main :: () { print(\"%\\n\", from_a(1) + from_b(2)); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("b.jai"),
        "from_b :: (x: s64) -> s64 { return x * 2; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("a.jai"),
        "from_a :: (x: s64) -> s64 { return x + 1; }\n",
    )
    .unwrap();

    let (hits, _) = run(&dir, &cache);

    assert_eq!(hits, 0, "nothing is kept yet");

    let (hits, misses) = run(&dir, &cache);

    assert!(hits > 100, "{hits} bodies taken");
    assert_eq!(misses, 0);

    std::fs::write(
        dir.join("a.jai"),
        "from_a :: (x: s64) -> s64 { return x + 3; }\n",
    )
    .unwrap();

    let (edited_hits, misses) = run(&dir, &cache);

    assert_eq!(misses, 1, "only the edited body is checked again");
    assert!(
        edited_hits + 1 >= hits,
        "{edited_hits} taken after the edit, {hits} before"
    );
}

#[test]
fn a_warm_build_takes_the_bodies_its_first_build_kept() {
    let dir = test_support::TempDir::new("body-cache-build");
    let cache = dir.join("cache");
    let exe = dir.join("program-exe");
    let exe = exe.to_str().unwrap();

    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hello %\\n\", 1); }\n",
    )
    .unwrap();

    // A build checks the program in the compiler of a workspace, not the one the command line
    // made: its counts are the ones printed.
    let (_, misses) = run_with(&dir, &cache, &["-exe", exe]);

    assert!(misses > 100, "{misses} bodies checked on the first build");

    // The functions carry debug information, which is kept with them.
    let (hits, misses) = run_with(&dir, &cache, &["-exe", exe]);

    assert!(hits > 100, "{hits} bodies taken");
    assert_eq!(misses, 0);
}

/// A library reached through a link is the library, not a folder of the program: what a build of
/// one program kept of it serves another program.
#[cfg(unix)]
#[test]
fn a_library_reached_through_a_link_keeps_its_bodies_for_another_program() {
    let dir = test_support::TempDir::new("body-cache-link");
    let cache = dir.join("cache");
    let folder = dir.join("repository");
    let link = folder.join("stdlib");

    std::os::unix::fs::symlink(test_support::repo::root(), &folder).unwrap();

    let program = |text: &str| std::fs::write(dir.join("program.jai"), text).unwrap();

    program("#import \"Basic\";\nmain :: () { print(\"one %\\n\", 1); }\n");
    run_in(&dir, &cache, &["-check"], Some(&link));
    program("#import \"Basic\";\nOTHER :: 1;\nmain :: () { print(\"two %\\n\", 2); }\n");

    let (hits, _) = run_in(&dir, &cache, &["-check"], Some(&link));

    assert!(hits > 100, "{hits} bodies taken");
}

/// What `jaic -check` says (the lines that start a warning) and how many bodies it took and
/// checked again, with the cache `cache` when it is given.
fn lints(dir: &Path, cache: Option<&Path>) -> (Vec<String>, u32, u32) {
    let mut command = test_support::jaic!();

    command
        .arg(dir.join("program.jai"))
        .args(["-check", "-verbose"]);

    if let Some(cache) = cache {
        command.arg("-cache").arg(cache);
    }

    let output = command.output().unwrap();

    assert!(output.status.success(), "{output:?}");

    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    let mut warnings: Vec<String> = text
        .lines()
        .filter(|line| line.contains("warning[") || line.contains("error["))
        .map(str::to_string)
        .collect();
    let count = |name: &str| -> u32 {
        text.find(name).map_or(0, |from| {
            text[from + name.len()..]
                .trim_start_matches([':', ' '])
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
    };

    warnings.sort();
    (warnings, count("body_hit"), count("body_miss"))
}

/// Checks `program` with no cache, with a cache that is empty, with the cache the first check
/// filled, and with it after an edit inside one body: each says the same, and the second and
/// fourth take the program's own bodies. Returns what it said.
fn same_lints_from_the_cache(program: &str) -> Vec<String> {
    let dir = test_support::TempDir::new("body-cache-lints");
    let cache = dir.join("cache");

    std::fs::write(dir.join("program.jai"), program).unwrap();
    std::fs::write(dir.join("b.jai"), EDIT_ME).unwrap();

    let (plain, ..) = lints(&dir, None);
    let (cold, ..) = lints(&dir, Some(&cache));
    let (warm, hits, misses) = lints(&dir, Some(&cache));

    assert_eq!(cold, plain, "the first check with a cache");
    assert_eq!(warm, plain, "the check that takes bodies");
    assert!(hits > 100, "{hits} bodies taken");
    assert_eq!(misses, 0, "bodies checked again");

    // Changes a number inside the body of `edit_me`: only that body is checked again.
    std::fs::write(dir.join("b.jai"), EDIT_ME.replace("return 7;", "return 8;")).unwrap();

    let (edited, hits, misses) = lints(&dir, Some(&cache));

    assert_eq!(edited, plain, "the check after an edit inside a body");
    assert!(hits > 100, "{hits} bodies taken after the edit");
    assert_eq!(misses, 1, "only the edited body is checked again");

    plain
}

fn said(lines: &[String], rule: &str) -> bool {
    lines
        .iter()
        .any(|l| l.contains(&format!("warning[{rule}]")))
}

/// The end of every program here; the body of `edit_me` is in a file of its own (`b.jai`).
const MAIN: &str =
    "#load \"b.jai\";\nmain :: () { x := edit_me(); print(\"%\\n\", x); entry(); }\n";

const EDIT_ME: &str = "edit_me :: () -> s64 { return 7; }\n";

#[test]
fn a_warm_build_reports_the_warnings_a_cold_build_reports() {
    let dir = test_support::TempDir::new("body-cache-warnings");
    let cache = dir.join("cache");
    let exe = dir.join("program-exe");
    let build = || {
        let output = test_support::jaic!()
            .arg(dir.join("program.jai"))
            .arg("-exe")
            .arg(&exe)
            .arg("-cache")
            .arg(&cache)
            .output()
            .unwrap();

        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stderr).into_owned()
    };

    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\nshow :: (a: s64, b: s64) { print(\"%\\n\", a); }\nmain :: () { show(1, 2); }\n",
    )
    .unwrap();

    let cold = build();
    let warm = build();

    assert!(cold.contains("unused parameter `b`"), "{cold}");
    assert!(warm.contains("unused parameter `b`"), "{warm}");
}

#[test]
fn a_taken_body_still_says_a_parameter_is_unused() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\ntwo :: (a: s64, b: s64) -> s64 {{ return a; }}\nentry :: () {{ two(1, 2); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_parameter"), "{said_so:?}");
}

#[test]
fn a_taken_body_still_says_a_variable_is_unused() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\nvars :: () {{ x := 5; y := 6; print(\"%\\n\", y); }}\nentry :: () {{ vars(); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_variable"), "{said_so:?}");
}

#[test]
fn a_taken_body_still_counts_as_using_what_it_names() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\n#scope_file\nhelper :: () {{}}\nunused :: () {{}}\n\
         #scope_export\nuses :: () {{ helper(); }}\nentry :: () {{ uses(); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_private_declaration"), "{said_so:?}");
    assert_eq!(
        said_so
            .iter()
            .filter(|l| l.contains("unused_private_declaration"))
            .count(),
        1,
        "{said_so:?}"
    );
}

#[test]
fn a_taken_body_still_counts_as_going_through_an_import() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\n#import \"Math\";\n#import \"Sort\";\n\
         roots :: () -> float {{ return sqrt(4.0); }}\nentry :: () {{ roots(); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_import"), "{said_so:?}");
    assert_eq!(
        said_so
            .iter()
            .filter(|l| l.contains("unused_import"))
            .count(),
        1,
        "{said_so:?}"
    );
}

#[test]
fn a_taken_body_still_says_a_result_is_discarded() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\nkeep :: () -> s64 {{ return 1; }} @UseResult\n\
         calls :: () {{ keep(); }}\nentry :: () {{ calls(); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_result"), "{said_so:?}");
}

#[test]
fn a_taken_body_keeps_the_suppressions_it_used_and_says_which_are_stale() {
    let said_so = same_lints_from_the_cache(&format!(
        "#import \"Basic\";\n\
         quiet :: () {{\n    // jailint: allow(unused_variable)\n    z := 1;\n}}\n\
         stale :: () {{\n    // jailint: allow(unused_variable)\n    w := 1; print(\"%\\n\", w);\n}}\nentry :: () {{ quiet(); stale(); }}\n{MAIN}"
    ));

    assert!(said(&said_so, "unused_suppression"), "{said_so:?}");
    assert!(!said(&said_so, "unused_variable"), "{said_so:?}");
}

/// A body of a file that writes code making declarations is checked each time: a body that waited
/// for an inserted declaration is not one a stored copy can stand for.
#[test]
fn a_body_of_a_file_with_an_insert_is_checked_again() {
    let dir = test_support::TempDir::new("body-cache-insert");
    let cache = dir.join("cache");

    std::fs::copy(
        test_support::repo::root()
            .join("tests/compiler/regressions/body-waits-for-inserted-declaration.jai"),
        dir.join("program.jai"),
    )
    .unwrap();

    let first = lints(&dir, Some(&cache));
    let second = lints(&dir, Some(&cache));

    assert_eq!(first.0, second.0);
}

/// The notes a metaprogram reads count as read when the body that ran the metaprogram is not
/// taken from the cache: a warm check says what a cold one says of `@Exported`.
#[test]
fn a_warm_check_still_counts_a_note_a_metaprogram_in_a_body_read() {
    let dir = test_support::TempDir::new("body-cache-notes");
    let cache = dir.join("cache");
    let check = || {
        let mut command = test_support::jaic!();

        command
            .arg(dir.join("program.jai"))
            .args(["-check", "-W", "unused_note", "-cache"])
            .arg(&cache)
            .arg("-verbose");

        let output = command.output().unwrap();
        let text = String::from_utf8_lossy(&output.stderr).into_owned();

        assert!(output.status.success(), "{text}");
        assert!(!text.contains("unused_note"), "{text}");
    };

    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\n#import \"Compiler\";\n\
         reads_notes :: () {\n\
             #run {\n\
                 if get_current_workspace() != 2 return;\n\
                 w := compiler_create_workspace(\"notes\");\n\
                 options := get_build_options(w);\n\
                 options.output_type = .NO_OUTPUT;\n\
                 set_build_options(options, w);\n\
                 compiler_begin_intercept(w);\n\
                 add_build_file(#file, w);\n\
                 while true {\n\
                     message := compiler_wait_for_message();\n\
                     if message.kind == .TYPECHECKED {\n\
                         for item: (cast(*Message_Typechecked) message).procedure_headers {\n\
                             for note: item.expression.notes {\n\
                                 if note.text == \"Exported\" print(\"exported %\\n\", item.expression.name);\n\
                             }\n\
                         }\n\
                     }\n\
                     if message.kind == .COMPLETE break;\n\
                 }\n\
                 compiler_end_intercept(w);\n\
             }\n\
         }\n\
         exported :: () -> int { return 42; } @Exported\n\
         main :: () { reads_notes(); print(\"%\\n\", exported()); }\n",
    )
    .unwrap();

    // Cold, then warm: neither reports `@Exported` as unread.
    check();
    check();
}

/// What `jaic -check -W unused_note` reports of the notes in `program`, checked with no cache,
/// with a cache that is empty and with the one that check filled; the three agree. Also
/// returns how many bodies the last took and how many the first with the cache checked.
fn unread_notes(program: &str) -> (Vec<String>, u32, u32) {
    let dir = test_support::TempDir::new("body-cache-type-notes");
    let cache = dir.join("cache");
    let check = |cache: Option<&Path>| {
        let mut command = test_support::jaic!();

        command
            .arg(dir.join("program.jai"))
            .args(["-check", "-W", "unused_note", "-verbose"]);

        if let Some(cache) = cache {
            command.arg("-cache").arg(cache);
        }

        let output = command.output().unwrap();
        let text = String::from_utf8_lossy(&output.stderr).into_owned();

        assert!(output.status.success(), "{text}");

        let mut notes: Vec<String> = text
            .lines()
            .filter(|l| l.contains("unused_note"))
            .map(str::to_string)
            .collect();

        notes.sort();

        let count = |name: &str| -> u32 {
            text.find(name).map_or(0, |from| {
                text[from + name.len()..]
                    .trim_start_matches([':', ' '])
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
        };

        (notes, count("body_hit"), count("body_miss"))
    };

    std::fs::write(dir.join("program.jai"), program).unwrap();

    let (plain, ..) = check(None);
    let (cold, _, checked) = check(Some(&cache));
    let (warm, hits, _) = check(Some(&cache));

    assert_eq!(cold, plain, "the first check with a cache");
    assert_eq!(warm, plain, "the check that takes bodies");

    (plain, hits, checked)
}

#[test]
fn a_note_compile_time_code_reads_through_type_info_is_read_and_one_it_does_not_is_not() {
    let (unread, hits, _) = unread_notes(
        "#import \"Basic\";\n\
         Thing :: struct {\n    a: s64; @Tag\n    b: s64; @Other\n}\n\
         KNOWN :: #run type_info(Thing).members[0].notes[0] == \"Tag\";\n\
         main :: () { print(\"%\\n\", KNOWN); }\n",
    );

    assert!(unread.iter().any(|l| l.contains("`@Other`")), "{unread:?}");
    assert!(!unread.iter().any(|l| l.contains("`@Tag`")), "{unread:?}");
    assert!(hits > 100, "{hits} bodies taken");
}

#[test]
fn a_body_that_reads_a_note_through_type_info_is_checked_again() {
    let (unread, hits, checked) = unread_notes(
        "#import \"Basic\";\n\
         Thing :: struct {\n    a: s64; @Tag\n    b: s64; @Other\n}\n\
         first :: () -> *Type_Info { return type_info(Thing); }\n\
         tagged :: () -> bool { return #run type_info(Thing).members[0].notes[0] == \"Tag\"; }\n\
         main :: () { print(\"%\\n\", first() != null); print(\"%\\n\", tagged()); }\n",
    );

    assert!(unread.iter().any(|l| l.contains("`@Other`")), "{unread:?}");
    assert!(!unread.iter().any(|l| l.contains("`@Tag`")), "{unread:?}");
    assert!(hits > 100, "{hits} bodies taken");
    assert!(checked > hits, "{checked} bodies checked, {hits} taken");
}

/// Compiles `program`, with `held` as the `held.jai` beside it, three times over one cache; each
/// time its `#run`s have to succeed.
fn runs_alike_from_the_cache(program: &str, held: &str) {
    let dir = test_support::TempDir::new("body-cache-code");
    let cache = dir.join("cache");

    std::fs::write(dir.join("program.jai"), program).unwrap();
    std::fs::write(dir.join("held.jai"), held).unwrap();

    for _ in 0..3 {
        run(&dir, &cache);
    }
}

/// A body that holds a `Code` value holds its number among the codes of one compile. A compile
/// that takes other bodies from the cache makes fewer, so the number names none there, or another.
#[test]
fn a_body_that_passes_a_code_value_is_checked_again() {
    // Each call passes the `Code` default of `add_build_string`.
    runs_alike_from_the_cache(
        r#"
#import "Basic";
#import "Compiler";

add :: (name: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    return w;
}

first :: () {
    w := add("first");
    add_build_string("main :: () {}", w);
}

second :: () {
    w := add("second");
    add_build_string("main :: () {}", w);
}

#run first();
#run second();
main :: () {}
"#,
        "",
    );
}

/// The same for a `Code` value in the data of a constant. The constants are in another file: a
/// body of a file with `#code` in it is always checked again.
#[test]
fn a_body_with_a_code_value_in_its_data_is_checked_again() {
    runs_alike_from_the_cache(
        r#"
#import "Basic";
#import "Compiler";
#load "held.jai";

add :: (name: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    return w;
}

first :: () {
    held := FIRST;
    w := add("first");
    add_build_string("main :: () {}", w, held[1].code);
}

second :: () {
    held := SECOND;
    w := add("second");
    add_build_string("main :: () {}", w, held[1].code);
}

#run first();
#run second();
main :: () {}
"#,
        "Held :: struct { code: Code; }
FIRST :: Held.[.{#code,null}, .{#code,null}];
SECOND :: Held.[.{#code,null}, .{#code,null}];
",
    );
}
