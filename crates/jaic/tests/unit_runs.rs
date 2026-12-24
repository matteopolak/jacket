//! What one compile-time run leaves to the next, with a unit cache and without one.
//! Ours: answers and bodies from the cache give what running and checking them gives.
use std::sync::Arc;

use jaic::sema::unit_cache::UnitCache;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

use crate::unit_bodies::{compile_entry, mini_library};

/// Compiles `program` with no cache, then twice with one, and requires the same code each time.
fn runs_give_the_same_with_and_without_a_cache(name: &str, program: &str) {
    let dir = test_support::TempDir::new(name);
    let entry = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");

    std::fs::write(&entry, program).unwrap();

    let (plain, _) = compile_entry(None, &entry, &stdlib, 1, false);
    let cache = Arc::new(UnitCache::default());

    for pass in ["cold", "warm"] {
        let (cached, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);

        assert_eq!(cached, plain, "{name}: {pass}");
    }
}

#[test]
fn a_run_that_changes_a_variable_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-variable",
        "#import \"Basic\";\n\
         counter := 0;\n\
         bump :: () -> int { counter += 1; return counter; }\n\
         read :: () -> int { return counter; }\n\
         main :: () {\n\
             a := #run read(); b := #run bump(); c := #run bump();\n\
             d := #run bump(); e := #run read();\n\
             print(\"% % % % %\\n\", a, b, c, d, e);\n\
         }\n",
    );
}

#[test]
fn a_run_that_changes_the_context_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-context",
        "#import \"Basic\";\n\
         #import \"Random\";\n\
         #add_context depth := 0;\n\
         push :: () -> int { context.depth += 1; return context.depth; }\n\
         main :: () {\n\
             a := #run push(); b := #run push(); c := #run push();\n\
             d := #run random_get(); e := #run random_get(); f := #run random_get();\n\
             print(\"% % % % % %\\n\", a, b, c, d, e, f);\n\
         }\n",
    );
}

#[test]
fn a_run_that_changes_an_array_literal_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-literal",
        "#import \"Basic\";\n\
         names :: () -> [] int { return .[1, 2]; }\n\
         add :: () -> int { n := names(); n[0] += 1; return n[0]; }\n\
         read :: () -> int { return names()[0]; }\n\
         main :: () {\n\
             a := #run add(); b := #run add(); c := #run read();\n\
             print(\"% % %\\n\", a, b, c);\n\
         }\n",
    );
}

#[test]
fn a_run_that_asks_how_full_temporary_storage_is_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary",
        "#import \"Basic\";\n\
         used :: () -> int { return context.temporary_storage.total_bytes_occupied; }\n\
         marked :: () -> int { return get_temporary_storage_mark().total_bytes_occupied; }\n\
         fill :: () -> int { talloc(100); return 1; }\n\
         main :: () {\n\
             a := #run used(); b := #run marked(); c := #run fill();\n\
             d := #run used(); e := #run marked();\n\
             print(\"% % % % %\\n\", a, b, c, d, e);\n\
         }\n",
    );
}

#[test]
fn a_run_that_uses_an_allocation_an_earlier_one_left_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-allocation",
        "#import \"Basic\";\n\
         #no_reset kept: *int;\n\
         leave :: () -> int { kept = New(int); return 1; }\n\
         bump :: () -> int { kept.* += 1; return kept.*; }\n\
         scratch :: () -> int { kept = New(int,, temp); return 2; }\n\
         main :: () {\n\
             a := #run leave(); b := #run bump(); c := #run bump();\n\
             d := #run scratch(); e := #run bump(); f := #run bump();\n\
             print(\"% % % % % %\\n\", a, b, c, d, e, f);\n\
         }\n",
    );
}

#[test]
fn a_run_that_reads_the_default_allocators_variables_is_run_each_time() {
    runs_give_the_same_with_and_without_a_cache(
        "unit-bodies-allocator",
        "#import \"Basic\";\n\
         Heap :: #import \"Default_Allocator\";\n\
         waiting :: () -> bool { return Heap.allocator_default_heap == null; }\n\
         started :: () -> bool { return Heap.allocator_default_heap != null; }\n\
         leave :: () -> int { New(int); return 1; }\n\
         main :: () {\n\
             a := #run waiting(); b := #run started(); c := #run leave(); d := #run started();\n\
             print(\"% % % %\\n\", a, b, c, d);\n\
         }\n",
    );
}

#[cfg(unix)]
#[test]
fn no_run_is_kept_once_one_has_started_a_thread() {
    // The thread is over and changed nothing, but one still going could write at any time.
    let before = "#import \"Basic\";\n\
        libc :: #system_library \"libc\";\n\
        pthread_create :: (thread: *u64, attributes: *void, entry: *void, data: *void) -> s32 #foreign libc;\n\
        pthread_join :: (thread: u64, result: **void) -> s32 #foreign libc;\n\
        work :: (data: *void) -> *void #c_call { return null; }\n\
        start :: () -> int {\n\
            thread: u64;\n\
            pthread_create(*thread, null, cast(*void) work, null);\n\
            return pthread_join(thread, null);\n\
        }\n\
        seven :: () -> int { return 7; }\n\
        one :: () -> int { return 1; }\n\
        main :: () { a := #run one(); b := #run seven(); c := #run start(); }\n";
    let after = before.replace(
        "b := #run seven(); c := #run start();",
        "c := #run start(); b := #run seven();",
    );
    let kept = |program: &str| {
        let dir = test_support::TempDir::new("unit-bodies-thread");
        let entry = dir.join("program.jai");
        let stdlib = test_support::repo::root().join("stdlib");
        let cache = Arc::new(UnitCache::default());

        std::fs::write(&entry, program).unwrap();
        compile_entry(Some(&cache), &entry, &stdlib, 1, false);
        compile_entry(Some(&cache), &entry, &stdlib, 1, false)
            .1
            .run_hit
    };

    assert_eq!(kept(before), kept(&after) + 1);
}

#[test]
fn a_body_kept_with_the_answer_of_a_run_is_lowered_again_where_a_variable_has_changed() {
    let dir = test_support::TempDir::new("unit-bodies-changed-body");
    let entry = dir.join("program.jai");
    let stdlib = mini_library(
        &dir,
        "level := 1;\n\
         raise :: () -> int { level += 1; return level; }\n\
         read :: () -> int { return level; }\n\
         scaled :: () -> int { return #run read(); }\n",
    );
    let cache = Arc::new(UnitCache::default());
    // The first program keeps the body; the second changes the variable before it needs it.
    let programs = [
        "#import \"Mini\";\nmain :: () { a := scaled(); }\n",
        "#import \"Mini\";\nmain :: () { a := #run raise(); b := scaled(); }\n",
    ];

    for program in programs {
        std::fs::write(&entry, program).unwrap();

        let (plain, _) = compile_entry(None, &entry, &stdlib, 1, false);
        let (cached, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);

        assert_eq!(cached, plain, "{program}");
    }

    assert!(!cache.refused_bodies().iter().any(|name| name == "scaled"));
}

#[test]
fn a_run_that_only_reads_an_array_literal_is_kept() {
    let dir = test_support::TempDir::new("unit-bodies-literal-read");
    let entry = dir.join("program.jai");
    let stdlib = mini_library(
        &dir,
        "names :: () -> [] int { return .[1, 2]; }\n\
         first :: () -> int { return names()[0]; }\n\
         total :: () -> int { t := 0; for names() t += it; return t; }\n",
    );
    let cache = Arc::new(UnitCache::default());
    // The first run makes the literal, the second finds it made. The second program asks for
    // both again.
    let mut uses = Vec::new();

    for extra in ["", "c := 1;"] {
        let program = format!(
            "#import \"Mini\";\nmain :: () {{ a := #run first(); b := #run total(); {extra} }}\n"
        );

        std::fs::write(&entry, program).unwrap();

        let (plain, _) = compile_entry(None, &entry, &stdlib, 1, false);
        let (cached, used) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);

        assert_eq!(cached, plain);
        uses.push(used);
    }

    assert_eq!(uses[1].run_hit, uses[0].run_miss, "{uses:?}");
}

/// Compiles each of `programs` with no cache and then with one that all of them share, requires
/// the same code each time, and gives what the cache was used for.
fn programs_give_the_same_with_and_without_a_cache(
    name: &str,
    library: &str,
    programs: &[&str],
) -> Vec<jaic::sema::unit_cache::UnitUses> {
    let dir = test_support::TempDir::new(name);
    let entry = dir.join("program.jai");
    let stdlib = mini_library(&dir, library);
    let cache = Arc::new(UnitCache::default());

    // `Basic` and what it imports: nothing is kept of a library that imports from outside it.
    for module in [
        "Basic",
        "Default_Allocator",
        "Hash",
        "Hash_Table",
        "Pool",
        "Runtime_Support",
        "Runtime_Support_Crash_Handler",
        "internal",
    ] {
        copy_folder(
            &test_support::repo::root().join("stdlib").join(module),
            &stdlib.join(module),
        );
    }

    programs
        .iter()
        .map(|program| {
            std::fs::write(&entry, format!("#import \"Mini\";\n{program}")).unwrap();

            let (plain, _) = compile_entry(None, &entry, &stdlib, 1, false);
            let (cached, uses) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);

            assert_eq!(cached, plain, "{name}: {program}");
            uses
        })
        .collect()
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();

    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());

        if path.is_dir() {
            copy_folder(&path, &to);
        } else {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

/// A library whose procedures allocate temporary storage or ask how much of it is used.
const TEMPORARY_LIBRARY: &str = "#import \"Basic\";\n\
    level := 1;\n\
    raise :: () -> int { level += 1; return level; }\n\
    lower :: () -> int { level -= 1; return level; }\n\
    read_level :: () -> int { return level; }\n\
    used :: () -> int { return context.temporary_storage.total_bytes_occupied; }\n\
    marked :: () -> int { return get_temporary_storage_mark().total_bytes_occupied; }\n\
    page :: () -> int { return get_temporary_storage_mark().current_page_bytes_occupied; }\n\
    most :: () -> int { return context.temporary_storage.high_water_mark; }\n\
    pages :: () -> bool { return get_temporary_storage_mark().top_overflow_page != null; }\n\
    copied :: () -> int { c := context; return c.temporary_storage.total_bytes_occupied; }\n\
    pointed :: () -> int { c := *context; return c.temporary_storage.total_bytes_occupied; }\n\
    named :: () -> int { using context; using temporary_storage; return total_bytes_occupied; }\n\
    fill :: (n: int) -> int { talloc(n); return n; }\n\
    rewound :: (n: int) -> int { auto_release_temp(); talloc(n); return n; }\n\
    grown :: () -> int { a: [..] int; a.allocator = temp; for 1..40 array_add(*a, it); return a.count; }\n\
    TEXT_SIZE :: #run fill(24);\n\
    LEVEL :: #run read_level();\n\
    text_size :: () -> int { return TEXT_SIZE; }\n\
    level_now :: () -> int { return LEVEL; }\n\
    scratch :: () -> int { return #run fill(40); }\n\
    picked :: (x: $T) -> int #modify { talloc(56); return true; } { return size_of(T); }\n\
    picks :: () -> int { return picked(1); }\n";

/// Every way of asking, after `code`.
fn asks(code: &str) -> String {
    format!(
        "main :: () {{ {code} u := #run used(); m := #run marked(); p := #run page(); \
         h := #run most(); o := #run pages(); c := #run copied(); d := #run pointed(); \
         n := #run named(); }}\n"
    )
}

#[test]
fn an_answered_run_leaves_temporary_storage_as_running_it_does() {
    let program = asks("a := #run fill(100); b := #run grown(); c1 := #run fill(3);");
    let uses = programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-hit",
        TEMPORARY_LIBRARY,
        &[&program, &program],
    );

    // The eight that ask are answered too: each has storage of its own.
    assert_eq!(uses[1].run_hit, 11, "{uses:?}");
}

#[test]
fn asking_how_full_temporary_storage_is_gives_the_same_from_the_cache() {
    let (before, after) = (asks(""), asks("a := #run fill(100);"));

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-asked",
        TEMPORARY_LIBRARY,
        &[&before, &after, &before],
    );
}

#[test]
fn a_run_that_rewinds_temporary_storage_gives_the_same_from_the_cache() {
    let program = asks("a := #run fill(8); b := #run rewound(64);");

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-rewound",
        TEMPORARY_LIBRARY,
        &[&program, &program],
    );
}

#[test]
fn a_run_whose_temporary_storage_does_not_fit_gives_the_same_from_the_cache() {
    let programs = [
        asks("a := #run fill(600000);"),
        asks("a := #run fill(600008);"),
        asks("a := #run fill(600000); b := #run fill(600008);"),
        asks("a := #run fill(600000); b := #run fill(600008); d1 := #run fill(600000);"),
        asks("a := #run fill(2000000);"),
        asks("a := #run fill(2000000);"),
    ];
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-full",
        TEMPORARY_LIBRARY,
        &programs,
    );
}

#[test]
fn an_answered_modify_leaves_temporary_storage_as_running_it_does() {
    let program = asks("a := picked(1); b := picked(2.0);");
    let other = asks("a := picked(1); b := picked(2.0); c1 := 1;");
    let uses = programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-modify",
        TEMPORARY_LIBRARY,
        &[&program, &other],
    );

    assert!(uses[1].modify_hit > 0, "{uses:?}");
}

#[test]
fn a_kept_body_leaves_temporary_storage_as_checking_it_does() {
    let programs = [
        "main :: () { a := #run scratch(); b := #run picks(); u := #run used(); }\n",
        "main :: () { b := #run picks(); a := #run scratch(); u := #run used(); }\n",
        "main :: () { a := #run scratch(); u := #run used(); b := #run picks(); v := #run used(); }\n",
    ];

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-body",
        TEMPORARY_LIBRARY,
        &[programs[0], programs[0], programs[1], programs[2]],
    );
}

#[test]
fn a_computed_constant_leaves_temporary_storage_as_computing_it_does() {
    let programs = [
        asks("a := #run text_size();"),
        asks("a := TEXT_SIZE;"),
        asks("a := TEXT_SIZE; b := #run text_size();"),
        asks("a := #run text_size(); b := #run scratch();"),
    ];
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    let twice: Vec<&str> = programs.iter().chain(&programs).copied().collect();

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-constant",
        TEMPORARY_LIBRARY,
        &twice,
    );
}

#[test]
fn a_computed_constant_is_computed_again_where_a_variable_has_changed() {
    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-changed-constant",
        TEMPORARY_LIBRARY,
        &[
            "main :: () { a := LEVEL; b := #run level_now(); }\n",
            "main :: () { a := #run raise(); b := LEVEL; c := #run level_now(); }\n",
            "main :: () { a := #run raise(); c := #run level_now(); }\n",
            "main :: () { a := LEVEL; b := #run level_now(); }\n",
        ],
    );
}

#[test]
fn each_run_starts_with_empty_temporary_storage_and_leaves_what_it_wrote() {
    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-temporary-own",
        TEMPORARY_LIBRARY,
        &["#import \"Basic\";\n\
           #no_reset kept: [3] string;\n\
           keep :: (at: int, n: int) -> int {\n\
               s := talloc_string(n);\n\
               memset(s.data, xx (#char \"a\" + at), n);\n\
               kept[at] = s;\n\
               return used();\n\
           }\n\
           whole :: (at: int, n: int) -> bool {\n\
               for 0..n-1 if kept[at][it] != #char \"a\" + at return false;\n\
               return kept[at].count == n;\n\
           }\n\
           INNER :: #run fill(48) + used();\n\
           around :: () -> int { talloc(16); inner := #run fill(8) + used(); return used() * 1000 + inner + INNER; }\n\
           #run fill(500);\n\
           #assert(#run used() == 0);\n\
           #assert(#run keep(0, 24) == 32);\n\
           #assert(#run keep(1, 1000000) == 1000000);\n\
           #assert(#run keep(2, 3000000) >= 3000000);\n\
           #assert(#run used() == 0 && !#run pages());\n\
           #assert(#run whole(0, 24) && whole(1, 1000000) && whole(2, 3000000));\n\
           #assert(#run around() == 16 * 1000 + 24 + 96);\n\
           #assert(#run used() == 0);\n\
           main :: () { a := #run most(); }\n"],
    );
}

#[test]
fn a_constant_computed_while_a_variable_was_changed_keeps_its_value() {
    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-changed-back",
        TEMPORARY_LIBRARY,
        &[
            "main :: () { a := LEVEL; b := #run level_now(); c := level_now(); }\n",
            "main :: () { a := #run raise(); b := LEVEL; c := #run lower(); d := level_now(); e := #run level_now(); }\n",
            "main :: () { a := LEVEL; b := #run level_now(); c := level_now(); }\n",
        ],
    );
}

#[test]
fn a_run_inside_another_has_the_context_the_outermost_one_started_with() {
    // `f` is called through a value, so its body is checked when the run gets there.
    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-nested-context",
        "#import \"Basic\";\n\
         #add_context depth := 1;\n\
         deep :: () -> int { return context.depth; }\n\
         DEEP :: #run deep();\n\
         deep_now :: () -> int { return DEEP; }\n",
        &[
            "main :: () { a := deep_now(); b := DEEP; }\n",
            "with :: (f: () -> int) -> int {\n\
                 context.depth = 9;\n\
                 r := f() * 100 + context.depth;\n\
                 context.depth = 1;\n\
                 return r;\n\
             }\n\
             constant :: () -> int { return DEEP; }\n\
             body :: () -> int { return #run deep(); }\n\
             sets :: () -> int { return #run set(50); }\n\
             set :: (n: int) -> int { context.depth = n; return n; }\n\
             written :: () #expand { `result = #insert #run text(); }\n\
             text :: () -> string { return ifx deep() == 1 then \"11\" else \"99\"; }\n\
             macro :: () -> int { result: int; written(); return result; }\n\
             #assert(#run with(constant) == 109);\n\
             #assert(#run with(body) == 109);\n\
             #assert(#run with(macro) == 1109);\n\
             #assert(#run with(sets) == 5009);\n\
             main :: () { a := #run with(constant); b := deep_now(); }\n",
            "main :: () { a := deep_now(); b := DEEP; }\n",
        ],
    );
}

/// The language server keeps a library unit after its compile is finished, and a finished compile
/// has dropped what its globals start with. A constant of the unit that needs a run then is left
/// for the compiles that follow.
#[test]
fn a_unit_with_a_run_is_kept_by_a_finished_compile() {
    let dir = test_support::TempDir::new("unit-runs-finished");
    let entry = dir.join("program.jai");
    let stdlib = mini_library(
        &dir,
        "Boxed :: struct (T: Type) #modify { if T == s32 T = s64; return true; } { item: T; }\n\
         first :: () -> s64 { return size_of(Boxed(s32)); }\n\
         LATER :: size_of(Boxed(u8));\n",
    );

    std::fs::write(
        &entry,
        "#import \"Basic\";\n#import \"Mini\";\n\
         SIZE :: #run first();\nmain :: () { print(\"%\\n\", SIZE); }\n",
    )
    .unwrap();

    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone(), test_support::repo::root().join("stdlib")];
    options.set_stdlib(&NativeFs, &stdlib);
    options.unit_cache = Some(Arc::new(UnitCache::default()));
    options.library_state = Some(1);

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .begin_sources(&[ProgramSource::File(entry.clone())])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");
    compiler.release_lowered_code();
    compiler.fill_unit_cache(&[]);
}

/// The constants of a struct run while its type information is written, before they are listed
/// in it.
#[test]
fn a_modify_that_read_unfinished_type_information_is_not_kept() {
    let program = "main :: () { info := cast(*Type_Info_Struct) type_info(Boxed(u8)); \
                   m := info.members.count; AFTER :: #run listed(Boxed(u8)); n := AFTER; }\n";

    programs_give_the_same_with_and_without_a_cache(
        "unit-bodies-unfinished-info",
        "Boxed :: struct(T: Type) { x: T; N :: #run listed(Boxed(T)); }\n\
         listed :: ($V: Type, $n: int = 0) -> int #modify { \
             n = (cast(*Type_Info_Struct) V).members.count; return true; } { return n; }\n",
        &[program, program],
    );
}
