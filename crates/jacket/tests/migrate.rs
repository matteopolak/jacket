//! `jacket migrate`: a dry run prints the diff and writes nothing; `--apply` writes only what
//! git could give back.
use std::path::Path;
use std::process::{Command, Output};

use test_support::repo::stdlib;

const OLD: &str =
    "#import \"Basic\";\nmain :: () {\n    a := 1;\n    b := 2;\n    Swap(*a, *b);\n}\n";

const NEW: &str =
    "#import \"Basic\";\nmain :: () {\n    a := 1;\n    b := 2;\n    swap(*a, *b);\n}\n";


/// A scratch directory of its own, so tests do not share files. It is a project root, so the
/// migration covers this folder and never one that holds the temporary directory.
#[path = "migrate/moved.rs"]
mod moved;

fn scratch(name: &str) -> test_support::TempDir {
    let dir = test_support::TempDir::new(&format!("jacket-test-{name}"));

    std::fs::create_dir_all(&dir).expect("create the scratch directory");
    std::fs::write(dir.join("jacket.toml"), "").expect("write the project file");
    dir
}

fn migrate(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jacket"))
        .arg("migrate")
        .args(args)
        .current_dir(dir)
        .env("JAIC_STDLIB", stdlib())
        .output()
        .expect("run jacket")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .status()
        .expect("run git");

    assert!(status.success(), "git {args:?}");
}

/// A git repository holding `main.jai` with `text`, committed.
fn repository(name: &str, text: &str) -> test_support::TempDir {
    let dir = scratch(name);

    std::fs::write(dir.join("main.jai"), text).unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "main.jai"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
}

#[test]
fn a_dry_run_prints_the_diff_and_writes_nothing() {
    let dir = repository("migrate-dry", OLD);
    let out = migrate(&dir, &[]);

    assert!(out.status.success(), "{}", text(&out));
    let shown = text(&out);

    assert!(shown.contains("\n-    Swap(*a, *b);\n"), "{shown}");
    assert!(shown.contains("\n+    swap(*a, *b);\n"), "{shown}");
    assert!(
        shown.contains("main.jai:5:5: renamed-identifiers"),
        "{shown}"
    );
    assert!(shown.contains("nothing written"), "{shown}");
    assert_eq!(std::fs::read_to_string(dir.join("main.jai")).unwrap(), OLD);
}

#[test]
fn apply_writes_files_git_can_give_back() {
    let dir = repository("migrate-apply", OLD);
    let out = migrate(&dir, &["--apply"]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.jai")).unwrap(), NEW);
    let again = migrate(&dir, &[]);

    assert!(
        text(&again).contains("nothing to migrate"),
        "{}",
        text(&again)
    );
}

#[test]
fn apply_refuses_uncommitted_changes_unless_allowed() {
    let dir = repository("migrate-dirty", OLD);
    let edited = format!("{OLD}// mine\n");

    std::fs::write(dir.join("main.jai"), &edited).unwrap();
    let out = migrate(&dir, &["--apply"]);

    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("commit or stash them first"),
        "{}",
        text(&out)
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("main.jai")).unwrap(),
        edited
    );
    // Staged counts too: git could not tell the staged text from the migration's.
    git(&dir, &["add", "main.jai"]);
    assert_eq!(migrate(&dir, &["--apply"]).status.code(), Some(2));
    let out = migrate(&dir, &["--apply", "--allow-dirty"]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.jai")).unwrap(),
        format!("{NEW}// mine\n")
    );
}

#[test]
fn apply_refuses_untracked_files() {
    let dir = repository("migrate-untracked", "main :: () {}\n");

    std::fs::write(dir.join("old.jai"), OLD).unwrap();
    let out = migrate(&dir, &["old.jai", "--apply"]);

    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert_eq!(std::fs::read_to_string(dir.join("old.jai")).unwrap(), OLD);
}

#[test]
fn apply_outside_git_needs_allow_no_vcs() {
    let dir = scratch("migrate-no-vcs");

    std::fs::write(dir.join("main.jai"), OLD).unwrap();
    let out = migrate(&dir, &["--apply"]);

    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("--allow-no-vcs"), "{}", text(&out));
    let out = migrate(&dir, &["--apply", "--allow-no-vcs"]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.jai")).unwrap(), NEW);
}

/// A project that excludes `skip/` and ignores `vendor/` in git, with old code in each, beside a
/// `main.jai` that needs nothing.
fn project_with_hidden_code(name: &str) -> test_support::TempDir {
    let dir = repository(name, NEW);

    std::fs::write(dir.join("jacket.toml"), "[lint]\nexclude = [\"skip/**\"]\n").unwrap();
    std::fs::write(dir.join(".gitignore"), "/vendor/\n").unwrap();

    for folder in ["skip", "vendor"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join("old.jai"), OLD).unwrap();
    }

    dir
}

#[test]
fn a_file_named_on_the_command_line_is_migrated_though_the_project_excludes_it() {
    let dir = project_with_hidden_code("migrate-explicit-excluded");
    let out = migrate(&dir, &["skip/old.jai"]);

    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("\n+    swap(*a, *b);\n"),
        "{}",
        text(&out)
    );
    assert!(!text(&out).contains("nothing to migrate"), "{}", text(&out));
}

#[test]
fn a_file_named_on_the_command_line_is_migrated_though_git_ignores_it() {
    let dir = project_with_hidden_code("migrate-explicit-ignored");
    let out = migrate(&dir, &["vendor/old.jai"]);

    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("\n+    swap(*a, *b);\n"),
        "{}",
        text(&out)
    );
}

#[test]
fn walking_a_folder_skips_excluded_and_git_ignored_files() {
    let dir = project_with_hidden_code("migrate-walk-hidden");

    for args in [&[][..], &["."][..]] {
        let out = migrate(&dir, args);

        assert!(out.status.success(), "{args:?}: {}", text(&out));
        assert!(text(&out).contains("nothing to migrate"), "{}", text(&out));
        assert!(!text(&out).contains("old.jai"), "{}", text(&out));
    }
}

#[test]
fn walking_a_git_work_tree_without_git_is_an_error_but_a_named_file_still_works() {
    let dir = project_with_hidden_code("migrate-walk-no-git");
    // A folder with nothing on the path: git cannot be run.
    let empty = dir.join("empty-path");

    std::fs::create_dir_all(&empty).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_jacket"))
            .arg("migrate")
            .args(args)
            .current_dir(&dir)
            .env("JAIC_STDLIB", stdlib())
            .env("PATH", &empty)
            .output()
            .expect("run jacket")
    };
    let out = run(&["."]);

    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("`git` is needed to list the files of a git work tree"),
        "{}",
        text(&out)
    );
    assert!(
        text(&out).contains("pass the files by name"),
        "{}",
        text(&out)
    );
    let out = run(&["main.jai"]);

    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_mistyped_migration_name_gets_a_suggestion() {
    let dir = scratch("migrate-only");

    std::fs::write(dir.join("main.jai"), OLD).unwrap();
    let out = migrate(&dir, &["--only", "renamed-identifier"]);

    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out).contains("did you mean `renamed-identifiers`?"),
        "{}",
        text(&out)
    );
}

#[test]
fn list_names_every_migration() {
    let out = migrate(Path::new("."), &["--list"]);

    assert!(out.status.success());
    assert!(text(&out).contains("renamed-identifiers"), "{}", text(&out));
}

/// `old` migrated with `--apply --allow-no-vcs`, with what the command printed.
fn migrated(name: &str, old: &str) -> (String, String) {
    let dir = scratch(name);

    std::fs::write(dir.join("main.jai"), old).unwrap();
    let out = migrate(&dir, &["--apply", "--allow-no-vcs"]);

    assert!(out.status.success(), "{}", text(&out));
    (
        std::fs::read_to_string(dir.join("main.jai")).unwrap(),
        text(&out),
    )
}

#[test]
fn each_migration_rewrites_its_old_form() {
    let old = r#"#import "Basic";
#import "Math";
M :: #import "Math";
libc :: #foreign_system_library "libc";
main :: () {
    v := make_vector2(1, 2);
    w := M.make_vector3(1, 2, 3);
    p := New(int, allocator = temp);
    s := copy_string("x", allocator = temp);
}
"#;
    let new = r#"#import "Basic";
#import "Math";
M :: #import "Math";
libc :: #system_library "libc";
main :: () {
    v := Vector2.{1, 2};
    w := M.Vector3.{1, 2, 3};
    p := New(int,, allocator = temp);
    s := copy_string("x",, allocator = temp);
}
"#;
    let (after, shown) = migrated("migrate-each", old);

    assert_eq!(after, new, "{shown}");
}

#[test]
fn code_that_is_valid_today_is_left_alone() {
    // Its own `Context`, a `make_vector3` overload that still exists, and an allocator that is
    // already a context argument.
    let old = r#"#import "Basic";
#import "Math";
Context :: struct { depth: int; }
main :: () {
    c: Context;
    v := make_vector3(Vector2.{1, 2}, 5);
    p := New(int,, allocator = temp);
}
"#;
    let (after, shown) = migrated("migrate-valid", old);

    assert_eq!(after, old, "{shown}");
    assert!(shown.contains("nothing to migrate"), "{shown}");
}

/// `old` migrates to `new`, and `new` is then left alone.
fn assert_migrates(name: &str, old: &str, new: &str) {
    let (after, shown) = migrated(name, old);

    assert_eq!(after, new, "{shown}");
    let (again, shown) = migrated(&format!("{name}-again"), new);

    assert_eq!(again, new, "second run changed the code: {shown}");
    assert!(shown.contains("nothing to migrate"), "{shown}");
}

#[test]
fn renamed_basic_procedures_take_their_new_names() {
    assert_migrates(
        "migrate-renamed",
        r#"#import "Basic";
#import "Sort";
#import "Compiler";
main :: () {
    a := 1;
    b := 2;
    Swap(*a, *b);
    t := get_time();
    words := string.["b", "a"];
    bubble_sort(words, compare_strings);
    context.allocator = __temporary_allocator;
    args := compiler_get_command_line_arguments();
}
"#,
        r#"#import "Basic";
#import "Sort";
#import "Compiler";
main :: () {
    a := 1;
    b := 2;
    swap(*a, *b);
    t := seconds_since_init();
    words := string.["b", "a"];
    bubble_sort(words, compare_strings);
    context.allocator = temp;
    args := get_build_options().compile_time_command_line;
}
"#,
    );
}

#[test]
fn a_renamed_procedure_inside_a_macro_body_is_renamed_there() {
    assert_migrates(
        "migrate-renamed-in-macro",
        r#"#import "Basic";
#import "Sort";
sorted :: (words: [] string) #expand {
    Swap(*words[0], *words[1]);
}
main :: () {
    a := string.["b", "a"];
    b := string.["d", "c"];
    sorted(a);
    sorted(b);
}
"#,
        r#"#import "Basic";
#import "Sort";
sorted :: (words: [] string) #expand {
    swap(*words[0], *words[1]);
}
main :: () {
    a := string.["b", "a"];
    b := string.["d", "c"];
    sorted(a);
    sorted(b);
}
"#,
    );
}

#[test]
fn a_procedure_the_program_declares_keeps_its_name() {
    let old = r#"#import "Basic";
Swap :: (a: *int, b: *int) { t := a.*; a.* = b.*; b.* = t; }
get_time :: () -> float64 { return 1; }
main :: () {
    a := 1;
    b := 2;
    Swap(*a, *b);
    t := get_time();
}
"#;
    let (after, shown) = migrated("migrate-own-names", old);

    assert_eq!(after, old, "{shown}");
}

#[test]
fn the_build_options_output_type_is_renamed() {
    assert_migrates(
        "migrate-compiler-names",
        r#"#import "Compiler";
main :: () {
    options := get_build_options();
    options.output_type = Build_Output_Type.NO_OUTPUT;
}
"#,
        r#"#import "Compiler";
main :: () {
    options := get_build_options();
    options.output_type = Build_Options.Output_Type.NO_OUTPUT;
}
"#,
    );
}

#[test]
fn file_list_follows_directory_symlinks_by_its_new_name() {
    assert_migrates(
        "migrate-file-list",
        "#import \"File_Utilities\";\nmain :: () {\n    files := file_list(\".\", recursive = true, follow_symlinks = false);\n}\n",
        "#import \"File_Utilities\";\nmain :: () {\n    files := file_list(\".\", recursive = true, follow_directory_symlinks = false);\n}\n",
    );
}

#[test]
fn new_and_new_array_initialize_by_the_new_name() {
    assert_migrates(
        "migrate-new-array",
        "#import \"Basic\";\nmain :: () {\n    a := NewArray(4, u8, initialized = false);\n    p := New(int, initialized = false);\n}\n",
        "#import \"Basic\";\nmain :: () {\n    a := NewArray(4, u8, initialize = false);\n    p := New(int, initialize = false);\n}\n",
    );
}

#[test]
fn vector_arguments_that_start_with_a_cast_are_rewritten() {
    assert_migrates(
        "migrate-vector-cast",
        r#"#import "Math";
main :: () {
    w := 640;
    a := make_vector2(cast(float) w / 2, cast(float) w / 2);
    b := make_vector2(xx (w / 2), xx (w / 2));
    f := (v: Vector2) -> Vector2 { return v; };
    c := f(make_vector2(cast(float) w, 1));
}
"#,
        r#"#import "Math";
main :: () {
    w := 640;
    a := Vector2.{cast(float) w / 2, cast(float) w / 2};
    b := Vector2.{xx (w / 2), xx (w / 2)};
    f := (v: Vector2) -> Vector2 { return v; };
    c := f(Vector2.{cast(float) w, 1});
}
"#,
    );
}

#[test]
fn an_ifx_loses_the_semicolon_before_its_else() {
    assert_migrates(
        "migrate-ifx-else",
        r#"#import "Basic";
main :: () {
    ok := true;
    print("%\n", ifx ok "yes"; else "no");
}
"#,
        r#"#import "Basic";
main :: () {
    ok := true;
    print("%\n", ifx ok "yes" else "no");
}
"#,
    );
}

#[test]
fn table_find_results_are_taken_in_their_current_order() {
    assert_migrates(
        "migrate-table-find",
        r#"#import "Basic";
#import "Hash_Table";
look :: (table: *Table(int, int), key: int) -> int {
    value, found := table_find(table, key);
    if found return value;
    return -1;
}
total :: (table: *Table(int, [] int), key: int) -> int {
    items, _ := table_find(table, key);
    sum := 0;
    for items sum += it;
    return sum;
}
main :: () {}
"#,
        r#"#import "Basic";
#import "Hash_Table";
look :: (table: *Table(int, int), key: int) -> int {
    found, value := table_find(table, key);
    if found return value;
    return -1;
}
total :: (table: *Table(int, [] int), key: int) -> int {
    _, items := table_find(table, key);
    sum := 0;
    for items sum += it;
    return sum;
}
main :: () {}
"#,
    );
}

#[test]
fn table_find_with_a_bool_value_is_left_alone() {
    let old = r#"#import "Basic";
#import "Hash_Table";
main :: () {
    table: Table(int, bool);
    value, found := table_find(*table, 1);
    if found print("%\n", value);
}
"#;
    let (after, shown) = migrated("migrate-table-find-bool", old);

    assert_eq!(after, old, "{shown}");
}

#[test]
fn a_place_directive_becomes_an_overlay() {
    assert_migrates(
        "migrate-place",
        r#"#import "Basic";
#import "Math";
Segment :: struct {
    p1: Vector3;
    p2: Vector3;
    #place p1;
    points: [2] Vector3;
}
main :: () {
    s: Segment;
    s.points[1] = .{1, 2, 3};
    print("%\n", size_of(Segment));
}
"#,
        r#"#import "Basic";
#import "Math";
Segment :: struct {
    p1: Vector3;
    p2: Vector3;
    #overlay(p1)
    points: [2] Vector3;
}
main :: () {
    s: Segment;
    s.points[1] = .{1, 2, 3};
    print("%\n", size_of(Segment));
}
"#,
    );
}

#[test]
fn a_prefix_dereference_becomes_the_postfix_form() {
    assert_migrates(
        "migrate-prefix-dereference",
        r#"#import "Basic";
S :: struct { n: *int; }
read :: (p: *int) -> int { return <<p; }
shifted :: (x: int) -> int { return (cast(int) x) << 1; }
main :: () {
    x := 3;
    p := *x;
    pp := *p;
    s := S.{p};
    a := <<p;
    <<p = a + 1;
    b := <<cast(*int) p;
    c := <<s.n;
    d := << <<pp;
    e := <<pp + x << 2;
    <<s.n = 5;
    f := cast(int) <<p;
    g := <<(p);
    print("%\n", a + b + c + d + e + f + g + read(p) + (x << 1));
}
"#,
        r#"#import "Basic";
S :: struct { n: *int; }
read :: (p: *int) -> int { return p.*; }
shifted :: (x: int) -> int { return (cast(int) x) << 1; }
main :: () {
    x := 3;
    p := *x;
    pp := *p;
    s := S.{p};
    a := p.*;
    p.* = a + 1;
    b := (cast(*int) p).*;
    c := s.n.*;
    d := pp.*.*;
    e := pp.* + x << 2;
    s.n.* = 5;
    f := cast(int) p.*;
    g := (p).*;
    print("%\n", a + b + c + d + e + f + g + read(p) + (x << 1));
}
"#,
    );
}

#[test]
fn a_free_with_a_decoder_marker_becomes_the_format_procedure() {
    assert_migrates(
        "migrate-decoded-marker",
        r#"#import "Basic";
Json :: #import "Extensions/Json";
#import "Extensions/Toml";
#import "Extensions/Csv";
Proto :: #import "Extensions/Protobuf";
User :: struct { name: string; }
Block :: struct { proto_free :: (value: *Block) {} }
main :: () {
    user, _ := Json.from_json(User, "{}");
    Json.free(*user, Json.Json_Decoded);
    users: [..] User;
    defer free(*users[0], Csv_Decoded);
    block: Block;
    Proto.free(*block, Proto.Protobuf_Decoded);
    free(*user.name);
    free(*user, Toml_Decoded);
}
"#,
        r#"#import "Basic";
Json :: #import "Extensions/Json";
#import "Extensions/Toml";
#import "Extensions/Csv";
Proto :: #import "Extensions/Protobuf";
User :: struct { name: string; }
Block :: struct { proto_free :: (value: *Block) {} }
main :: () {
    user, _ := Json.from_json(User, "{}");
    Json.free_json(*user);
    users: [..] User;
    defer free_csv(*users[0]);
    block: Block;
    Proto.free_protobuf(*block);
    free(*user.name);
    free_toml(*user);
}
"#,
    );
}

#[test]
fn the_long_double_module_becomes_float128() {
    assert_migrates(
        "migrate-long-double",
        "#import \"Basic\";\n#import \"Extensions/Long_Double\";\nmain :: () {\n    x: Long_Double = 1;\n    if LONG_DOUBLE_IS_WIDE print(\"%\\n\", x / 3);\n}\n",
        "#import \"Basic\";\nmain :: () {\n    x: float128 = 1;\n    if true print(\"%\\n\", x / 3);\n}\n",
    );
}

#[test]
fn a_file_that_is_not_utf8_is_left_alone_with_a_note() {
    let dir = scratch("migrate-not-utf8");

    std::fs::write(dir.join("main.jai"), format!("#load \"other.jai\";\n{OLD}")).unwrap();
    std::fs::write(dir.join("other.jai"), b"x :: \"\xff\";\n").unwrap();
    let out = migrate(&dir, &["--apply", "--allow-no-vcs", "main.jai"]);

    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("note: `other.jai` is not UTF-8 text"),
        "{}",
        text(&out)
    );
    let main = std::fs::read_to_string(dir.join("main.jai")).unwrap();

    assert!(main.contains("swap(*a, *b);"), "{main}");
}

#[test]
fn an_allocator_that_is_the_first_argument_moves_to_the_context() {
    assert_migrates(
        "migrate-allocator-first",
        r#"#import "Basic";
main :: () {
    a := make_text(allocator = temp);
    g(allocator = temp);
    c := f(allocator = temp, n = 2);
}
make_text :: () -> string { return ""; }
g :: () {}
f :: (n := 1) -> int { return n; }
"#,
        r#"#import "Basic";
main :: () {
    a := make_text(,, allocator = temp);
    g(,, allocator = temp);
    c := f(n = 2,, allocator = temp);
}
make_text :: () -> string { return ""; }
g :: () {}
f :: (n := 1) -> int { return n; }
"#,
    );
}

#[test]
fn arguments_after_the_allocator_stay_ordinary_arguments() {
    assert_migrates(
        "migrate-allocator-order",
        r#"#import "Basic";
main :: () {
    p := New(int, allocator = temp, initialized = false);
}
"#,
        r#"#import "Basic";
main :: () {
    p := New(int, initialize = false,, allocator = temp);
}
"#,
    );
}

#[test]
fn a_backtick_return_leaves_the_invoker() {
    assert_migrates(
        "migrate-backtick-return",
        r#"#import "Basic";
require :: (ok: bool) #expand {
    if !ok `return false;
}
fail :: () #expand { `return; }
positive :: (x: int) -> bool {
    require(x > 0);
    return true;
}
stop :: () { fail(); }
main :: () {
    stop();
    print("%\n", positive(3));
}
"#,
        r#"#import "Basic";
require :: (ok: bool) #expand {
    if !ok return,invoker false;
}
fail :: () #expand { return,invoker; }
positive :: (x: int) -> bool {
    require(x > 0);
    return true;
}
stop :: () { fail(); }
main :: () {
    stop();
    print("%\n", positive(3));
}
"#,
    );
}

#[test]
fn a_backtick_defer_belongs_to_the_callers_scope() {
    assert_migrates(
        "migrate-backtick-defer",
        r#"#import "Basic";
depth := 0;
enter :: () #expand {
    depth += 1;
    `defer depth -= 1;
}
leave_note :: (label: string) #expand {
    `defer { print("leaving %\n", label); }
}
main :: () {
    {
        enter();
        leave_note("block");
        print("%\n", depth);
    }
    print("%\n", depth);
}
"#,
        r#"#import "Basic";
depth := 0;
enter :: (caller := #scope_caller) #expand {
    depth += 1;
    defer,scope(caller) depth -= 1;
}
leave_note :: (label: string, caller := #scope_caller) #expand {
    defer,scope(caller) { print("leaving %\n", label); }
}
main :: () {
    {
        enter();
        leave_note("block");
        print("%\n", depth);
    }
    print("%\n", depth);
}
"#,
    );
}

#[test]
fn a_backtick_push_context_belongs_to_the_callers_scope() {
    assert_migrates(
        "migrate-backtick-push-context",
        r#"#import "Basic";
quiet :: () #expand {
    next := context;
    `push_context,defer_pop next;
}
same :: () #expand {
    `push_context,defer_pop;
}
main :: () {
    {
        quiet();
        same();
        print("%\n", 7);
    }
}
"#,
        r#"#import "Basic";
quiet :: (caller := #scope_caller) #expand {
    next := context;
    push_context,defer_pop(caller) next;
}
same :: (caller := #scope_caller) #expand {
    push_context,defer_pop(caller) context;
}
main :: () {
    {
        quiet();
        same();
        print("%\n", 7);
    }
}
"#,
    );
}

#[test]
fn a_backtick_name_is_read_through_the_callers_scope() {
    assert_migrates(
        "migrate-backtick-name",
        r#"#import "Basic";
bump :: (by: int) #expand {
    `counter += by;
    `log(`counter);
}
log :: (n: int) { print("%\n", n); }
main :: () {
    counter := 1;
    bump(2);
}
"#,
        r#"#import "Basic";
bump :: (by: int, caller := #scope_caller) #expand {
    caller.counter += by;
    caller.log(caller.counter);
}
log :: (n: int) { print("%\n", n); }
main :: () {
    counter := 1;
    bump(2);
}
"#,
    );
}

#[test]
fn backtick_forms_in_one_macro_share_one_scope_parameter() {
    assert_migrates(
        "migrate-backtick-shared-parameter",
        r#"#import "Basic";
count_calls :: () #expand {
    `calls += 1;
    `defer `calls -= 1;
    if `calls > 3 `return;
}
mine :: (caller: int, other := #scope_caller) #expand {
    `calls += caller;
}
main :: () {
    calls := 0;
    count_calls();
    mine(1);
}
"#,
        r#"#import "Basic";
count_calls :: (caller := #scope_caller) #expand {
    caller.calls += 1;
    defer,scope(caller) caller.calls -= 1;
    if caller.calls > 3 return,invoker;
}
mine :: (caller: int, other := #scope_caller) #expand {
    other.calls += caller;
}
main :: () {
    calls := 0;
    count_calls();
    mine(1);
}
"#,
    );
}

#[test]
fn backtick_declarations_are_left_alone() {
    // They declare names in the caller; a `Scope` cannot declare, so nothing replaces them.
    let old = r#"#import "Basic";
declare :: () #expand {
    `made := 3;
    `again: int = 4;
}
main :: () {
    declare();
    print("%\n", made + again);
}
"#;
    let (after, shown) = migrated("migrate-backtick-declarations", old);

    assert_eq!(after, old, "{shown}");
}

#[test]
fn a_backtick_defer_in_a_for_expansion_gets_a_note() {
    // The compiler calls `for_expansion` with a fixed parameter list.
    let old = r#"#import "Basic";
Bag :: struct { n: int; }
for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand {
    `defer print("done\n");
    for i: 0..bag.n-1 {
        `it := i;
        #insert body;
    }
}
main :: () {
    bag := Bag.{2};
    for bag print("%\n", it);
}
"#;
    let (after, shown) = migrated("migrate-backtick-for-expansion", old);

    assert!(after.contains("`defer print(\"done\\n\");"), "{after}");
    assert!(shown.contains("note:"), "{shown}");
    assert!(shown.contains("for_expansion"), "{shown}");
}

#[test]
fn the_scope_parameter_takes_a_name_the_macro_does_not_use() {
    assert_migrates(
        "migrate-backtick-parameter-name",
        r#"#import "Basic";
add :: (caller: int,) #expand {
    `total += caller;
}
main :: () {
    total := 0;
    add(2);
    print("%\n", total);
}
"#,
        r#"#import "Basic";
add :: (caller: int, caller_scope := #scope_caller) #expand {
    caller_scope.total += caller;
}
main :: () {
    total := 0;
    add(2);
    print("%\n", total);
}
"#,
    );
}

#[test]
fn a_backtick_name_after_a_condition_is_not_taken_for_a_declaration() {
    assert_migrates(
        "migrate-backtick-name-in-condition",
        r#"#import "Basic";
check :: (flag: bool) -> bool { return flag; }
probe :: () #expand {
    if check(`flag) for 0..1 { `hits += 1; }
}
main :: () {
    flag := true;
    hits := 0;
    probe();
    print("%\n", hits);
}
"#,
        r#"#import "Basic";
check :: (flag: bool) -> bool { return flag; }
probe :: (caller := #scope_caller) #expand {
    if check(caller.flag) for 0..1 { caller.hits += 1; }
}
main :: () {
    flag := true;
    hits := 0;
    probe();
    print("%\n", hits);
}
"#,
    );
}

#[test]
fn a_for_expansion_binds_its_names_instead_of_declaring_them_in_the_caller() {
    assert_migrates(
        "migrate-backtick-for-expansion-names",
        r#"#import "Basic";
Ring :: struct { values: [4] int; }
for_expansion :: (ring: *Ring, body: Code, flags: For_Flags) #expand {
    `it_index := 0;
    for 0..3 {
        `it := ring.values[`it_index];
        #insert body;
        `it_index += 1;
    }
}
main :: () {
    ring := Ring.{ values = .[1, 2, 3, 4] };
    for ring print("% % ", it_index, it);
    print("\n");
}
"#,
        r#"#import "Basic";
Ring :: struct { values: [4] int; }
for_expansion :: (ring: *Ring, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    it_index := 0;
    for 0..3 {
        it := ring.values[it_index];
        #scope_bind(iterators)(it_index, it);
        #insert,scope(body_scope) body;
        it_index += 1;
    }
}
main :: () {
    ring := Ring.{ values = .[1, 2, 3, 4] };
    for ring print("% % ", it_index, it);
    print("\n");
}
"#,
    );
}

#[test]
fn a_for_expansion_that_declares_its_name_in_branches_gets_a_note() {
    // One `it` per branch has no single declaration to bind.
    let old = r#"#import "Basic";
Bag :: struct { n: int; }
for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand {
    for i: 0..bag.n-1 {
        if i > 1 {
            `it := i * 2;
        } else {
            `it := i;
        }
        #insert body;
    }
}
main :: () {
    bag := Bag.{3};
    for bag print("%\n", it);
}
"#;
    let (after, shown) = migrated("migrate-for-expansion-branches", old);

    assert_eq!(after, old, "{shown}");
    assert!(shown.contains("note:"), "{shown}");
    assert!(shown.contains("`it`"), "{shown}");
}

#[test]
fn a_macro_with_a_modify_block_is_still_a_macro() {
    assert_migrates(
        "migrate-backtick-modify",
        r#"#import "Basic";
bump :: (n: int) #expand
#modify { return true; }
{
    `total += n;
}
main :: () {
    total := 0;
    bump(2);
    print("%\n", total);
}
"#,
        r#"#import "Basic";
bump :: (n: int, caller := #scope_caller) #expand
#modify { return true; }
{
    caller.total += n;
}
main :: () {
    total := 0;
    bump(2);
    print("%\n", total);
}
"#,
    );
}

#[test]
fn a_for_expansion_that_declares_several_names_at_once_gets_a_note() {
    let old = r#"#import "Basic";
Pair :: struct { a: int; b: int; }
for_expansion :: (p: Pair, body: Code, flags: For_Flags) #expand {
    `it_index := 0;
    `it, `other := p.a, p.b;
    #insert body;
}
main :: () {
    for Pair.{1, 2} print("% %\n", it, other);
}
"#;
    let (after, shown) = migrated("migrate-for-expansion-several", old);

    assert_eq!(after, old, "{shown}");
    assert!(shown.contains("several names"), "{shown}");
}

#[test]
fn a_file_loaded_from_outside_the_work_tree_is_guarded_by_its_own_repository() {
    let old = "helper :: (p: *int) -> int {\n    return <<p;\n}\n";
    let new = "helper :: (p: *int) -> int {\n    return p.*;\n}\n";
    let shared = repository("migrate-shared", old);
    let load = format!(
        "#load \"{}\";\n",
        shared
            .join("main.jai")
            .display()
            .to_string()
            .replace('\\', "/")
    );
    let dir = repository("migrate-loads-outside", &format!("{OLD}{load}"));
    // Committed in a repository of its own, so git can give it back.
    let out = migrate(&dir, &["--apply"]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        std::fs::read_to_string(shared.join("main.jai")).unwrap(),
        new
    );
    // A change in that repository is one the migration would mix with its own.
    git(&dir, &["checkout", "-q", "."]);
    std::fs::write(shared.join("main.jai"), format!("{old}// mine\n")).unwrap();
    let out = migrate(&dir, &["--apply"]);

    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("commit or stash them first"),
        "{}",
        text(&out)
    );
}

#[test]
fn apply_leaves_a_file_git_ignores_alone() {
    let dir = scratch("migrate-ignored");

    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join(".gitignore"), "main.jai\n").unwrap();
    std::fs::write(dir.join("main.jai"), OLD).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);

    let out = migrate(&dir, &["--apply", "main.jai"]);

    assert!(!out.status.success(), "{}", text(&out));
    assert_eq!(std::fs::read_to_string(dir.join("main.jai")).unwrap(), OLD);
}
