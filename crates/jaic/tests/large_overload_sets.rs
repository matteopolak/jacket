//! A name with many procedures is looked at once, not by every call. What a call of it means is the
//! same as with a few.
//!
//! Ours: jaic's internals: how a call finds its procedure in a large overload set
use std::fmt::Write;

use test_support::compiler::compile_source;

/// `count` procedures `pick`, each for a type of its own, that give the number of their type.
fn procedures(count: usize) -> String {
    let mut text = String::new();

    for i in 0..count {
        writeln!(text, "T{i} :: struct {{ v: s64; }}").unwrap();
        writeln!(text, "pick :: (x: T{i}) -> s64 {{ return {i}; }}").unwrap();
    }

    text
}

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);

    result.map_err(|error| error.render(&c.src.sources))
}

/// The set is known by the time of the last call: only that one is above a further overload.
#[test]
fn a_call_above_a_further_overload_in_its_body_is_an_error() {
    let source = |last: &str| {
        format!(
            "{}Local :: struct {{ v: s64; }}
            total :: () -> s64 {{
                {last}
                pick :: (x: Local) -> s64 {{ return 100; }}
                return pick(T1.{{}}) + pick(T2.{{}}) + pick(Local.{{}});
            }}
            #assert(#run total() == 103);",
            procedures(40)
        )
    };

    assert_eq!(outcome(&source("")), Ok(()));

    let error = outcome(&source("early := pick(T3.{});")).unwrap_err();

    assert!(
        error.contains("`pick` is called before an overload of it that this body declares later"),
        "{error}"
    );
}

#[test]
fn an_overload_in_another_body_does_not_matter() {
    let source = format!(
        "{}Local :: struct {{ v: s64; }}
        before :: () -> s64 {{ return pick(T3.{{}}) + pick(T4.{{}}); }}
        total :: () -> s64 {{
            pick :: (x: Local) -> s64 {{ return 100; }}
            return pick(T1.{{}}) + pick(Local.{{}});
        }}
        after :: () -> s64 {{ return pick(T5.{{}}) + pick(T6.{{}}); }}
        #assert(#run before() + total() + after() == 7 + 101 + 11);",
        procedures(40)
    );

    assert_eq!(outcome(&source), Ok(()));
}

#[test]
fn a_procedure_and_a_value_of_one_name_are_still_an_error() {
    let source = format!(
        "{}pick :: 5;
        total :: () -> s64 {{ return pick(T1.{{}}) + pick(T2.{{}}); }}
        #assert(#run total() == 3);",
        procedures(40)
    );

    assert!(outcome(&source).is_err());
}
