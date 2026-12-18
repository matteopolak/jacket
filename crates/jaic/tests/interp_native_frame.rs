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
