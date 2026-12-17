//! A body that fails waits for what it missed; it is not lowered again because some other body
//! was lowered.
//! Ours: when jaic retries a body that failed to lower.
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// How many times bodies were lowered for `source`, and the first error it gave.
fn attempts(source: &str) -> (u64, Option<String>) {
    let (count, _, error) = measure(source);

    (count, error)
}

/// How many times bodies were lowered, how many procedures the program ended with (not those
/// discarded), and the first error.
fn measure(source: &str) -> (u64, usize, Option<String>) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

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
    let program = |expr: &str| {
        format!(
            "broken :: () {{ x := {expr}; }}\n\
             other :: () {{ y := 1; }}\n\
             main :: () {{ broken(); other(); }}"
        )
    };
    let (fixed, none) = attempts(&program("2"));
    let (failing, error) = attempts(&program("nothing_declares_this"));

    assert!(none.is_none());
    assert!(error.expect("an error").contains("nothing_declares_this"));
    // The error is final: `broken` is not tried again because `other` was lowered.
    assert_eq!(failing, fixed);
}

/// A program whose bodies form a chain: `provide_i` needs `late_{i-1}`, which `provide_{i-1}`
/// declares into the file (when `dynamic`; else the file declares them all). The bodies are
/// reached from the last to the first, so each is tried before the one it needs.
fn chain(count: usize, dynamic: bool, called: bool, nested: bool) -> String {
    let mut text = String::from("anchor :: 0;\n");

    for i in 0..count {
        let mut need = if i == 0 {
            String::new()
        } else {
            format!("y_{i} := late_{}; ", i - 1)
        };

        if nested {
            need += &format!("inner_{i} :: () {{ z := {i}; }} inner_{i}(); f_{i} := () => {i}; ");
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
        let (fixed, none) = attempts(&chain(count, false, called, false));
        let (waiting, error) = attempts(&chain(count, true, called, false));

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
        let (_, fixed, none) = measure(&chain(count, false, true, true));
        let (_, waiting, error) = measure(&chain(count, true, true, true));

        assert!(none.is_none(), "{none:?}");
        assert!(error.is_none(), "{error:?}");
        assert_eq!(
            waiting, fixed,
            "{count}: procedures after waiting and retrying"
        );
    }
}
