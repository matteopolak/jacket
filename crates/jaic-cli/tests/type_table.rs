//! The table `get_type_table()` returns to compile-time code is made when the code reads it.
use std::fs;

/// How many times the compiler described every type while it checked `source`, and what the
/// program's compile-time code printed. `name` names the program's folder.
fn table_passes(name: &str, source: &str) -> (u64, String) {
    let dir = std::env::temp_dir().join(format!("type-table-{name}-{}", std::process::id()));

    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.jai"), source).unwrap();

    let output = test_support::jaic!()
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

    let passes = stderr
        .lines()
        .find_map(|line| line.strip_prefix("jaic-stat: type-table-passes "))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `jaic-stat: type-table-passes` line in {stderr}"));

    (passes, String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The memory debugger's leak report reads the table, and every allocation can lead to it.
#[test]
fn a_run_that_could_read_the_type_table_but_does_not_makes_none() {
    let (passes, printed) = table_passes(
        "unread",
        r#"
#import "Basic";
#import "Compiler";

count_types :: (wanted: bool) -> int {
    if wanted return get_type_table().count;
    return 0;
}

// The first run compiles the bodies, so the second can see where its calls lead.
#run print("%\n", count_types(false));
#run print("%\n", count_types(false));

main :: () {}
"#,
    );

    assert_eq!(printed, "0\n0\n");
    assert_eq!(passes, 0);
}

/// The table is as new as the call that reads it: it lists a struct the running code has just made.
#[test]
fn a_run_sees_the_types_made_after_it_began() {
    let (_, printed) = table_passes(
        "late",
        r#"
#import "Basic";
#import "Compiler";

Bytes :: struct(n: s64) {
    data: [n] u8;
}

listed :: (size: s64) -> bool {
    for get_type_table() {
        if it.type == .STRUCT && it.runtime_size == size && (cast(*Type_Info_Struct) it).name == "Bytes" return true;
    }

    return false;
}

#run {
    size := 1231;
    before := listed(size);
    made := #dynamic_specialize Bytes(n = size);
    print("% % %\n", before, (cast(*Type_Info) made).runtime_size, listed(size));
}

main :: () {}
"#,
    );

    assert_eq!(printed, "false 1231 true\n");
}

/// C calls the comparison, which cannot wait: its table is ready before C runs.
#[cfg(unix)]
#[test]
fn a_c_callback_reads_the_type_table() {
    let (passes, printed) = table_passes(
        "callback",
        r#"
#import "Basic";
#import "Compiler";

libc :: #system_library "libc";
qsort :: (base: *void, count: u64, size: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

Unused :: struct {
    x: float;
}

found: bool;
outer: *#Context;

compare :: (a: *void, b: *void) -> s32 #c_call {
    push_context outer.* {
        for get_type_table() {
            if it.type == .STRUCT && (cast(*Type_Info_Struct) it).name == "Unused" found = true;
        }
    }

    return (cast(*s32) a).* - (cast(*s32) b).*;
}

#run {
    numbers := s32.[2, 1];
    outer = *context;
    qsort(numbers.data, 2, 4, compare);
    print("% % %\n", numbers[0], numbers[1], found);
}

main :: () {}
"#,
    );

    assert_eq!(printed, "1 2 true\n");
    assert!(passes > 0);
}

/// The run waits for the table where it reads it: what it did before is not done again. A thread
/// cannot wait, so its table is ready before it starts.
#[test]
fn a_run_reads_the_type_table_after_an_effect_and_in_a_thread() {
    let (passes, printed) = table_passes(
        "read",
        r#"
#import "Basic";
#import "Compiler";
#import "Thread";

Unused :: struct {
    x: float;
}

listed :: () -> bool {
    for get_type_table() {
        if it.type == .STRUCT && (cast(*Type_Info_Struct) it).name == "Unused" return true;
    }

    return false;
}

found: bool;

look :: (thread: *Thread) -> s64 {
    found = listed();
    return 0;
}

#run {
    print("start\n");
    print("% %\n", listed(), get_runtime_info().type_table.count > 0);
}

#run {
    thread: Thread;
    assert(thread_init(*thread, look));
    thread_start(*thread);
    while !thread_is_done(*thread) sleep_milliseconds(1);
    thread_deinit(*thread);
    print("%\n", found);
}

main :: () {}
"#,
    );

    assert_eq!(printed, "start\ntrue true\ntrue\n");
    assert!(passes > 0);
}

/// Making the context expands the modules loaded so far, and one of them runs code that needs the
/// context itself. A module of the library waits with that until it has to, so the first run finds
/// it undone.
#[test]
fn the_context_is_listed_once() {
    let temp = test_support::TempDir::new("context-once");
    let dir = fs::canonicalize(temp.path()).unwrap();
    let library = super::cache_edits::library(&dir);
    let write = |path: &str, text: &str| {
        let path = dir.join(path);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };

    let modules = library.strip_prefix(&dir).unwrap().to_str().unwrap();

    write(
        &format!("{modules}/Outer/module.jai"),
        "Inner :: #import \"Inner\";\nouter :: () -> int { return Inner.one(); }\n",
    );
    write(
        &format!("{modules}/Inner/module.jai"),
        r#"
#import "Basic";
one :: () -> int { return 1; }
#insert #run written("two");
written :: (name: string) -> string { return tprint("% :: () -> int { return 2; }", name); }
"#,
    );
    write(
        "main.jai",
        r#"
#import "Basic";
#import "Compiler";
#import "Outer";

is_one :: () -> bool { return outer() == 1; }

#if #run is_one() { ONE :: true; }

#run {
    found := 0;
    for get_type_table() {
        if it.type == .STRUCT && (cast(*Type_Info_Struct) it).name == "Context" found += 1;
    }
    print("%\n", found);
}

main :: () {}
"#,
    );

    let output = test_support::jaic!()
        .args(["-check", "-no_color", "main.jai"])
        .env("JAIC_STDLIB", &library)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
}

/// The table is in the order of the declarations, as the one of the finished program is, and not
/// in the order the types were first used.
#[test]
fn the_table_is_in_the_order_of_the_declarations() {
    let (_, printed) = table_passes(
        "order",
        r#"
#import "Basic";
#import "Compiler";

use :: (second: Second, first: First) {}

First :: struct { x: u8; }
Second :: struct { x: u8; }

#run {
    use(.{}, .{});

    for get_type_table() if it.type == .STRUCT {
        name := (cast(*Type_Info_Struct) it).name;
        if name == "First" || name == "Second" print("% ", name);
    }
}

main :: () {}
"#,
    );

    assert_eq!(printed, "First Second ");
}

/// A table made again after new types appeared has them between the types it had, and a struct
/// that no table could describe is in the first one after the type of its member is declared.
#[test]
fn a_table_made_again_puts_new_types_where_they_are_declared() {
    let (passes, printed) = table_passes(
        "again",
        r#"
#import "Basic";
#import "Compiler";

First  :: struct (N: int) { x: [N] u8; }
Second :: struct { late: Late; }
Third  :: struct (N: int) { x: [N] u8; }
Fourth :: struct { x: u8; }

show :: () {
    for get_type_table() if it.type == .STRUCT {
        name := (cast(*Type_Info_Struct) it).name;
        if begins_with(name, "First") || begins_with(name, "Third") print("% ", name);
        if name == "Second" || name == "Fourth" || name == "Late" print("% ", name);
    }

    print("\n");
}

begins_with :: (text: string, start: string) -> bool {
    return text.count >= start.count && string.{start.count, text.data} == start;
}

#run show();
third: Third(1);
#run { show(); #assert(size_of(type_of(third)) == 1); }
first: First(2);
#run { show(); #assert(size_of(type_of(first)) == 2); }
#run add_build_string("Late :: struct { x: u8; }");
#run { show(); #assert(size_of(Second) == 1); show(); }

main :: () {}
"#,
    );
    let tables: Vec<&str> = printed.lines().map(str::trim_end).collect();

    assert!(passes >= 3, "{passes} passes, {printed}");
    assert_eq!(
        tables,
        [
            "Fourth",
            "Third Fourth",
            "First Third Fourth",
            "First Second Third Fourth Late",
            "First Second Third Fourth Late",
        ]
    );
}
