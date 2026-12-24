//! Ours: the x86-64 lowering against the interpreter, through the text emitters, on hand-built
//! programs: every integer operation at every width with the edge values, compares, conversions
//! with the special floats, switches, calls with stack arguments and spilled results, copies
//! and fills of every small size, and the intrinsics. Each program folds its results into one
//! checksum, which `same_as_interp` compares.
use jaic::ir::{
    AtomicOp, BinOp, Builder, Callee, CmpOp, Conv, ConvOp, Intrinsic, Program, Sig, Ty, UnOp, Val,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, run, same_as_interp};
use x64_common::{Body, main_only, opaque, program, sig};

mod x64_common;

fn check(p: Program) {
    let host = Target::host();

    assert!(
        host.cpu == TargetCpu::X64 && host.os == TargetOs::Linux,
        "these tests run natively on x86-64 Linux"
    );
    // Both allocators: the reference one is the second opinion on every program.
    same_as_interp(Input::Program(p.clone()), host, Via::TextAsmReference);
    same_as_interp(Input::Program(p), host, Via::TextAsm);
}

/// A running checksum of results.
struct Sum {
    slot: Val,
}

impl Sum {
    fn new(b: &mut Builder) -> Sum {
        let s = b.slot(8, 8);
        let slot = b.slot_addr(s);
        let seed = b.iconst(Ty::I64, 0xcbf2_9ce4_8422_2325);

        b.store(Ty::I64, slot, seed);
        Sum {
            slot,
        }
    }

    /// Folds `v` of type `ty` in.
    fn add(&self, b: &mut Builder, ty: Ty, v: Val) {
        let word = match ty {
            Ty::I64 | Ty::Ptr => v,
            Ty::F64 => b.conv(ConvOp::Bitcast, Ty::F64, Ty::I64, v),
            Ty::F32 => {
                let bits = b.conv(ConvOp::Bitcast, Ty::F32, Ty::I32, v);

                b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, bits)
            }
            _ => b.conv(ConvOp::ZExt, ty, Ty::I64, v),
        };
        let h = b.load(Ty::I64, self.slot);
        let x = b.bin(BinOp::Xor, Ty::I64, h, word);
        let prime = b.iconst(Ty::I64, 0x0000_0100_0000_01b3);
        let h = b.bin(BinOp::Mul, Ty::I64, x, prime);

        b.store(Ty::I64, self.slot, h);
    }

    fn finish(self, b: &mut Builder) {
        let h = b.load(Ty::I64, self.slot);

        b.ret(vec![h]);
    }
}

const INTS: [Ty; 4] = [Ty::I8, Ty::I16, Ty::I32, Ty::I64];

/// Edge values of an integer type (as raw bits, masked by the constant).
fn edges(ty: Ty) -> Vec<u64> {
    let bits = match ty {
        Ty::I8 => 8,
        Ty::I16 => 16,
        Ty::I32 => 32,
        _ => 64,
    };
    let max = if bits == 64 {
        u64::MAX
    } else {
        (1 << bits) - 1
    };
    let min = 1u64 << (bits - 1);

    vec![
        0,
        1,
        2,
        3,
        7,
        max,
        max - 1,
        min,
        min - 1,
        min + 1,
        0x5a5a_5a5a_5a5a_5a5a & max,
    ]
}

fn mask(ty: Ty, v: u64) -> u64 {
    match ty {
        Ty::I8 => v & 0xff,
        Ty::I16 => v & 0xffff,
        Ty::I32 => v & 0xffff_ffff,
        _ => v,
    }
}

fn int_ops(ops: &'static [BinOp], constant_b: bool) -> Program {
    main_only(move |b, _| {
        let sum = Sum::new(b);

        for ty in INTS {
            for &x in &edges(ty) {
                for &y in &edges(ty) {
                    for &op in ops {
                        let divides =
                            matches!(op, BinOp::SDiv | BinOp::UDiv | BinOp::SRem | BinOp::URem);

                        if divides && mask(ty, y) == 0 {
                            continue;
                        }

                        let xc = b.iconst(ty, mask(ty, x));
                        let a = opaque(b, ty, xc);
                        let yc = b.iconst(ty, mask(ty, y));
                        let c = if constant_b {
                            yc
                        } else {
                            opaque(b, ty, yc)
                        };
                        let r = b.bin(op, ty, a, c);

                        sum.add(b, ty, r);
                    }
                }
            }
        }

        sum.finish(b);
    })
}

const ARITH: &[BinOp] = &[
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::And,
    BinOp::Or,
    BinOp::Xor,
];

const DIVIDE: &[BinOp] = &[BinOp::SDiv, BinOp::UDiv, BinOp::SRem, BinOp::URem];

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn arithmetic_at_every_width() {
    check(int_ops(ARITH, false));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn arithmetic_with_immediates() {
    check(int_ops(ARITH, true));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn division_and_remainder_with_min_over_minus_one() {
    check(int_ops(DIVIDE, false));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn division_by_constants() {
    check(int_ops(DIVIDE, true));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn shifts_and_rotates_by_any_amount() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);
        let amounts: [u64; 12] = [0, 1, 3, 7, 8, 15, 16, 31, 32, 63, 64, 200];

        for ty in INTS {
            for &x in &edges(ty) {
                for &n in &amounts {
                    for op in [
                        BinOp::Shl,
                        BinOp::LShr,
                        BinOp::AShr,
                        BinOp::Rotl,
                        BinOp::Rotr,
                    ] {
                        let xc = b.iconst(ty, mask(ty, x));
                        let a = opaque(b, ty, xc);
                        let nc = b.iconst(Ty::I64, n);
                        let by_reg = opaque(b, Ty::I64, nc);
                        let r = b.bin(op, ty, a, by_reg);

                        sum.add(b, ty, r);

                        let r = b.bin(op, ty, a, nc);

                        sum.add(b, ty, r);
                    }
                }
            }
        }

        sum.finish(b);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn negation_not_and_compares() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);
        let ops = [
            CmpOp::Eq,
            CmpOp::Ne,
            CmpOp::SLt,
            CmpOp::SLe,
            CmpOp::SGt,
            CmpOp::SGe,
            CmpOp::ULt,
            CmpOp::ULe,
            CmpOp::UGt,
            CmpOp::UGe,
        ];

        for ty in INTS {
            for &x in &edges(ty) {
                let xc = b.iconst(ty, mask(ty, x));
                let a = opaque(b, ty, xc);

                for op in [UnOp::Neg, UnOp::Not] {
                    let r = b.un(op, ty, a);

                    sum.add(b, ty, r);
                }

                for &y in &edges(ty)[..6] {
                    let yc = b.iconst(ty, mask(ty, y));
                    let c = opaque(b, ty, yc);

                    for op in ops {
                        let r = b.cmp(op, ty, a, c);

                        sum.add(b, Ty::I8, r);

                        let r = b.cmp(op, ty, a, yc);

                        sum.add(b, Ty::I8, r);
                    }
                }
            }
        }

        sum.finish(b);
    }));
}

const FLOATS: [f64; 14] = [
    0.0,
    -0.0,
    1.5,
    -1.5,
    0.5,
    3e9,
    -3e9,
    1e20,
    -1e20,
    9_223_372_036_854_775_808.0,
    18_446_744_073_709_551_616.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn float_arithmetic_and_compares_with_nan() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);

        for ty in [Ty::F32, Ty::F64] {
            for &x in &FLOATS {
                let xc = b.fconst(ty, x);
                let a = opaque(b, ty, xc);
                let r = b.un(UnOp::FNeg, ty, a);

                sum.add(b, ty, r);

                for &y in &FLOATS[..6] {
                    let yc = b.fconst(ty, y);
                    let c = opaque(b, ty, yc);

                    for op in [BinOp::FAdd, BinOp::FSub, BinOp::FMul, BinOp::FDiv] {
                        let r = b.bin(op, ty, a, c);

                        sum.add(b, ty, r);
                    }

                    for op in [
                        CmpOp::FEq,
                        CmpOp::FNe,
                        CmpOp::FLt,
                        CmpOp::FLe,
                        CmpOp::FGt,
                        CmpOp::FGe,
                    ] {
                        let r = b.cmp(op, ty, a, c);

                        sum.add(b, Ty::I8, r);
                    }
                }

                let nan = b.fconst(ty, f64::NAN);

                for op in [CmpOp::FEq, CmpOp::FNe, CmpOp::FLt, CmpOp::FGe] {
                    let r = b.cmp(op, ty, a, nan);

                    sum.add(b, Ty::I8, r);
                }
            }
        }

        sum.finish(b);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn float_to_integer_saturates_and_nan_is_zero() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);

        for from in [Ty::F32, Ty::F64] {
            for &x in &FLOATS {
                let xc = b.fconst(from, x);
                let a = opaque(b, from, xc);

                for to in INTS {
                    for op in [ConvOp::FToS, ConvOp::FToU] {
                        let r = b.conv(op, from, to, a);

                        sum.add(b, to, r);
                    }
                }

                let other = if from == Ty::F32 {
                    Ty::F64
                } else {
                    Ty::F32
                };
                let op = if from == Ty::F32 {
                    ConvOp::FExt
                } else {
                    ConvOp::FTrunc
                };
                let r = b.conv(op, from, other, a);

                sum.add(b, other, r);
            }
        }

        sum.finish(b);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn integer_conversions() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);

        for from in INTS {
            for &x in &edges(from) {
                let xc = b.iconst(from, mask(from, x));
                let a = opaque(b, from, xc);

                for to in INTS {
                    let op = match () {
                        () if to == from => continue,
                        () if bits(to) < bits(from) => vec![ConvOp::Trunc],
                        () => vec![ConvOp::ZExt, ConvOp::SExt],
                    };

                    for op in op {
                        let r = b.conv(op, from, to, a);

                        sum.add(b, to, r);
                    }
                }

                for to in [Ty::F32, Ty::F64] {
                    for op in [ConvOp::SToF, ConvOp::UToF] {
                        let r = b.conv(op, from, to, a);

                        sum.add(b, to, r);
                    }
                }
            }
        }

        // Unsigned 64-bit values with the top bit set round correctly to both precisions.
        for x in [
            u64::MAX,
            1 << 63,
            (1 << 63) + 1,
            0x8000_0000_0000_0401,
            0xffff_ffff_ffff_f401,
        ] {
            let xc = b.iconst(Ty::I64, x);
            let a = opaque(b, Ty::I64, xc);

            for to in [Ty::F32, Ty::F64] {
                let r = b.conv(ConvOp::UToF, Ty::I64, to, a);

                sum.add(b, to, r);
            }
        }

        sum.finish(b);
    }));
}

fn bits(ty: Ty) -> u32 {
    match ty {
        Ty::I8 => 8,
        Ty::I16 => 16,
        Ty::I32 => 32,
        _ => 64,
    }
}

/// A switch over `cases` for every value in `0..span`; each case gives its value times 3.
fn switch_program(ty: Ty, cases: &'static [u64], span: u64) -> Program {
    main_only(move |b, _| {
        let sum = Sum::new(b);

        for x in 0..span {
            let xc = b.iconst(ty, x);
            let v = opaque(b, ty, xc);
            let s = b.slot(8, 8);
            let out = b.slot_addr(s);
            let blocks: Vec<_> = cases.iter().map(|_| b.new_block()).collect();
            let (default, join) = (b.new_block(), b.new_block());

            b.terminate(jaic::ir::Term::Switch {
                value: v,
                ty,
                cases: cases
                    .iter()
                    .zip(&blocks)
                    .map(|(&c, &blk)| (c, blk))
                    .collect(),
                default,
            });

            for (&c, &blk) in cases.iter().zip(&blocks) {
                b.switch_to(blk);
                let r = b.iconst(Ty::I64, c * 3);

                b.store(Ty::I64, out, r);
                b.jump(join);
            }

            b.switch_to(default);
            let r = b.iconst(Ty::I64, 999);

            b.store(Ty::I64, out, r);
            b.jump(join);
            b.switch_to(join);
            let r = b.load(Ty::I64, out);

            sum.add(b, Ty::I64, r);
        }

        sum.finish(b);
    })
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn switches_as_chains_and_searches() {
    check(switch_program(Ty::I32, &[2, 5, 6], 9));
    check(switch_program(
        Ty::I8,
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 200],
        255,
    ));
    check(switch_program(
        Ty::I64,
        &[1, 3, 10, 40, 41, 42, 1000, 1 << 40],
        50,
    ));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn calls_with_stack_arguments_and_spilled_results() {
    // f(i0..i8: I64, f0..f9: F64, n: I8) -> (I64, F64, I64, F64, I64, F32, I32): the arguments
    // pass the six and eight registers, and the results the two and two.
    let mut params = Vec::new();

    for i in 0..10 {
        params.push(Ty::I64);

        if i < 9 {
            params.push(Ty::F64);
        }
    }

    params.push(Ty::I8);

    let rets = [
        Ty::I64,
        Ty::F64,
        Ty::I64,
        Ty::F64,
        Ty::I64,
        Ty::F32,
        Ty::I32,
    ];
    let callee_params = params.clone();
    let callee: Body = Box::new(move |b, _| {
        let mut int_sum = b.iconst(Ty::I64, 0);
        let mut f_sum = b.fconst(Ty::F64, 0.0);

        for (i, &ty) in callee_params.iter().enumerate() {
            let p = b.param(i);

            if ty == Ty::F64 {
                f_sum = b.bin(BinOp::FAdd, Ty::F64, f_sum, p);
            } else {
                let w = if ty == Ty::I8 {
                    b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, p)
                } else {
                    p
                };
                let k = b.iconst(Ty::I64, 3);
                let m = b.bin(BinOp::Mul, Ty::I64, int_sum, k);

                int_sum = b.bin(BinOp::Add, Ty::I64, m, w);
            }
        }

        let one = b.iconst(Ty::I64, 1);
        let i2 = b.bin(BinOp::Add, Ty::I64, int_sum, one);
        let i3 = b.bin(BinOp::Sub, Ty::I64, int_sum, one);
        let half = b.fconst(Ty::F64, 0.5);
        let f2 = b.bin(BinOp::FMul, Ty::F64, f_sum, half);
        let f3 = b.conv(ConvOp::FTrunc, Ty::F64, Ty::F32, f2);
        let t = b.conv(ConvOp::Trunc, Ty::I64, Ty::I32, i3);

        b.ret(vec![int_sum, f_sum, i2, f2, i3, f3, t]);
    });
    let call_params = params.clone();
    let main: Body = Box::new(move |b, ids| {
        let sum = Sum::new(b);
        let mut args = Vec::new();

        for (i, &ty) in call_params.iter().enumerate() {
            args.push(match ty {
                Ty::F64 => b.fconst(Ty::F64, i as f64 * 1.25 - 3.0),
                _ => b.iconst(ty, 1000 + i as u64 * 7),
            });
        }

        let r = b.call(Callee::Func(ids[0]), args.clone(), &rets);

        for (i, ty) in rets.iter().enumerate() {
            sum.add(b, *ty, r.get(i));
        }

        // The same through a pointer.
        let f = b.func_addr(ids[0]);
        let f = opaque(b, Ty::Ptr, f);
        let r = b.call(
            Callee::Indirect(f, Box::new(sig(&call_params, &rets))),
            args,
            &rets,
        );

        for (i, ty) in rets.iter().enumerate() {
            sum.add(b, *ty, r.get(i));
        }

        sum.finish(b);
    });

    check(program(vec![
        ("many", sig(&params, &rets), callee),
        ("main", sig(&[], &[Ty::I64]), main),
    ]));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn copies_and_fills_of_every_small_size() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);
        let src_slot = b.slot(320, 16);
        let src = b.slot_addr(src_slot);

        for k in 0..40u64 {
            let at = b.ptr_offset(src, 8 * k);
            let v = b.iconst(
                Ty::I64,
                0x0101_0101_0101_0101u64.wrapping_mul(k + 1) ^ 0x8040_2010_0804_0201,
            );

            b.store(Ty::I64, at, v);
        }

        for size in (1..=40u64).chain([63, 64, 100, 255, 256, 257, 300]) {
            let dst_slot = b.slot(320, 16);
            let dst = b.slot_addr(dst_slot);
            let ones = b.iconst(Ty::I64, u64::MAX);

            for k in 0..40u64 {
                let at = b.ptr_offset(dst, 8 * k);

                b.store(Ty::I64, at, ones);
            }

            b.copy(dst, src, size);

            for k in 0..40u64 {
                let at = b.ptr_offset(dst, 8 * k);
                let v = b.load(Ty::I64, at);

                sum.add(b, Ty::I64, v);
            }

            let at = b.ptr_offset(dst, 1);

            b.zero(at, size);

            for k in 0..40u64 {
                let at = b.ptr_offset(dst, 8 * k);
                let v = b.load(Ty::I64, at);

                sum.add(b, Ty::I64, v);
            }
        }

        sum.finish(b);
    }));
}

/// A struct is often copied right after its fields were written, and a load over two stores
/// waits for both: 12 bytes (three `float32`s) move 4 at a time and 6 (three `u16`s) 2 at a time,
/// with no 8-byte or overlapping move.
#[test]
fn a_short_copy_reads_no_more_than_a_field_at_once() {
    for (size, load, count) in [(12, "movss", 3), (6, "movzwl", 3)] {
        let p = main_only(move |b, _| {
            let src = b.alloca(16, 16);
            let dst = b.alloca(16, 16);

            b.copy(dst, src, size);
            let zero = b.iconst(Ty::I64, 0);

            b.ret(vec![zero]);
        });
        let linux = Target::new(TargetOs::Linux, TargetCpu::X64);
        let text = test_support::direct::build(Input::Program(p), linux, Via::TextAsm).unwrap();
        let text = std::fs::read_to_string(text).unwrap();
        let loads = |name: &str| {
            text.lines()
                .filter_map(|line| line.trim().split_once('\t'))
                .filter(|(op, rest)| *op == name && !rest.starts_with('%'))
                .count()
        };

        assert_eq!(loads(load), count, "{size}: {text}");
        assert_eq!(loads("movsd"), 0, "{size}: {text}");
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn bit_counts_byte_swaps_and_overflow_checks() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);

        for ty in INTS {
            for &x in &edges(ty) {
                let xc = b.iconst(ty, mask(ty, x));
                let a = opaque(b, ty, xc);
                let width = b.iconst(Ty::I64, u64::from(bits(ty)));

                for op in [
                    Intrinsic::Popcount,
                    Intrinsic::Ctlz,
                    Intrinsic::Cttz,
                    Intrinsic::Bswap,
                ] {
                    let r = b.intrinsic(op, vec![a, width], &[ty]).get(0);

                    sum.add(b, ty, r);
                }

                let bytes = b.iconst(Ty::I64, u64::from(bits(ty) / 8));

                // Small second operands: the interpreter's 64-bit unsigned product check
                // overflows its own 128-bit arithmetic for two large ones.
                for &y in &edges(ty)[..5] {
                    let yc = b.iconst(ty, mask(ty, y));
                    let c = opaque(b, ty, yc);

                    for op in [
                        Intrinsic::SAddOverflow,
                        Intrinsic::UAddOverflow,
                        Intrinsic::SSubOverflow,
                        Intrinsic::USubOverflow,
                        Intrinsic::SMulOverflow,
                        Intrinsic::UMulOverflow,
                    ] {
                        let r = b.intrinsic(op, vec![a, c, bytes], &[Ty::I8]).get(0);

                        sum.add(b, Ty::I8, r);
                    }
                }
            }
        }

        for (x, y) in [
            (3u64, 5u64),
            (u64::MAX, u64::MAX),
            (1 << 63, 6),
            (0x1234_5678_9abc_def0, 0xfedc_ba98),
        ] {
            let xc = b.iconst(Ty::I64, x);
            let yc = b.iconst(Ty::I64, y);
            let a = opaque(b, Ty::I64, xc);
            let c = opaque(b, Ty::I64, yc);
            let r = b.intrinsic(Intrinsic::MulWide, vec![a, c], &[Ty::I64, Ty::I64]);

            sum.add(b, Ty::I64, r.get(0));
            sum.add(b, Ty::I64, r.get(1));
        }

        sum.finish(b);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn memory_intrinsics_and_atomics() {
    check(main_only(|b, _| {
        let sum = Sum::new(b);
        let s1 = b.slot(64, 16);
        let s2 = b.slot(64, 16);
        let p = b.slot_addr(s1);
        let q = b.slot_addr(s2);
        let n = b.iconst(Ty::I64, 64);
        let byte = b.iconst(Ty::I32, 0x5a);

        b.intrinsic(Intrinsic::Memset, vec![p, byte, n], &[]);
        b.intrinsic(Intrinsic::Memcpy, vec![q, p, n], &[]);

        let r = b
            .intrinsic(Intrinsic::Memcmp, vec![p, q, n], &[Ty::I16])
            .get(0);

        sum.add(b, Ty::I16, r);

        let one = b.iconst(Ty::I8, 1);

        b.store(Ty::I8, q, one);

        for (x, y) in [(p, q), (q, p)] {
            let r = b
                .intrinsic(Intrinsic::Memcmp, vec![x, y, n], &[Ty::I16])
                .get(0);

            sum.add(b, Ty::I16, r);
        }

        for ty in INTS {
            let start = b.iconst(ty, mask(ty, 0x1234_5678_9abc_def0));

            b.store(ty, p, start);

            for op in [
                AtomicOp::Add,
                AtomicOp::Sub,
                AtomicOp::And,
                AtomicOp::Or,
                AtomicOp::Xor,
                AtomicOp::Xchg,
            ] {
                let v = b.iconst(ty, mask(ty, 0x0f0f_0f0f_0f0f_0f37));
                let w = b.iconst(Ty::I64, u64::from(bits(ty) / 8));
                let old = b
                    .intrinsic(Intrinsic::AtomicRmw(op, 4), vec![p, v, w], &[ty])
                    .get(0);

                sum.add(b, ty, old);

                let now = b.load(ty, p);

                sum.add(b, ty, now);
            }

            let now = b.load(ty, p);
            let new = b.iconst(ty, 77);

            let w = b.iconst(Ty::I64, u64::from(bits(ty) / 8));

            for expected in [now, new] {
                let r = b.intrinsic(
                    Intrinsic::CompareAndSwap,
                    vec![p, expected, new, w],
                    &[Ty::I8, ty],
                );

                sum.add(b, Ty::I8, r.get(0));
                sum.add(b, ty, r.get(1));
            }
        }

        for &x in &FLOATS[..9] {
            let xc = b.fconst(Ty::F64, x);
            let a = opaque(b, Ty::F64, xc);

            for op in [
                Intrinsic::Sqrt,
                Intrinsic::Fabs,
                Intrinsic::Floor,
                Intrinsic::Ceil,
                Intrinsic::Trunc,
                Intrinsic::Round,
            ] {
                let r = b.intrinsic(op, vec![a], &[Ty::F64]).get(0);

                sum.add(b, Ty::F64, r);
            }
        }

        sum.finish(b);
    }));
}

#[test]
fn a_division_by_zero_stops_the_program() {
    let p = main_only(|b, _| {
        let x = b.iconst(Ty::I64, 7);
        let z = b.iconst(Ty::I64, 0);
        let z = opaque(b, Ty::I64, z);
        let r = b.bin(BinOp::SDiv, Ty::I64, x, z);

        b.ret(vec![r]);
    });
    let ran = run(Input::Program(p), Target::host(), Via::TextAsm).unwrap();

    // A trap is a signal on Unix, and the status of an illegal instruction on Windows.
    let trapped = cfg!(windows).then_some(0xc000_001d_u32 as i32);

    assert_eq!(ran.status, trapped, "the check traps: {ran:?}");
}

#[test]
fn a_null_load_is_checked() {
    let p = main_only(|b, _| {
        let z = b.iconst(Ty::Ptr, 8);
        let z = opaque(b, Ty::Ptr, z);
        let r = b.load(Ty::I64, z);

        b.ret(vec![r]);
    });
    let mut p = p;

    for f in p.funcs.iter_mut().flatten() {
        f.null_checks = true;
    }

    let linux = Target::new(TargetOs::Linux, TargetCpu::X64);
    let text = test_support::direct::build(Input::Program(p), linux, Via::TextAsm).unwrap();
    let text = std::fs::read_to_string(text).unwrap();

    assert!(text.contains("cmpq\t$4096,"), "{text}");
    assert!(text.contains("ud2"), "{text}");
}

/// `UMulOverflow` of two 64-bit values whose product needs more than 127 bits. The interpreter
/// multiplied the operands as `i128`, which overflowed (a panic in a debug build); the product of
/// `u64::MAX * u64::MAX` does overflow 64 bits, so the answer is 1, which the native code and the
/// interpreter (now in `u128`) both give.
#[test]
fn an_unsigned_product_check_of_two_large_operands_overflows_cleanly() {
    let p = || {
        main_only(|b, _| {
            let x = b.iconst(Ty::I64, u64::MAX);
            let a = opaque(b, Ty::I64, x);
            let c = opaque(b, Ty::I64, x);
            let width = b.iconst(Ty::I64, 8);
            let r = b
                .intrinsic(Intrinsic::UMulOverflow, vec![a, c, width], &[Ty::I8])
                .get(0);
            let r = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, r);

            b.ret(vec![r]);
        })
    };
    let ran = run(Input::Program(p()), Target::host(), Via::TextAsm).unwrap();

    assert_eq!(ran.stdout, "1\n");
    assert_eq!(test_support::direct::interp_output(&p()).unwrap(), "1\n");
}

/// A by-value aggregate of 7 bytes whose last byte is the last of a mapped page, before a page
/// with no access: its register piece is read byte-exact (`load_bytes`), or the call faults.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn an_odd_sized_aggregate_is_not_read_past_its_end() {
    use jaic::ir::{AggLayout, CAbi, Foreign, ForeignId};

    let seven = AggLayout {
        size: 7,
        align: 1,
        member_align: 1,
        fields: (0..7).map(|i| (i, Ty::I8)).collect(),
    };
    let c_sig = |params: &[Ty], returns: &[Ty], abi: Option<CAbi>| Sig {
        params: params.to_vec(),
        returns: returns.to_vec(),
        conv: Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: abi.map(Box::new),
    };
    let takes_seven = c_sig(
        &[Ty::Ptr],
        &[Ty::I64],
        Some(CAbi {
            params: vec![Some(seven)],
            ..CAbi::default()
        }),
    );
    let callee_sig = takes_seven.clone();
    let sum: Body = Box::new(move |b, _| {
        let p = b.param(0);
        let mut total = b.iconst(Ty::I64, 0);

        for k in 0..7 {
            let at = b.ptr_offset(p, k);
            let byte = b.load(Ty::I8, at);
            let wide = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, byte);

            total = b.bin(BinOp::Add, Ty::I64, total, wide);
        }

        b.ret(vec![total]);
    });
    let main: Body = Box::new(move |b, ids| {
        let (mmap, mprotect) = (ForeignId(0), ForeignId(1));
        let args = [0u64, 8192, 3, 0x22, u64::MAX, 0]
            .iter()
            .zip([Ty::Ptr, Ty::I64, Ty::I32, Ty::I32, Ty::I32, Ty::I64])
            .map(|(&v, ty)| {
                b.iconst(
                    ty,
                    if ty == Ty::I32 {
                        v & 0xffff_ffff
                    } else {
                        v
                    },
                )
            })
            .collect();
        let page = b.call(Callee::Foreign(mmap), args, &[Ty::Ptr]).get(0);
        let guard = b.ptr_offset(page, 4096);
        let len = b.iconst(Ty::I64, 4096);
        let none = b.iconst(Ty::I32, 0);

        b.call(
            Callee::Foreign(mprotect),
            vec![guard, len, none],
            &[Ty::I32],
        );

        let obj = b.ptr_offset(page, 4096 - 7);

        for k in 0..7u64 {
            let at = b.ptr_offset(obj, k);
            let v = b.iconst(Ty::I8, k + 1);

            b.store(Ty::I8, at, v);
        }

        let r = b.call(Callee::Func(ids[0]), vec![obj], &[Ty::I64]).get(0);

        b.ret(vec![r]);
    });
    let mut p = program(vec![
        ("sum7", callee_sig, sum),
        ("main", sig(&[], &[Ty::I64]), main),
    ]);

    for (name, sig) in [
        (
            "mmap",
            c_sig(
                &[Ty::Ptr, Ty::I64, Ty::I32, Ty::I32, Ty::I32, Ty::I64],
                &[Ty::Ptr],
                None,
            ),
        ),
        (
            "mprotect",
            c_sig(&[Ty::Ptr, Ty::I64, Ty::I32], &[Ty::I32], None),
        ),
    ] {
        p.foreigns.push(Foreign {
            symbol: name.into(),
            library: None,
            sig,
            is_data: false,
        });
    }

    let ran = run(Input::Program(p), Target::host(), Via::TextAsm).unwrap();

    assert_eq!(
        (ran.status, ran.stdout.as_str()),
        (Some(0), "28\n"),
        "{ran:?}"
    );
}

/// The 128-bit operations the lowering does itself (multiplication, shifts, the overflow check of
/// a product) and those it calls the runtime for (division, remainder), on edge values.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn wide_integers_multiply_shift_divide_and_check_products() {
    use jaic::ir::{WideIntArith, WideIntOp};

    const VALUES: [(u64, u64); 9] = [
        (0, 0),
        (1, 0),
        (u64::MAX, 0),
        (0, 1),
        (u64::MAX, u64::MAX),
        (0, 1 << 63),
        (u64::MAX, u64::MAX >> 1),
        (0x1234_5678_9abc_def0, 0x0fed_cba9),
        (5, 1 << 62),
    ];

    check(main_only(|b, _| {
        let sum = Sum::new(b);
        let slot = |b: &mut Builder, (lo, hi): (u64, u64)| {
            let s = b.slot(16, 16);
            let p = b.slot_addr(s);
            let l = b.iconst(Ty::I64, lo);
            let h = b.iconst(Ty::I64, hi);
            let at = b.ptr_offset(p, 8);

            b.store(Ty::I64, p, l);
            b.store(Ty::I64, at, h);
            p
        };
        let fold = |b: &mut Builder, sum: &Sum, p: Val| {
            for k in [0, 8] {
                let at = b.ptr_offset(p, k);
                let v = b.load(Ty::I64, at);

                sum.add(b, Ty::I64, v);
            }
        };

        for &x in &VALUES {
            for &y in &VALUES {
                let (a, c) = (slot(b, x), slot(b, y));

                for signed in [true, false] {
                    let op = WideIntOp::Overflows(WideIntArith::Mul);
                    let r = b
                        .intrinsic(Intrinsic::WideInt(op, signed), vec![a, c], &[Ty::I8])
                        .get(0);

                    sum.add(b, Ty::I8, r);

                    let d = slot(b, (0, 0));

                    b.intrinsic(
                        Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Mul), signed),
                        vec![d, a, c],
                        &[],
                    );
                    fold(b, &sum, d);

                    if y != (0, 0) {
                        for arith in [WideIntArith::Div, WideIntArith::Rem] {
                            b.intrinsic(
                                Intrinsic::WideInt(WideIntOp::Arith(arith), signed),
                                vec![d, a, c],
                                &[],
                            );
                            fold(b, &sum, d);
                        }
                    }
                }
            }

            for n in [0u64, 1, 63, 64, 65, 127, 128, 300] {
                let a = slot(b, x);
                let amount = b.iconst(Ty::I64, n);

                for (op, signed) in [
                    (WideIntOp::Shl, false),
                    (WideIntOp::Shr, false),
                    (WideIntOp::Shr, true),
                ] {
                    let d = slot(b, (0, 0));

                    b.intrinsic(Intrinsic::WideInt(op, signed), vec![d, a, amount], &[]);
                    fold(b, &sum, d);
                }
            }
        }

        sum.finish(b);
    }));
}

/// An x87 `long double` result (System V returns it in `st(0)`): the callee loads it with
/// `fldt` from the memory its IR out-pointer names, the caller stores it with `fstpt` through
/// its own out-pointer, so the 10 bytes make the round trip.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn an_x87_result_goes_through_st0() {
    use jaic::ir::{AggLayout, CAbi};

    let x87 = AggLayout {
        size: 16,
        align: 16,
        member_align: 16,
        fields: vec![(0, Ty::F80)],
    };
    let ret_sig = Sig {
        params: vec![Ty::Ptr],
        returns: vec![],
        conv: Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: Some(Box::new(CAbi {
            params: vec![None],
            ret: Some(x87),
            ..CAbi::default()
        })),
    };
    let callee_sig = ret_sig.clone();
    // -1.5: significand 0xc000.., sign and exponent 0xbfff.
    let callee: Body = Box::new(|b, _| {
        let out = b.param(0);
        let significand = b.iconst(Ty::I64, 0xc000_0000_0000_0000);
        let sign_exponent = b.iconst(Ty::I16, 0xbfff);
        let at = b.ptr_offset(out, 8);

        b.store(Ty::I64, out, significand);
        b.store(Ty::I16, at, sign_exponent);
        b.ret(vec![]);
    });
    let main: Body = Box::new(|b, ids| {
        let s = b.slot(16, 16);
        let out = b.slot_addr(s);

        b.zero(out, 16);
        b.call(Callee::Func(ids[0]), vec![out], &[]);

        let low = b.load(Ty::I64, out);
        let at = b.ptr_offset(out, 8);
        let high = b.load(Ty::I16, at);
        let high = b.conv(ConvOp::ZExt, Ty::I16, Ty::I64, high);
        let r = b.bin(BinOp::Xor, Ty::I64, low, high);

        b.ret(vec![r]);
    });
    let p = program(vec![
        ("minus_one_and_a_half", callee_sig, callee),
        ("main", sig(&[], &[Ty::I64]), main),
    ]);
    let text = test_support::direct::build(Input::Program(p.clone()), Target::host(), Via::TextAsm)
        .unwrap();
    let text = std::fs::read_to_string(text).unwrap();

    assert!(
        text.contains("fldt\t") && text.contains("fstpt\t"),
        "{text}"
    );
    check(p);
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn compares_branch_directly_with_nan_and_narrow_operands() {
    // Each compare's only use is a branch, so it is made at the branch: the taken branches, in
    // order, fold into the result (times 3 plus the bit, so every one counts).
    check(main_only(|b, _| {
        let slot = b.slot(8, 8);
        let acc = b.slot_addr(slot);
        let zero = b.iconst(Ty::I64, 0);

        b.store(Ty::I64, acc, zero);

        let float_ops = [
            CmpOp::FEq,
            CmpOp::FNe,
            CmpOp::FLt,
            CmpOp::FLe,
            CmpOp::FGt,
            CmpOp::FGe,
        ];
        let int_ops = [
            CmpOp::Eq,
            CmpOp::Ne,
            CmpOp::SLt,
            CmpOp::SLe,
            CmpOp::SGt,
            CmpOp::SGe,
            CmpOp::ULt,
            CmpOp::ULe,
            CmpOp::UGt,
            CmpOp::UGe,
        ];
        let mut cases: Vec<(CmpOp, Ty, u64, u64)> = Vec::new();

        for op in float_ops {
            for (x, y) in [
                (1.0, 2.0),
                (2.0, 1.0),
                (1.0, 1.0),
                (f64::NAN, 1.0),
                (1.0, f64::NAN),
            ] {
                cases.push((op, Ty::F64, f64::to_bits(x), f64::to_bits(y)));
            }
        }

        for op in int_ops {
            for ty in [Ty::I8, Ty::I64] {
                for (x, y) in [(1, 2), (2, 1), (1, 1), (0xff, 1), (1, 0xff)] {
                    cases.push((op, ty, x, y));
                }
            }
        }

        for (op, ty, x, y) in cases {
            let (l, r) = if ty == Ty::F64 {
                (
                    b.fconst(ty, f64::from_bits(x)),
                    b.fconst(ty, f64::from_bits(y)),
                )
            } else {
                (b.iconst(ty, x), b.iconst(ty, y))
            };
            let c = b.cmp(op, ty, l, r);
            let (yes, no, join) = (b.new_block(), b.new_block(), b.new_block());

            b.branch(c, yes, no);

            for (block, bit) in [(yes, 1), (no, 0)] {
                b.switch_to(block);

                let v = b.load(Ty::I64, acc);
                let three = b.iconst(Ty::I64, 3);
                let shifted = b.bin(BinOp::Mul, Ty::I64, v, three);
                let one = b.iconst(Ty::I64, bit);
                let next = b.bin(BinOp::Add, Ty::I64, shifted, one);

                b.store(Ty::I64, acc, next);
                b.jump(join);
            }

            b.switch_to(join);
        }

        let r = b.load(Ty::I64, acc);

        b.ret(vec![r]);
    }));
}

/// A 32-bit operation clears the upper half of its register, and a multiplication by one changes
/// nothing, so neither is followed or written as an instruction of its own.
#[test]
fn operations_that_need_no_second_instruction_get_none() {
    let p = program(vec![
        (
            "mix",
            sig(&[Ty::I32], &[Ty::I32]),
            Box::new(|b, _| {
                let mut v = b.param(0);

                for op in [
                    BinOp::Add,
                    BinOp::Sub,
                    BinOp::Mul,
                    BinOp::And,
                    BinOp::Or,
                    BinOp::Xor,
                ] {
                    let seven = b.iconst(Ty::I32, 7);
                    let other = b.param(0);

                    v = b.bin(op, Ty::I32, v, seven);
                    v = b.bin(op, Ty::I32, v, other);
                }

                for op in [BinOp::Shl, BinOp::LShr] {
                    let three = b.iconst(Ty::I32, 3);

                    v = b.bin(op, Ty::I32, v, three);
                }

                let one = b.iconst(Ty::I64, 1);
                let wide = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, v);
                let same = b.bin(BinOp::Mul, Ty::I64, wide, one);
                let out = b.conv(ConvOp::Trunc, Ty::I64, Ty::I32, same);

                b.ret(vec![out]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                let seven = b.iconst(Ty::I32, 7);
                let x = opaque(b, Ty::I32, seven);
                let r = b.call(Callee::Func(ids[0]), vec![x], &[Ty::I32]);
                let wide = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, r.get(0));

                b.ret(vec![wide]);
            }),
        ),
    ]);

    check(p.clone());
    let linux = Target::new(TargetOs::Linux, TargetCpu::X64);
    let text = test_support::direct::build(Input::Program(p.clone()), linux, Via::TextAsm).unwrap();
    let text = std::fs::read_to_string(text).unwrap();
    // The function with the operations.
    let mix = text.split(".type ").find(|f| f.contains("addl")).unwrap();
    let mix = &mix[..mix.find("\tret").unwrap()];
    // `movl %eax, %eax` and its like: the zero-extension a 32-bit operation has already done.
    let again = mix
        .lines()
        .filter(|l| {
            l.trim()
                .strip_prefix("movl\t")
                .and_then(|rest| rest.split_once(", "))
                .is_some_and(|(from, to)| from == to)
        })
        .count();

    // Only the truncation back to 32 bits extends.
    assert!(again <= 1, "{again} redundant extensions:\n{mix}");
    assert!(!mix.contains("imulq\t$1,"), "{mix}");
}
