//! Ours: failed checks on arm64 under `qemu-aarch64`: null pointers, bounds, division by zero and
//! `CheckFailed`, reported through the program's `check_failed` procedure with the source line
//! and file. The interpreter prints its own warnings and never calls that procedure, so these
//! programs are checked by what the reporter does: it ends the process with `_exit(code)`, the
//! code made of its arguments, or keeps them in a global the program returns.
mod a64_common;

use a64_common::{Body, arm64, check, program_with, sig};
use jaic::ir::{
    BinOp, Builder, Callee, CheckReason, Conv, ConvOp, Foreign, ForeignId, FuncId, Global,
    GlobalId, Intrinsic, Program, Ty, Val,
};
use test_support::direct::{Input, Via, run};

/// `_exit` of the C library.
fn exit_foreign(p: &mut Program) -> ForeignId {
    p.foreigns.push(Foreign {
        symbol: "_exit".into(),
        library: None,
        sig: jaic::ir::Sig {
            conv: Conv::C,
            ..sig(&[Ty::I32], &[])
        },
        is_data: false,
    });
    ForeignId(p.foreigns.len() as u32 - 1)
}

fn record(p: &mut Program) -> GlobalId {
    p.add_global(Global {
        name: "report".into(),
        size: 8,
        align: 8,
        init: vec![0; 8],
        relocs: Vec::new(),
        read_only: false,
        export: None,
        section: None,
    })
}

/// The reporter `(reason, a, b, fatal, line, file)`: a fatal report exits with
/// `reason * 10 + a + b`; a warning stores `reason | a << 8 | b << 16 | line << 32 |
/// file[0] << 48` in the global `report` and returns.
fn reporter(exit: ForeignId, report: GlobalId) -> Body {
    Box::new(move |b: &mut Builder, _: &[FuncId]| {
        let (reason, x, y, fatal, line, file) = (
            b.param(0),
            b.param(1),
            b.param(2),
            b.param(3),
            b.param(4),
            b.param(5),
        );
        let stop = b.new_block();
        let warn = b.new_block();

        b.branch(fatal, stop, warn);
        b.switch_to(stop);
        let ten = b.iconst(Ty::I64, 10);
        let code = b.bin(BinOp::Mul, Ty::I64, reason, ten);
        let code = b.bin(BinOp::Add, Ty::I64, code, x);
        let code = b.bin(BinOp::Add, Ty::I64, code, y);
        let code = b.conv(ConvOp::Trunc, Ty::I64, Ty::I32, code);

        b.call(Callee::Foreign(exit), vec![code], &[]);
        b.ret(vec![]);
        b.switch_to(warn);

        let shifted = |b: &mut Builder, v: Val, by: u64| {
            let k = b.iconst(Ty::I64, by);

            b.bin(BinOp::Shl, Ty::I64, v, k)
        };
        let first = b.load(Ty::I8, file);
        let first = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, first);
        let mut acc = reason;

        for (v, by) in [(x, 8), (y, 16), (line, 32), (first, 48)] {
            let s = shifted(b, v, by);

            acc = b.bin(BinOp::Or, Ty::I64, acc, s);
        }

        let g = b.global_addr(report);

        b.store(Ty::I64, g, acc);
        b.ret(vec![]);
    })
}

/// A program whose `main` is `body`, with a reporter, at line 7 of `demo.jai`; every function
/// checks its null pointers.
fn with_reporter(body: impl Fn(&mut Builder, GlobalId) + 'static) -> Program {
    let mut p = Program::default();
    let exit = exit_foreign(&mut p);
    let report = record(&mut p);

    p.file_paths = vec!["demo.jai".into()];

    let mut p = program_with(
        p,
        vec![
            (
                "check_failed",
                sig(&[Ty::I64, Ty::I64, Ty::I64, Ty::I8, Ty::I64, Ty::Ptr], &[]),
                reporter(exit, report),
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(move |b: &mut Builder, _: &[FuncId]| {
                    b.loc(0, 7, 1, 0);
                    body(b, report);
                }) as Body,
            ),
        ],
    );

    p.check_failed = Some(FuncId(0));

    for f in p.funcs.iter_mut().flatten() {
        f.null_checks = true;
    }

    p
}

/// `v`, hidden from anything that could fold it.
fn opaque(b: &mut Builder, ty: Ty, v: Val) -> Val {
    b.intrinsic(Intrinsic::BlackBox, vec![v], &[ty]).get(0)
}

fn status(p: Program) -> Option<i32> {
    run(Input::Program(p), arm64(), Via::TextAsm)
        .unwrap_or_else(|e| panic!("{e}"))
        .status
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_null_load_reports_its_address() {
    let p = with_reporter(|b, _| {
        let z = b.iconst(Ty::Ptr, 8);
        let z = opaque(b, Ty::Ptr, z);
        let r = b.load(Ty::I64, z);

        b.ret(vec![r]);
    });

    // NullPointer (7) * 10 + NULL_READ (0) + the address (8).
    assert_eq!(status(p), Some(78));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn null_stores_copies_and_fills_report_their_kind() {
    for (kind, which) in [
        (jaic::ir::NULL_WRITE, 0),
        (jaic::ir::NULL_COPY, 1),
        (jaic::ir::NULL_FILL, 2),
    ] {
        let p = with_reporter(move |b, _| {
            let z = b.iconst(Ty::Ptr, 16);
            let z = opaque(b, Ty::Ptr, z);
            let s = b.slot(8, 8);
            let sp = b.slot_addr(s);

            match which {
                0 => {
                    let v = b.iconst(Ty::I64, 1);

                    b.store(Ty::I64, z, v);
                }
                1 => b.copy(sp, z, 8),
                _ => b.zero(z, 24),
            }

            let r = b.iconst(Ty::I64, 0);

            b.ret(vec![r]);
        });

        assert_eq!(status(p), Some(70 + kind as i32 + 16), "kind {kind}");
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_failed_bounds_check_reports_index_and_count() {
    let p = with_reporter(|b, _| {
        let i = b.iconst(Ty::I64, 5);
        let i = opaque(b, Ty::I64, i);
        let n = b.iconst(Ty::I64, 4);

        b.intrinsic(Intrinsic::BoundsCheck, vec![i, n], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });

    assert_eq!(status(p), Some(CheckReason::Bounds as i32 * 10 + 9));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_division_by_zero_reports() {
    let p = with_reporter(|b, _| {
        let x = b.iconst(Ty::I32, 7);
        let z = b.iconst(Ty::I32, 0);
        let z = opaque(b, Ty::I32, z);
        let r = b.bin(BinOp::UDiv, Ty::I32, x, z);
        let r = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, r);

        b.ret(vec![r]);
    });

    assert_eq!(status(p), Some(CheckReason::DivideByZero as i32 * 10));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_trap_with_a_reason_reports_it() {
    let p = with_reporter(|b, _| {
        let reason = b.iconst(Ty::I64, CheckReason::MissingReturn as u64);

        b.intrinsic(Intrinsic::Trap, vec![reason], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });

    assert_eq!(status(p), Some(CheckReason::MissingReturn as i32 * 10));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_warning_reports_its_line_and_file_and_goes_on() {
    let p = with_reporter(|b, report| {
        let (reason, x, y, warn) = (
            b.iconst(Ty::I64, CheckReason::CastOverflow as u64),
            b.iconst(Ty::I64, 0x21),
            b.iconst(Ty::I64, 0x43),
            b.iconst(Ty::I8, 0),
        );

        b.intrinsic(Intrinsic::CheckFailed, vec![reason, x, y, warn], &[]);

        let g = b.global_addr(report);
        let r = b.load(Ty::I64, g);

        b.ret(vec![r]);
    });
    let ran = run(Input::Program(p), arm64(), Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));
    let expected =
        CheckReason::CastOverflow as u64 | 0x21 << 8 | 0x43 << 16 | 7 << 32 | u64::from(b'd') << 48;

    assert_eq!(
        (ran.status, ran.stdout),
        (Some(0), format!("{}\n", expected as i64))
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_fatal_check_failed_stops() {
    let p = with_reporter(|b, _| {
        let (reason, x, y, fatal) = (
            b.iconst(Ty::I64, CheckReason::SwitchUnmatched as u64),
            b.iconst(Ty::I64, 3),
            b.iconst(Ty::I64, 0),
            b.iconst(Ty::I8, 1),
        );

        b.intrinsic(Intrinsic::CheckFailed, vec![reason, x, y, fatal], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });

    assert_eq!(
        status(p),
        Some(CheckReason::SwitchUnmatched as i32 * 10 + 3)
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn checked_accesses_that_pass_agree_with_the_interpreter() {
    // Null checks on, every access real: through slots (known, no check), through a pointer
    // loaded from memory (checked once, then known) and through an offset from it.
    let mut p = with_reporter(|b, _| {
        let s = b.slot(32, 8);
        let base = b.slot_addr(s);
        let cell = b.slot(8, 8);
        let cp = b.slot_addr(cell);

        b.store(Ty::Ptr, cp, base);

        let p = b.load(Ty::Ptr, cp);
        let v = b.iconst(Ty::I64, 41);

        b.store(Ty::I64, p, v);

        let eight = b.iconst(Ty::I64, 8);
        let q = b.ptr_add(p, eight);
        let w = b.iconst(Ty::I64, 1);

        b.store(Ty::I64, q, w);
        b.zero(q, 16);

        let x = b.load(Ty::I64, p);
        let y = b.load(Ty::I64, q);
        let r = b.bin(BinOp::Add, Ty::I64, x, y);

        b.ret(vec![r]);
    });

    // Exported as the entry `same_as_interp` calls.
    test_support::direct::export_entry(&mut p, FuncId(1));
    check(p);
}
