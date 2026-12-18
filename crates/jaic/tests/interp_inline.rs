//! Calls to `inline` procedures as the interpreter runs them: built into the caller, with the
//! same results as a call, whether the caller runs once or often.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
}

fn check(source: &str) {
    if let Err(message) = compile(source) {
        panic!("{message}");
    }
}

#[test]
fn results_come_back_whatever_the_callee_returns() {
    check(
        r"
sign :: inline (x: s64) -> s64 { if x < 0 return -1; if x > 0 return 1; return 0; }
both :: inline (a: s64, b: s64) -> (s64, s64) { return b, a; }
same :: inline (x: s64) -> s64 { return x; }
wide :: inline (x: u8) -> u8 { return x + 250; }
check :: () -> s64 {
    if sign(-5) != -1 return 1;
    if sign(7) != 1 return 2;
    if sign(0) != 0 return 3;
    p, q := both(1, 2);
    if p != 2 || q != 1 return 4;
    x: s64 = 9;
    x = same(x);
    if x != 9 return 5;
    x = sign(x) + same(x);
    if x != 10 return 6;
    y: u8 = wide(10);
    if y != 4 return 7;
    return 0;
}
#assert check() == 0;
main :: () {}
",
    );
}

#[test]
fn a_callee_that_calls_others_and_keeps_locals_is_built_in_whole() {
    check(
        r"
Pair :: struct { a: s64; b: s64; }
swap :: inline (p: Pair) -> Pair { return .{p.b, p.a}; }
sum :: inline (p: Pair) -> s64 { return p.a + p.b; }
twice :: inline (p: Pair) -> s64 { q := swap(p); return sum(q) + sum(p); }
count :: inline (n: s64) -> s64 {
    total := 0;
    for 1..n { total += it; }
    return total;
}
check :: () -> s64 {
    if twice(.{3, 4}) != 14 return 1;
    if count(10) != 55 return 2;
    if count(count(4)) != 55 return 3;
    return 0;
}
#assert check() == 0;
main :: () {}
",
    );
}

#[test]
fn a_recursive_inline_procedure_still_recurses() {
    check(
        r"
fib :: inline (n: s64) -> s64 { if n < 2 return n; return fib(n - 1) + fib(n - 2); }
even :: inline (n: s64) -> bool { if n == 0 return true; return odd(n - 1); }
odd :: inline (n: s64) -> bool { if n == 0 return false; return even(n - 1); }
#assert fib(15) == 610;
#assert even(10) && !even(7) && odd(7);
main :: () {}
",
    );
}

#[test]
fn a_caller_that_runs_often_gives_the_same_answers_as_one_that_runs_once() {
    // More calls than a procedure takes to count as hot, with the inline calls outside any loop.
    check(
        r"
step :: inline (x: s64) -> s64 { return x * 3 + 1; }
twist :: (x: s64) -> s64 { y := step(x); z := step(y); return z - y; }
run :: () -> s64 {
    before := twist(7);
    total: s64 = 0;
    for 0..1999 { total += twist(it) & 0xffff; }
    after := twist(7);
    if before != after return -1;
    return total;
}
#assert run() == run();
#assert twist(5) == 33;
main :: () {}
",
    );
}

#[test]
fn a_failed_check_inside_an_inline_procedure_still_stops_the_run() {
    let message = compile(
        r"
at :: inline (a: [4] s64, i: s64) -> s64 { return a[i]; }
read :: (i: s64) -> s64 { a: [4] s64; return at(a, i); }
#run read(9);
main :: () {}
",
    )
    .expect_err("the index is out of bounds");

    assert!(message.contains("bounds"), "{message}");
}
