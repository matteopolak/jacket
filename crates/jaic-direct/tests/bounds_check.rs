//! Ours: `BoundsCheck` compares as signed numbers, as the IR says: `0 <= index < count`. So a
//! view whose count is negative traps at every index, on each of direct's lowerings: x86-64,
//! arm64 (under `qemu-aarch64`) and wasm (under node).
mod a64_common;

use a64_common::{program, sig};
use jaic::ir::{Builder, FuncId, Intrinsic, Program, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, run};

/// A program that checks `index` against `count` and returns 0. With `opaque`, the count is one
/// the lowering cannot know, as a view's is.
fn checking(index: i64, count: i64, opaque: bool) -> Program {
    program(vec![(
        "main",
        sig(&[], &[Ty::I64]),
        Box::new(move |b: &mut Builder, _: &[FuncId]| {
            let mut value = |k: i64, hide: bool| {
                let k = b.iconst(Ty::I64, k as u64);

                if hide {
                    b.intrinsic(Intrinsic::BlackBox, vec![k], &[Ty::I64]).get(0)
                } else {
                    k
                }
            };
            let (i, n) = (value(index, true), value(count, opaque));

            b.intrinsic(Intrinsic::BoundsCheck, vec![i, n], &[]);

            let zero = b.iconst(Ty::I64, 0);

            b.ret(vec![zero]);
        }),
    )])
}

/// `(index, count, opaque, whether it passes)`.
const CASES: [(i64, i64, bool, bool); 8] = [
    (3, 4, true, true),
    (3, 4, false, true),
    (4, 4, true, false),
    (4, 4, false, false),
    (-1, 4, true, false),
    (-1, 4, false, false),
    (0, -1, true, false),
    (0, -1, false, false),
];

fn check_on(target: Target) {
    for (index, count, opaque, passes) in CASES {
        let ran = run(
            Input::Program(checking(index, count, opaque)),
            target,
            Via::Objects,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(
            ran.status == Some(0),
            passes,
            "{target}: index {index}, count {count}, opaque {opaque}: {:?} {}",
            ran.status,
            ran.stderr
        );
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn x86_64_traps_on_a_negative_count() {
    check_on(Target::new(TargetOs::Linux, TargetCpu::X64));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn arm64_traps_on_a_negative_count() {
    check_on(Target::new(TargetOs::Linux, TargetCpu::Arm64));
}

#[test]
fn wasm_traps_on_a_negative_count() {
    check_on(Target::new(TargetOs::Wasm, TargetCpu::Wasm));
}
