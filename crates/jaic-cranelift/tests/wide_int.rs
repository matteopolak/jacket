//! `s128` and `u128` division and float conversions in Cranelift's objects for the x86-64 targets
//! that call compiler-rt for them: its routines take and return 128-bit values, which need LLVM's
//! calling convention. (Windows takes them from `Runtime_Support` instead.)
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};
use test_support::TempDir;

/// Division and remainder of both signednesses, and the float conversions, each through a procedure
/// so the operands are not constants.
const SOURCE: &str = "
divide :: (a: s128, b: s128) -> s128, s128 { return a / b, a % b; }
divide_unsigned :: (a: u128, b: u128) -> u128, u128 { return a / b, a % b; }
to_float :: (a: s128, b: u128) -> float64, float64 { return cast(float64) a, cast(float64) b; }
from_float :: (f: float64) -> s128, u128 { return cast(s128) f, cast(u128) f; }

main :: () {
    q, r := divide(-12345678901234567890123, 97);
    uq, ur := divide_unsigned(12345678901234567890123, 97);
    f, g := to_float(q, uq);
    s, u := from_float(f + g);
}
";

fn program(os: TargetOs) -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.os = os;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    fs.insert("/app/main.jai", SOURCE.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

#[test]
fn wide_integer_arithmetic_compiles_for_x86_64_targets() {
    let dir = TempDir::new("cranelift-wide-int");

    for (os, target) in [
        (TargetOs::Linux, "x86_64-unknown-linux-gnu"),
        (TargetOs::MacOS, "x86_64-apple-darwin"),
    ] {
        let c = program(os);

        jaic_cranelift::emit_objects(
            &mut c.out.program.clone(),
            &jaic_native::Options {
                target: Some(target.parse().unwrap()),
                ..Default::default()
            },
            &dir.path().join(format!("{target}.o")),
        )
        .unwrap_or_else(|e| panic!("{target}: {e}"));
    }
}
