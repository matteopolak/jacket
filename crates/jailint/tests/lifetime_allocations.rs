//! The lifetime rules' sweeps and witnesses reuse their tables instead of allocating per block and
//! per candidate. Allocations are counted, not timed, so the bound holds on any machine. It
//! installs a counting allocator for the whole process, so it is the only test in its binary.
//!
//! Ours: bounds the allocations the lifetime rules request on one program.
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

#[global_allocator]
static ALLOCATOR: jaic::memory_limit::CountingAllocator =
    jaic::memory_limit::CountingAllocator(std::alloc::System);

/// A procedure of `blocks` scopes that each allocate and defer a free, branch on state shared by
/// all of them and read what they allocated, then a second procedure with a double free and a
/// use after a free, so that the witness search runs too.
fn program(blocks: usize) -> String {
    let mut text = String::from(
        "#import \"Basic\";\n\
         State :: struct { items: [..] int; name: string; count: int; flag: bool; }\n\
         touch :: (s: *State, k: int) -> bool {\n\
         \x20   if k < 0 return false;\n\
         \x20   s.count += k;\n\
         \x20   return true;\n\
         }\n\
         big_check :: () {\n\
         \x20   s: State;\n\
         \x20   defer { array_free(s.items); free(s.name); }\n",
    );

    for i in 0..blocks {
        text.push_str(&format!(
            "    {{\n\
             \x20       tmp := copy_string(\"item\");\n\
             \x20       defer free(tmp);\n\
             \x20       if s.flag && s.count > {i} {{ s.count -= 1; }}\n\
             \x20       if s.flag && touch(*s, {i}) && tmp.count == 4 {{ s.flag = false; }}\n\
             \x20   }}\n"
        ));
    }

    text.push_str("}\n");
    // Tests of the same parameters again and again: a path for each combination of answers.
    text.push_str(
        "correlated :: (a: bool, b: bool, c: bool, d: bool, e: bool) -> int {\n\
         \x20   n := 0;\n\
         \x20   tmp := copy_string(\"item\");\n\
         \x20   defer free(tmp);\n",
    );

    for _ in 0..4 {
        for flag in ["a", "b", "c", "d", "e"] {
            text.push_str(&format!("    if {flag} {{ n += tmp.count; }}\n"));
        }
    }

    text.push_str("    return n;\n}\n");
    text.push_str(
        "twice :: () {\n\
         \x20   a := copy_string(\"x\");\n\
         \x20   free(a);\n\
         \x20   free(a);\n\
         }\n\
         Node :: struct { value: int; }\n\
         stale :: () -> int {\n\
         \x20   n := New(Node);\n\
         \x20   free(n);\n\
         \x20   return n.value;\n\
         }\n\
         main :: () { big_check(); correlated(true, false, true, false, true); twice(); stale(); }\n",
    );
    text
}

/// The lifetime rules' findings on `source`, and the allocations they requested.
fn lint(source: &str) -> (Vec<String>, u64) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    c.begin_sources(&[ProgramSource::String(source.into())])
        .unwrap();
    c.finish_program().unwrap();
    let _ = c.ide_check_all();
    let file = c
        .src
        .files
        .iter()
        .map(|f| f.id)
        .find(|&id| c.src.sources.get(id).text.as_ref() == source)
        .expect("the program's own file");
    let configs = jailint::config::Configs::new(&jailint::config::Config::default());
    let summaries = jailint::ProgramSummaries::new();

    jaic::memory_limit::count_allocations(true);
    let before = jailint::lifetime_allocations();
    let found = jailint::lint_files(
        &mut c,
        jailint::Pass::new(&summaries, true),
        &[file],
        &configs,
    );
    let spent = jailint::lifetime_allocations() - before;

    jaic::memory_limit::count_allocations(false);

    let mut rules: Vec<_> = found
        .iter()
        .filter(|l| matches!(l.rule, "double_free" | "use_after_free"))
        .map(|l| format!("{} {}", l.rule, l.message))
        .collect();

    rules.sort();
    (rules, spent)
}

#[test]
fn the_lifetime_rules_allocate_a_bounded_amount() {
    let (found, small) = lint(&program(40));

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|f| f.starts_with("double_free")));
    assert!(found.iter().any(|f| f.starts_with("use_after_free")));

    let (_, large) = lint(&program(160));

    // Measured when the tables were reused: about 56,600 for 40 scopes. Allocating a state per
    // block and a table per candidate cost a quarter more.
    assert!(small <= 60_000, "{small} allocations for 40 scopes");
    // Four times the scopes cost a little over twice the allocations (the rest of the program is
    // fixed); a sweep that grew with the square of the procedure would cost far more.
    assert!(large < small * 3, "{small} for 40 scopes, {large} for 160");
}
