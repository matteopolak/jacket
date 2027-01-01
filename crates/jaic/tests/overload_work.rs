//! Resolving a call to overloads, one of which takes `Code`, costs about as much for each call
//! nested in its arguments: nesting twice as deep is about twice the work.
//!
//! Cites: [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18]
use test_support::compiler::compile_source;

/// How many calls were checked to compile `source`, which has to compile.
fn calls_checked(source: &str) -> u64 {
    let (c, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{source}: {}", error.render(&c.src.sources));
    }

    c.calls_checked()
}

/// `1` wrapped `depth` times, each time by the next of `wraps` (`_` is what is wrapped).
fn nested(wraps: &[&str], depth: usize) -> String {
    wraps
        .iter()
        .cycle()
        .take(depth)
        .fold("1".to_owned(), |inner, wrap| wrap.replace('_', &inner))
}

/// Checks that twice the nesting is no more than about twice the work.
fn grows_linearly(declarations: &str, wraps: &[&str]) {
    let work = |depth| {
        let value = nested(wraps, depth);

        calls_checked(&format!("{declarations}\nmain :: () {{ x := {value}; }}"))
    };
    let (shallow, deep) = (work(8), work(16));

    assert!(
        deep <= shallow * 5 / 2,
        "{wraps:?}: {shallow} calls at 8 levels, {deep} at 16"
    );
}

#[test]
fn a_code_overload_that_cannot_take_the_arguments_costs_no_more_for_nesting() {
    grows_linearly(
        "f :: (x: int) -> int { return x; } f :: (c: Code, y: bool) -> int { return 0; }",
        &["f(_)"],
    );
}

const VIABLE: &str = "
g :: (x: int) -> int { return x; }
g :: (c: Code) -> int #expand { return 0; }
";

#[test]
fn nested_code_overloads_are_checked_once_each() {
    grows_linearly(VIABLE, &["g(_)"]);
}

#[test]
fn auto_casts_and_ifx_between_code_overloads_are_checked_once_each() {
    grows_linearly(
        VIABLE,
        &["g(_)", "g(xx _)", "g(ifx true then _ else 0)", "g(_ + 1)"],
    );
}

/// The same written call means another one in another instance, expansion or `#insert`.
#[test]
fn what_a_call_resolves_to_follows_the_types_where_it_stands() {
    let (c, result) = compile_source(&format!(
        "{VIABLE}
        kind :: (x: int) -> int {{ return 1; }}
        kind :: (x: string) -> int {{ return 2; }}
        kind :: (c: Code, y: bool) -> int {{ return 3; }}

        in_instance :: (v: $T) -> int {{ return g(g(kind(v))); }}
        in_expansion :: (v: $T) -> int #expand {{ return g(g(kind(v))); }}
        twice :: () -> int {{
            written :: \"g(g(kind(v)))\";
            total := 0;
            {{ v := 1; total += #insert written; }}
            {{ v := \"a\"; total += 10 * #insert written; }}
            return total;
        }}
        pair :: (a: int, b: int) -> int {{ return a + 10 * b; }}
        // Both expansions are nested in one call.
        expanded :: () -> int {{ return pair(in_expansion(1), in_expansion(\"a\")); }}

        #assert(#run in_instance(1) == 1);
        #assert(#run in_instance(\"a\") == 2);
        #assert(#run expanded() == 21);
        #assert(#run twice() == 21);

        // The two instances' return types are resolved inside one call, from one written call.
        wide :: (x: int) -> s16 {{ return 0; }}
        wide :: (x: string) -> s32 {{ return 0; }}
        of :: (v: $T) -> type_of(wide(v)) {{ return 0; }}
        sizes :: (a: $A, b: $B) -> int {{ return size_of(A) * 10 + size_of(B); }}
        #assert(#run sizes(of(1), of(\"a\")) == 24);
        main :: () {{ }}"
    ));

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}
