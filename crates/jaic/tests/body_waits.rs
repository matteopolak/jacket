//! A body that fails waits for what it missed; it is not lowered again because some other body
//! was lowered.
//! Ours: when jaic retries a body that failed to lower.
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::interp::{SandboxHost, SharedHost};
use jaic::ir::{Callee, Inst};
use jaic::sema::{Compiler, DeadCode, NativeFs, Options, ProgramSource, VirtualFs};
use jaic::shared::Shared;
use jaic::target::TargetOs;

/// How many times bodies were lowered for `source`, and the first error it gave.
fn attempts(source: &str) -> (u64, Option<String>) {
    attempts_for(Options::host().os, source)
}

fn attempts_for(os: TargetOs, source: &str) -> (u64, Option<String>) {
    let (count, _, error) = measure_for(os, source);

    (count, error)
}

/// How many times bodies were lowered, how many procedures the program ended with (not those
/// discarded), and the first error.
fn measure(source: &str) -> (u64, usize, Option<String>) {
    measure_for(Options::host().os, source)
}

fn measure_for(os: TargetOs, source: &str) -> (u64, usize, Option<String>) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    options.os = os;

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let result = compiler.compile_sources(&[ProgramSource::String(source.into())]);

    (
        compiler.pr.body_attempts,
        compiler.pr.ids().count(),
        result.err().map(|e| e.render(&compiler.src.sources)),
    )
}

#[test]
fn a_body_with_an_error_is_lowered_once() {
    // Windows' modules finish expanding pending items while `other` is lowered, which declares
    // nothing `broken` could be waiting for.
    for os in [Options::host().os, TargetOs::Windows] {
        let program = |expr: &str| {
            format!(
                "broken :: () {{ x := {expr}; }}\n\
                 other :: () {{ y := 1; }}\n\
                 main :: () {{ broken(); other(); }}"
            )
        };
        let (fixed, none) = attempts_for(os, &program("2"));
        let (failing, error) = attempts_for(os, &program("nothing_declares_this"));

        assert!(none.is_none());
        assert!(error.expect("an error").contains("nothing_declares_this"));
        // The error is final: `broken` is not tried again because `other` was lowered.
        assert_eq!(failing, fixed, "{os:?}");
    }
}

/// What the bodies of a `chain` hold besides the names they need.
#[derive(Clone, Copy, PartialEq)]
enum Extra {
    Nothing,
    /// Procedures and a lambda of their own.
    Nested,
    /// A struct declared in the body and a generic procedure called with it.
    Local,
}

/// A program whose bodies form a chain: `provide_i` needs `late_{i-1}`, which `provide_{i-1}`
/// declares into the file (when `dynamic`; else the file declares them all). The bodies are
/// reached from the last to the first, so each is tried before the one it needs.
fn chain(count: usize, dynamic: bool, called: bool, extra: Extra) -> String {
    let mut text =
        String::from("anchor :: 0;\ngeneric_size :: ($T: Type) -> s64 { return size_of(T); }\n");

    for i in 0..count {
        let mut need = if i == 0 {
            String::new()
        } else {
            format!("y_{i} := late_{}; ", i - 1)
        };

        if extra == Extra::Nested {
            need += &format!("inner_{i} :: () {{ z := {i}; }} inner_{i}(); f_{i} := () => {i}; ");
        }

        if extra == Extra::Local {
            // A type declared in a body is made again by each attempt at it, and so is each generic instance of it,
            // also by an attempt that fails afterwards.
            need = format!("Local_{i} :: struct {{ a: s64; }} n_{i} := generic_size(Local_{i}); ")
                + &need;
        }

        if dynamic {
            text += &format!(
                "declare_{i} :: () #expand {{ #insert,scope(#scope_ident(anchor)) #code late_{i} :: {i}; }}\n\
                 provide_{i} :: () {{ {need}declare_{i}(); }}\n"
            );
        } else {
            text += &format!(
                "late_{i} :: {i};\ndeclare_{i} :: () #expand {{ }}\nprovide_{i} :: () {{ {need}declare_{i}(); }}\n"
            );
        }
    }

    text += "main :: () {\n";

    for i in 0..count {
        if called {
            text += &format!("    provide_{i}();\n");
        }
    }

    text + "}\n"
}

#[test]
fn a_chain_of_waiting_bodies_is_lowered_again_once_each() {
    // Called from `main`, and only declared (the program's own bodies are lowered whether or
    // not they are reached).
    for (count, called) in [(1, true), (6, true), (12, true), (6, false), (12, false)] {
        let (fixed, none) = attempts(&chain(count, false, called, Extra::Nothing));
        let (waiting, error) = attempts(&chain(count, true, called, Extra::Nothing));

        assert!(none.is_none(), "{none:?}");
        assert!(error.is_none(), "{error:?}");
        // Each body that ran before its name existed is lowered once more when the name is
        // declared, and no body is lowered again because some other body was.
        assert!(
            waiting <= fixed + count as u64,
            "{count} called {called}: {waiting} attempts against {fixed}"
        );
    }
}

#[test]
fn a_retried_body_leaves_one_copy_of_its_nested_procedures() {
    for count in [1, 6] {
        let (_, fixed, none) = measure(&chain(count, false, true, Extra::Nested));
        let (_, waiting, error) = measure(&chain(count, true, true, Extra::Nested));

        assert!(none.is_none(), "{none:?}");
        assert!(error.is_none(), "{error:?}");
        assert_eq!(
            waiting, fixed,
            "{count}: procedures after waiting and retrying"
        );
    }
}

/// How many times bodies were lowered when `source` is checked as an editor does, every body
/// included, and whether the check stopped. It is told to stop after `polls` questions, so a
/// check that never settles ends instead of running on.
fn ide_attempts(source: &str, polls: u64) -> (u64, bool) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let host = Shared::new(SandboxHost::default());

    host.borrow_mut().stop_after_polls(polls);
    c.ct.interp.set_host(Box::new(SharedHost(host.clone())));
    c.ed.record(IdeFacts::new(vec![IdeRoot::Virtual]));
    let _ = c.begin_sources(&[ProgramSource::String(source.to_owned())]);
    let _ = c.finish_program();
    let stopped = c
        .ide_check_all()
        .iter()
        .any(|e| e.message.contains("checking stopped"));

    (c.pr.body_attempts, stopped)
}

#[test]
fn failed_bodies_that_name_a_struct_instance_do_not_wake_each_other() {
    // Each body names an instance of `Box` and, when `failing`, fails for want of a name nothing
    // declares. Naming the instance binds its parameters in a scope of their own, made for that
    // one use: no other body can be waiting for that, so no body is tried again for it (which
    // went on without end, each body waking the others).
    let program = |count: usize, failing: bool| {
        let value = if failing {
            "missing_name"
        } else {
            "1"
        };
        let mut text = String::from("Box :: struct (T: Type, N: int) { items: [N] T; }\n");

        for i in 0..count {
            text += &format!("user_{i} :: () {{ b: Box(int, {i}); x := {value}; }}\n");
        }

        text + "main :: () {}\n"
    };
    // Ten times the questions the check asks, so only a check that does not settle stops.
    let polls = 200_000;

    for count in [2, 8] {
        let (fixed, _) = ide_attempts(&program(count, false), polls);
        let (failing, stopped) = ide_attempts(&program(count, true), polls);

        assert!(
            failing <= fixed + count as u64,
            "{count} failing bodies: {failing} attempts against {fixed}"
        );
        assert!(!stopped, "{count} failing bodies: the check stopped");
    }
}

/// How many instances `generic_size` has once `source` is compiled.
fn generic_instances(source: &str) -> usize {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .expect("the program compiles");

    let generic = compiler
        .pr
        .ids()
        .find(|&id| compiler.proc(id).name.as_str() == "generic_size")
        .expect("generic_size");

    compiler.proc(generic).instances.len()
}

#[test]
fn a_retried_body_does_not_leave_an_instance_for_each_attempt_at_its_local_type() {
    for count in [1, 6] {
        let fixed = generic_instances(&chain(count, false, true, Extra::Local));
        let waiting = generic_instances(&chain(count, true, true, Extra::Local));

        // The attempt that waited made its own local type and an instance for it; neither outlives the attempt.
        assert_eq!(
            waiting, fixed,
            "{count}: instances of a generic procedure after waiting and retrying"
        );
    }
}

/// Compiles `main`, whose first attempt runs `fill` and then misses a name that a later body declares,
/// and lists the uses of a procedure without a body.
fn uses_without_a_body(fill: &str) -> Vec<String> {
    let program = |declared: &str, inserted: &str| {
        format!(
            "anchor :: 0;\n{declared}\n\
             waits :: () {{ N :: #run fill(); n := N + fill(); y := late; }}\n\
             provide :: () {{ declare(); }}\n\
             declare :: () #expand {{ #insert,scope(#scope_ident(anchor)) #code {inserted} }}\n\
             fill :: (off := false) -> int {{ {fill} }}\n\
             bump :: (off: bool) #expand {{ Inner :: struct {{ count: int; }} i: Inner; if off grow(*i); }}\n\
             grow :: (h: *$H) {{ h.count += 1; }}\n\
             Holder :: struct (T: Type) {{ count: T; }}\n\
             main :: () {{ waits(); provide(); }}"
        )
    };
    let compile = |source: String| {
        let mut compiler = test_support::compiler::bare_compiler();

        compiler
            .compile_sources(&[ProgramSource::String(source)])
            .expect("the program compiles");
        compiler
    };
    let compiler = compile(program("", "late :: 1;"));
    let at_once = compile(program("late :: 1;", "unused :: 1;"));

    let funcs = &compiler.out.program.funcs;
    let mut missing = Vec::new();

    for func in funcs.iter().flatten() {
        for inst in func.blocks.iter().flat_map(|block| &block.insts) {
            let used = match inst {
                Inst::Call(call) => match call.callee {
                    Callee::Func(callee) => callee,
                    _ => continue,
                },
                Inst::FuncAddr {
                    func, ..
                } => *func,
                _ => continue,
            };

            if funcs[used.0 as usize].is_none() {
                missing.push(format!("{} uses {used:?}", func.name));
            }
        }
    }

    // Every body is compiled as often as when nothing waits, and the one that waited once more.
    assert!(
        !missing.is_empty() || compiler.pr.body_attempts > at_once.pr.body_attempts,
        "no attempt failed"
    );

    missing
}

/// Whatever a failed attempt compiled on the way and finished stays whole. The run does not reach the
/// calls, so their procedures are still to be compiled when the attempt fails.
#[test]
fn a_body_finished_during_a_failed_attempt_keeps_the_procedures_it_uses() {
    let mut broken = Vec::new();

    for fill in [
        // Generic, for an instance of a struct of the file that nothing used before the attempt.
        "h: Holder(int); if off grow(*h); return h.count;",
        // Generic, for a type of the finished body itself, and of a macro it expands.
        "Own :: struct { count: int; } o: Own; if off grow(*o); return o.count;",
        "bump(off); return 1;",
        // Written in the finished body.
        "nested :: (a: int) -> int { return a + 1; } return ifx off then nested(1) else 1;",
        "twice := (a: int) -> int { return a * 2; }; return ifx off then twice(2) else 2;",
    ] {
        let missing = uses_without_a_body(fill);

        if !missing.is_empty() {
            broken.push((fill, missing));
        }
    }

    assert!(broken.is_empty(), "{broken:#?}");
}

/// The error of a program whose body `waits` holds `body`, and then misses a name that a later body
/// declares when `failing`. `rest` is written after it; the module `Part` has an error in a
/// constant nothing uses.
fn error_after_an_attempt(body: &str, rest: &str, failing: bool) -> Option<String> {
    let mut files = VirtualFs::default();

    files.insert(
        "/modules/Part.jai",
        b"part :: () -> int { return 1; }\nUNUSED :: nothing_declares_this;\n".as_slice(),
    );

    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/modules".into()];
    options.dead_code = DeadCode::None;

    let late = if failing {
        "y := late;"
    } else {
        ""
    };
    let source = format!(
        "anchor :: 0;\n\
         waits :: () {{ {body} {late} }}\n\
         provide :: () {{ declare(); }}\n\
         declare :: () #expand {{ #insert,scope(#scope_ident(anchor)) #code late :: 1; }}\n\
         {rest}\n\
         main :: () {{ waits(); provide(); }}"
    );
    let mut compiler = Compiler::new(options, Arc::new(files));

    compiler
        .compile_sources(&[ProgramSource::String(source)])
        .err()
        .map(|error| error.message.clone())
}

/// An error in unused code is reported whether or not a body that failed and was tried again was the
/// first to use what is around it.
#[test]
fn a_failed_attempt_hides_no_error_in_unused_code_it_was_the_first_to_reach() {
    let mut hidden = Vec::new();

    for (body, rest) in [
        // A file.
        (
            "#if size_of(int) == 8 { #import \"Part\"; } n := part();",
            "",
        ),
        // A struct of a file, and an instance of one.
        (
            "b: Box; b.count = 1;",
            "Box :: struct { UNUSED :: nothing_declares_this; count: int; }",
        ),
        (
            "b: Box(int);",
            "Box :: struct (T: Type) { UNUSED :: nothing_declares_this; count: T; }",
        ),
        // A constant and a procedure in a body that a run finished.
        (
            "x: [#run fill()] int;",
            "fill :: () -> int { UNUSED :: nothing_declares_this; return 1; }",
        ),
        (
            "x: [#run fill()] int;",
            "fill :: () -> int { unused :: () { x := nothing_declares_this; } return 1; }",
        ),
    ] {
        let expected = error_after_an_attempt(body, rest, false);

        assert!(expected.is_some(), "{body} {rest}: no error to hide");

        if error_after_an_attempt(body, rest, true) != expected {
            hidden.push((body, rest));
        }
    }

    assert!(hidden.is_empty(), "{hidden:#?}");
}

/// Bodies waiting for `LATE`, each declaring a struct of its own to fill a `Box` with.
const WAITING: usize = 60;

/// An editor compile instantiates a struct in each body that waits for a name a metaprogram may
/// still add: the waiting ones are tried again when that name is declared, not after each
/// instantiation (another waiting body's, or their own on the last attempt).
#[test]
fn instantiating_structs_does_not_wake_bodies_waiting_for_a_name() {
    let mut text = String::from("Box :: struct(T: Type) { value: T; }\n");

    for i in 0..WAITING {
        text += &format!("Item{i} :: struct {{ n: s64; }}\n");
        text += &format!("waits_{i} :: () -> s64 {{ b: Box(Item{i}); return LATE + {i}; }}\n");
    }

    text += "main :: () {}\n";

    let mut compiler = test_support::compiler::bare_compiler();

    compiler
        .ed
        .record(jaic::ide::IdeFacts::new(vec![jaic::ide::IdeRoot::Virtual]));
    compiler.epochs.code_may_arrive = true;
    compiler
        .begin_sources(&[ProgramSource::String(text)])
        .unwrap();
    compiler.lower_source_bodies();

    let attempts = compiler.pr.body_attempts;

    assert!(
        attempts <= 3 * WAITING as u64,
        "{attempts} body lowerings for {WAITING} bodies"
    );
}

/// A body that looks up a constant a struct's `#insert` declares waits for the structs that
/// `#insert` reads, which are laid out by other bodies.
#[test]
fn a_body_missing_a_constant_an_insert_declares_waits_for_a_struct_to_be_laid_out() {
    let source = "#import \"Basic\";\n#import \"Extensions/Variant\";\n\
                  Earlier :: Variant(s64, string);\n\
                  Branch_Node :: struct { children: int; }\n\
                  Mixed :: Variant(*Branch_Node, s64);\n\
                  main :: () {\n    _early: Earlier;\n    \
                  if Mixed.case_names[0] != \"branch_node\" exit(1);\n}\n";
    let (_, error) = attempts(source);

    assert_eq!(error, None);
}
