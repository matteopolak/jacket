//! The native stack one interpreted call uses stays within what a fiber's stack budgets for it, so
//! a deep recursion reaches the depth limit and reports it instead of running off the stack.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
#![cfg(all(
    debug_assertions,
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]

use std::sync::Arc;

use jaic::interp::native_frame;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

#[test]
fn a_recursive_call_uses_less_native_stack_than_a_fiber_budgets() {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let source = r"
down :: (n: s64) -> s64 {
    if n <= 0 return 0;

    return down(n - 1) + n;
}
#assert down(40) == 820;
main :: () {}
";

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
        .unwrap();

    let largest = native_frame::largest();

    assert!(largest > 0, "no call was measured");
    assert!(
        largest < native_frame::budget(),
        "one interpreted call used {largest} bytes of native stack, and a fiber budgets {}",
        native_frame::budget()
    );
}

/// A starts B, which hands control back; then A is freed and B asks for a procedure that nothing
/// compiled yet, which the compiler makes from the context the chain of switches began in.
#[test]
fn a_fiber_outlives_the_one_that_started_it() {
    let (c, result) = test_support::compiler::compile_with_stdlib(
        r"
Fiber :: struct { sp: *void; stack_low: *void; stack_high: *void; stack_dealloc: *void; }
fiber_init :: (fiber: *Fiber, stack: *void, size: s64, entry: (data: *void) #c_call, data: *void) #intrinsic;
fiber_switch :: (from: *Fiber, to: *Fiber) #intrinsic;
fiber_free :: (fiber: *Fiber) #intrinsic;

thread, a, b: Fiber;
stack_a, stack_b: [65536] u8;
answer: int;

late :: (x: int) -> int { return x * 2; }

run_a :: (data: *void) #c_call { fiber_switch(*a, *b); }
run_b :: (data: *void) #c_call {
    push_context {
        fiber_switch(*b, *thread);
        answer = late(21);
        fiber_switch(*b, *thread);
    }
}

go :: () -> int {
    fiber_init(*a, stack_a.data, stack_a.count, run_a, null);
    fiber_init(*b, stack_b.data, stack_b.count, run_b, null);
    fiber_switch(*thread, *a);
    fiber_free(*a);
    fiber_switch(*thread, *b);
    return answer;
}

#assert #run go() == 42;
main :: () {}
",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}
