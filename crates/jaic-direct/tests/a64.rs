//! Ours: the arm64 lowering. Hand-built programs through `same_as_interp` on arm64 Linux with the
//! text emitters (under `qemu-aarch64`, linked by `aarch64-linux-gnu-gcc`), one per group of
//! instructions, each folding many results into the one integer it returns; what the lowering
//! refuses; and the Apple and Windows flavours as text snapshots assembled by `clang --target`.
use jaic::ir::{
    AtomicOp, BinOp, BlockId, Builder, Callee, CmpOp, Conv, ConvOp, Foreign, ForeignId, FuncId,
    Global, GlobalId, Intrinsic, ORDER_ACQUIRE, ORDER_RELAXED, ORDER_RELEASE, ORDER_SEQ_CST,
    Program, Sig, Term, Ty, UnOp,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via};

mod a64_common;

use a64_common::{Body, arm64, check, fold, folded, main_only, program, program_with, sig};

const INTS: [Ty; 4] = [Ty::I8, Ty::I16, Ty::I32, Ty::I64];

/// Interesting operands of `ty`: zero, one, the extremes and some ordinary values.
fn samples(ty: Ty) -> Vec<u64> {
    let bits = match ty {
        Ty::I8 => 8,
        Ty::I16 => 16,
        Ty::I32 => 32,
        _ => 64,
    };
    let mask = if bits == 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    };
    let min = 1u64 << (bits - 1);

    [
        0,
        1,
        2,
        3,
        7,
        mask,
        mask - 1,
        min,
        min - 1,
        0x5a5a_5a5a_5a5a_5a5a,
        100,
        0xfedc_ba98_7654_3210,
    ]
    .iter()
    .map(|v| v & mask)
    .collect()
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn constants_of_every_type() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            for v in samples(ty) {
                out.push((ty, b.iconst(ty, v)));
            }
        }

        for v in [
            0.0,
            -0.0,
            1.5,
            -2.25,
            1e300,
            f64::MIN_POSITIVE,
            std::f64::consts::PI,
        ] {
            out.push((Ty::F64, b.fconst(Ty::F64, v)));
            out.push((Ty::F32, b.fconst(Ty::F32, v)));
        }

        out
    }));
}

fn binops(ops: &[BinOp], tys: &[Ty], pairs: impl Fn(Ty) -> Vec<(u64, u64)> + 'static) -> Program {
    let ops = ops.to_vec();
    let tys = tys.to_vec();

    folded(move |b| {
        let mut out = Vec::new();

        for &ty in &tys {
            for (x, y) in pairs(ty) {
                for &op in &ops {
                    let a = b.iconst(ty, x);
                    let c = b.iconst(ty, y);

                    out.push((ty, b.bin(op, ty, a, c)));
                }
            }
        }

        out
    })
}

fn all_pairs(ty: Ty) -> Vec<(u64, u64)> {
    let s = samples(ty);

    s.iter()
        .flat_map(|&x| s.iter().map(move |&y| (x, y)))
        .collect()
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn add_sub_mul_and_bitwise_wrap_at_every_width() {
    check(binops(
        &[
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::And,
            BinOp::Or,
            BinOp::Xor,
        ],
        &INTS,
        all_pairs,
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn divisions_and_remainders_including_min_by_minus_one() {
    check(binops(
        &[BinOp::SDiv, BinOp::UDiv, BinOp::SRem, BinOp::URem],
        &INTS,
        |ty| all_pairs(ty).into_iter().filter(|&(_, y)| y != 0).collect(),
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn shifts_are_total_and_rotates_wrap() {
    check(binops(
        &[
            BinOp::Shl,
            BinOp::LShr,
            BinOp::AShr,
            BinOp::Rotl,
            BinOp::Rotr,
        ],
        &INTS,
        |ty| {
            let mask = match ty {
                Ty::I8 => 0xff,
                Ty::I16 => 0xffff,
                Ty::I32 => 0xffff_ffff,
                _ => u64::MAX,
            };

            samples(ty)
                .into_iter()
                .flat_map(|x| {
                    [
                        0, 1, 3, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 200, mask,
                    ]
                    .map(move |n| (x, n & mask))
                })
                .collect()
        },
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn integer_compares_at_every_width() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            let s = samples(ty);

            for &x in &s {
                for &y in &s[..6] {
                    for op in [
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
                    ] {
                        let a = b.iconst(ty, x);
                        let c = b.iconst(ty, y);

                        out.push((Ty::I8, b.cmp(op, ty, a, c)));
                    }
                }
            }
        }

        out
    }));
}

const FLOATS: [f64; 9] = [
    0.0,
    -0.0,
    1.0,
    -1.5,
    2.5,
    1e20,
    -3e-5,
    f64::INFINITY,
    f64::NAN,
];

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn float_arithmetic_compares_and_negation() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in [Ty::F32, Ty::F64] {
            for &x in &FLOATS {
                for &y in &FLOATS {
                    let a = b.fconst(ty, x);
                    let c = b.fconst(ty, y);

                    for op in [BinOp::FAdd, BinOp::FSub, BinOp::FMul, BinOp::FDiv] {
                        out.push((ty, b.bin(op, ty, a, c)));
                    }

                    for op in [
                        CmpOp::FEq,
                        CmpOp::FNe,
                        CmpOp::FLt,
                        CmpOp::FLe,
                        CmpOp::FGt,
                        CmpOp::FGe,
                    ] {
                        out.push((Ty::I8, b.cmp(op, ty, a, c)));
                    }
                }

                let a = b.fconst(ty, x);

                out.push((ty, b.un(UnOp::FNeg, ty, a)));
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn negation_and_not() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            for v in samples(ty) {
                let a = b.iconst(ty, v);

                out.push((ty, b.un(UnOp::Neg, ty, a)));
                out.push((ty, b.un(UnOp::Not, ty, a)));
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn integer_conversions() {
    check(folded(|b| {
        let mut out = Vec::new();

        for from in INTS {
            for v in samples(from) {
                for to in INTS {
                    let a = b.iconst(from, v);
                    let op = match to.numeric_size().cmp(&from.numeric_size()) {
                        std::cmp::Ordering::Less => ConvOp::Trunc,
                        std::cmp::Ordering::Greater => ConvOp::SExt,
                        std::cmp::Ordering::Equal => continue,
                    };

                    out.push((to, b.conv(op, from, to, a)));

                    if op == ConvOp::SExt {
                        let a = b.iconst(from, v);

                        out.push((to, b.conv(ConvOp::ZExt, from, to, a)));
                    }
                }
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn float_conversions_saturate_and_round_once() {
    check(folded(|b| {
        let mut out = Vec::new();
        let values = [
            0.0,
            -0.0,
            0.5,
            -0.7,
            1.0,
            127.9,
            128.0,
            -128.5,
            -129.0,
            255.5,
            256.0,
            40000.0,
            -40000.0,
            3e9,
            -3e9,
            1e19,
            -1e19,
            1e30,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];

        for from in [Ty::F32, Ty::F64] {
            for &v in &values {
                for to in INTS {
                    for op in [ConvOp::FToS, ConvOp::FToU] {
                        let a = b.fconst(from, v);

                        out.push((to, b.conv(op, from, to, a)));
                    }
                }

                let a = b.fconst(from, v);
                let (op, to) = if from == Ty::F32 {
                    (ConvOp::FExt, Ty::F64)
                } else {
                    (ConvOp::FTrunc, Ty::F32)
                };

                out.push((to, b.conv(op, from, to, a)));
            }
        }

        for from in INTS {
            for v in samples(from) {
                for to in [Ty::F32, Ty::F64] {
                    for op in [ConvOp::SToF, ConvOp::UToF] {
                        let a = b.iconst(from, v);

                        out.push((to, b.conv(op, from, to, a)));
                    }
                }
            }
        }

        // A 64-bit integer whose low bits decide an f32 tie: rounding through f64 would differ.
        let a = b.iconst(Ty::I64, 0x2000_0010_0000_0001);

        out.push((Ty::F32, b.conv(ConvOp::SToF, Ty::I64, Ty::F32, a)));

        let a = b.iconst(Ty::I32, 0x4049_0fdb);

        out.push((Ty::F32, b.conv(ConvOp::Bitcast, Ty::I32, Ty::F32, a)));

        let a = b.fconst(Ty::F64, -2.5);

        out.push((Ty::I64, b.conv(ConvOp::Bitcast, Ty::F64, Ty::I64, a)));
        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn loads_and_stores_of_every_type_through_slots_and_offsets() {
    check(folded(|b| {
        let mut out = Vec::new();
        let s = b.slot(64, 16);
        let base = b.slot_addr(s);
        let tys = [Ty::I8, Ty::I16, Ty::I32, Ty::I64, Ty::F32, Ty::F64, Ty::Ptr];

        for (i, ty) in tys.into_iter().enumerate() {
            let off = b.iconst(Ty::I64, 8 * i as u64);
            let p = b.ptr_add(base, off);
            let v = match ty {
                Ty::F32 | Ty::F64 => b.fconst(ty, -1.25 * i as f64),
                Ty::Ptr => base,
                _ => b.iconst(ty, 0xf1e2_d3c4_b5a6_9788 >> i),
            };

            b.store(ty, p, v);
        }

        for (i, ty) in tys.into_iter().enumerate() {
            let off = b.iconst(Ty::I64, 8 * i as u64);
            let p = b.ptr_add(base, off);
            let v = b.load(ty, p);

            if ty == Ty::Ptr {
                let eq = b.cmp(CmpOp::Eq, Ty::Ptr, v, base);

                out.push((Ty::I8, eq));
            } else {
                out.push((ty, v));
            }
        }

        // A big frame: slots past what a load's displacement reaches.
        let big = b.slot(40_000, 8);
        let bp = b.slot_addr(big);
        let off = b.iconst(Ty::I64, 39_992);
        let far = b.ptr_add(bp, off);
        let x = b.iconst(Ty::I64, 99);

        b.store(Ty::I64, far, x);
        out.push((Ty::I64, b.load(Ty::I64, far)));
        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn copies_and_zeroes_of_every_size_class() {
    check(folded(|b| {
        let mut out = Vec::new();

        for size in [1u64, 3, 8, 15, 16, 40, 127, 128, 200, 1000, 70_000] {
            let src = b.slot(size + 8, 8);
            let dst = b.slot(size + 8, 8);
            let sp = b.slot_addr(src);
            let dp = b.slot_addr(dst);
            let pattern = b.iconst(Ty::I8, 0x5c);
            let len = b.iconst(Ty::I64, size + 8);

            b.intrinsic(Intrinsic::Memset, vec![sp, pattern, len], &[]);

            let zero = b.iconst(Ty::I8, 0x11);

            b.intrinsic(Intrinsic::Memset, vec![dp, zero, len], &[]);
            b.copy(dp, sp, size);

            // The byte after the copy is untouched, the last copied one is the pattern.
            for at in [0, size - 1, size] {
                let o = b.iconst(Ty::I64, at);
                let p = b.ptr_add(dp, o);

                out.push((Ty::I8, b.load(Ty::I8, p)));
            }

            b.zero(dp, size);

            for at in [0, size - 1, size] {
                let o = b.iconst(Ty::I64, at);
                let p = b.ptr_add(dp, o);

                out.push((Ty::I8, b.load(Ty::I8, p)));
            }
        }

        out
    }));
}

fn global(name: &str, init: Vec<u8>, read_only: bool) -> Global {
    Global {
        name: name.into(),
        size: init.len() as u64,
        align: 8,
        init,
        relocs: Vec::new(),
        read_only,
        export: None,
        section: None,
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn globals_are_read_and_written() {
    let mut p = Program::default();
    let table = p.add_global(global("table", (1..=32u8).collect::<Vec<u8>>(), true));
    let counter = p.add_global(global("counter", vec![0; 8], false));
    let p = program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let t = b.global_addr(table);
                let c = b.global_addr(counter);
                let mut vals = Vec::new();

                for i in [0u64, 8, 24] {
                    let o = b.iconst(Ty::I64, i);
                    let a = b.ptr_add(t, o);

                    vals.push((Ty::I64, b.load(Ty::I64, a)));
                }

                let v = b.iconst(Ty::I64, 41);

                b.store(Ty::I64, c, v);
                let x = b.load(Ty::I64, c);
                let one = b.iconst(Ty::I64, 1);
                let y = b.bin(BinOp::Add, Ty::I64, x, one);

                b.store(Ty::I64, c, y);
                vals.push((Ty::I64, b.load(Ty::I64, c)));

                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        )],
    );

    check(p);
    let _: GlobalId = table;
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn calls_with_stack_arguments_floats_and_several_results() {
    // 10 integers and 10 floats: two of each on the stack.
    let mut params = vec![Ty::I64; 10];

    params.extend([Ty::F64; 10]);
    check(program(vec![
        (
            "many",
            sig(&params, &[Ty::I64, Ty::F64, Ty::I32, Ty::F32]),
            Box::new(|b, _| {
                let mut acc = b.iconst(Ty::I64, 0);

                for i in 0..10 {
                    let k = b.iconst(Ty::I64, 3);
                    let m = b.bin(BinOp::Mul, Ty::I64, acc, k);
                    let p = b.param(i);

                    acc = b.bin(BinOp::Add, Ty::I64, m, p);
                }

                let mut f = b.fconst(Ty::F64, 0.0);

                for i in 10..20 {
                    let half = b.fconst(Ty::F64, 0.5);
                    let m = b.bin(BinOp::FMul, Ty::F64, f, half);
                    let p = b.param(i);

                    f = b.bin(BinOp::FAdd, Ty::F64, m, p);
                }

                let small = b.conv(ConvOp::Trunc, Ty::I64, Ty::I32, acc);
                let fs = b.conv(ConvOp::FTrunc, Ty::F64, Ty::F32, f);

                b.ret(vec![acc, f, small, fs]);
            }),
        ),
        (
            "three",
            sig(&[Ty::I64], &[Ty::I64, Ty::I64, Ty::I64, Ty::I64]),
            Box::new(|b, _| {
                let p = b.param(0);
                let one = b.iconst(Ty::I64, 1);
                let a = b.bin(BinOp::Add, Ty::I64, p, one);
                let c = b.bin(BinOp::Add, Ty::I64, a, one);
                let d = b.bin(BinOp::Mul, Ty::I64, c, c);

                b.ret(vec![p, a, c, d]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                let mut args = Vec::new();

                for i in 0..10u64 {
                    args.push(b.iconst(Ty::I64, i * 7 + 1));
                }

                for i in 0..10 {
                    args.push(b.fconst(Ty::F64, f64::from(i) * 1.25 - 3.0));
                }

                let r = b.call(
                    Callee::Func(ids[0]),
                    args,
                    &[Ty::I64, Ty::F64, Ty::I32, Ty::F32],
                );
                let mut vals = vec![
                    (Ty::I64, r.get(0)),
                    (Ty::F64, r.get(1)),
                    (Ty::I32, r.get(2)),
                    (Ty::F32, r.get(3)),
                ];
                let x = b.iconst(Ty::I64, 5);
                let s = b.call(Callee::Func(ids[1]), vec![x], &[Ty::I64; 4]);

                for i in 0..4 {
                    vals.push((Ty::I64, s.get(i)));
                }

                let v = fold(b, &vals);

                b.ret(vec![v]);
            }),
        ),
    ]));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn indirect_foreign_and_recursive_calls() {
    let mut p = Program::default();
    let labs = ForeignId(p.foreigns.len() as u32);

    p.foreigns.push(Foreign {
        symbol: "labs".into(),
        library: None,
        sig: Sig {
            conv: Conv::C,
            ..sig(&[Ty::I64], &[Ty::I64])
        },
        is_data: false,
    });

    let p = program_with(
        p,
        vec![
            (
                "fib",
                sig(&[Ty::I64], &[Ty::I64]),
                Box::new(|b: &mut Builder, ids: &[FuncId]| {
                    let n = b.param(0);
                    let two = b.iconst(Ty::I64, 2);
                    let small = b.cmp(CmpOp::SLt, Ty::I64, n, two);
                    let base = b.new_block();
                    let rec = b.new_block();

                    b.branch(small, base, rec);
                    b.switch_to(base);
                    b.ret(vec![n]);
                    b.switch_to(rec);
                    let one = b.iconst(Ty::I64, 1);
                    let n1 = b.bin(BinOp::Sub, Ty::I64, n, one);
                    let n2 = b.bin(BinOp::Sub, Ty::I64, n, two);
                    let a = b.call(Callee::Func(ids[0]), vec![n1], &[Ty::I64]).get(0);
                    let c = b.call(Callee::Func(ids[0]), vec![n2], &[Ty::I64]).get(0);
                    let s = b.bin(BinOp::Add, Ty::I64, a, c);

                    b.ret(vec![s]);
                }) as Body,
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(move |b: &mut Builder, ids: &[FuncId]| {
                    let f = b.func_addr(ids[0]);
                    let ten = b.iconst(Ty::I64, 15);
                    let r = b
                        .call(
                            Callee::Indirect(f, Box::new(sig(&[Ty::I64], &[Ty::I64]))),
                            vec![ten],
                            &[Ty::I64],
                        )
                        .get(0);
                    let neg = b.iconst(Ty::I64, (-1234i64) as u64);
                    let a = b.call(Callee::Foreign(labs), vec![neg], &[Ty::I64]).get(0);
                    let v = fold(b, &[(Ty::I64, r), (Ty::I64, a)]);

                    b.ret(vec![v]);
                }) as Body,
            ),
        ],
    );

    check(p);
}

/// `main` switches on `x` over `cases` (value, result) with `default`; returns the results for
/// every `x` in `probe`, folded.
fn switch_program(ty: Ty, cases: Vec<(u64, u64)>, probe: Vec<u64>) -> Program {
    program(vec![
        (
            "pick",
            sig(&[ty], &[Ty::I64]),
            Box::new(move |b, _| {
                let x = b.param(0);
                let blocks: Vec<BlockId> = cases.iter().map(|_| b.new_block()).collect();
                let default = b.new_block();

                b.terminate(Term::Switch {
                    value: x,
                    ty,
                    cases: cases
                        .iter()
                        .zip(&blocks)
                        .map(|(c, &bl)| (c.0, bl))
                        .collect(),
                    default,
                });

                for (c, &bl) in cases.iter().zip(&blocks) {
                    b.switch_to(bl);
                    let r = b.iconst(Ty::I64, c.1);

                    b.ret(vec![r]);
                }

                b.switch_to(default);
                let r = b.iconst(Ty::I64, 999);

                b.ret(vec![r]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b, ids| {
                let mut vals = Vec::new();

                for &x in &probe {
                    let a = b.iconst(ty, x);

                    vals.push((
                        Ty::I64,
                        b.call(Callee::Func(ids[0]), vec![a], &[Ty::I64]).get(0),
                    ));
                }

                let v = fold(b, &vals);

                b.ret(vec![v]);
            }),
        ),
    ])
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn small_switches_compare_in_a_chain() {
    check(switch_program(
        Ty::I32,
        vec![(1, 10), (5, 50), (0xffff_fff0, 70)],
        vec![0, 1, 2, 5, 0xffff_fff0, 0xffff_ffff],
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn large_switches_search_and_reach_wide_values() {
    let cases: Vec<(u64, u64)> = (0..40u64)
        .map(|i| (i * i * 37 + (i % 3) * 0x1_0000_0000, i + 100))
        .collect();
    let mut probe: Vec<u64> = cases.iter().map(|c| c.0).collect();

    probe.extend([3, 4, 5, u64::MAX, 0x1_0000_0001]);
    check(switch_program(Ty::I64, cases, probe));
    check(switch_program(
        Ty::I8,
        (0..12u64).map(|i| (i * 20, i)).collect(),
        (0..=255).step_by(5).collect(),
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn memory_intrinsics_call_the_c_library() {
    check(folded(|b| {
        let mut out = Vec::new();
        let s = b.slot(64, 8);
        let t = b.slot(64, 8);
        let sp = b.slot_addr(s);
        let tp = b.slot_addr(t);
        let len = b.iconst(Ty::I64, 64);
        let byte = b.iconst(Ty::I8, 0x41);

        b.intrinsic(Intrinsic::Memset, vec![sp, byte, len], &[]);
        b.intrinsic(Intrinsic::Memcpy, vec![tp, sp, len], &[]);
        out.push((
            Ty::I16,
            b.intrinsic(Intrinsic::Memcmp, vec![tp, sp, len], &[Ty::I16])
                .get(0),
        ));

        let o = b.iconst(Ty::I64, 9);
        let p = b.ptr_add(tp, o);
        let z = b.iconst(Ty::I8, 0x30);

        b.store(Ty::I8, p, z);
        out.push((
            Ty::I16,
            b.intrinsic(Intrinsic::Memcmp, vec![tp, sp, len], &[Ty::I16])
                .get(0),
        ));
        out.push((
            Ty::I16,
            b.intrinsic(Intrinsic::Memcmp, vec![sp, tp, len], &[Ty::I16])
                .get(0),
        ));
        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn atomics_as_exclusive_pair_loops() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            let s = b.slot(8, 8);
            let p = b.slot_addr(s);
            let w = b.iconst(Ty::I64, ty.numeric_size());
            let start = b.iconst(ty, 40);

            b.intrinsic(
                Intrinsic::AtomicStore(ORDER_RELEASE),
                vec![p, start, w],
                &[],
            );

            for (op, order) in [
                (AtomicOp::Add, ORDER_SEQ_CST),
                (AtomicOp::Sub, ORDER_RELAXED),
                (AtomicOp::Or, ORDER_ACQUIRE),
                (AtomicOp::And, ORDER_RELEASE),
                (AtomicOp::Xor, ORDER_SEQ_CST),
                (AtomicOp::Xchg, ORDER_SEQ_CST),
            ] {
                let v = b.iconst(ty, 0x93);

                out.push((
                    ty,
                    b.intrinsic(Intrinsic::AtomicRmw(op, order), vec![p, v, w], &[ty])
                        .get(0),
                ));
            }

            for old in [0x93u64, 7] {
                let o = b.iconst(ty, old);
                let n = b.iconst(ty, 0x21);
                let r = b.intrinsic(Intrinsic::CompareAndSwap, vec![p, o, n, w], &[Ty::I8, ty]);

                out.push((Ty::I8, r.get(0)));
                out.push((ty, r.get(1)));

                let r = b.intrinsic(
                    Intrinsic::AtomicCas(ORDER_SEQ_CST, ORDER_ACQUIRE),
                    vec![p, o, n, w],
                    &[Ty::I8, ty],
                );

                out.push((Ty::I8, r.get(0)));
                out.push((ty, r.get(1)));
            }

            for op in [
                Intrinsic::AtomicLoad(ORDER_SEQ_CST),
                Intrinsic::AtomicLoad(ORDER_RELAXED),
                Intrinsic::VolatileLoad,
            ] {
                out.push((ty, b.intrinsic(op, vec![p, w], &[ty]).get(0)));
            }

            let v = b.iconst(ty, 5);

            b.intrinsic(Intrinsic::VolatileStore, vec![p, v, w], &[]);
            out.push((ty, b.load(ty, p)));
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn bit_counts_byte_swaps_and_wide_products() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            let n = ty.numeric_size() * 8;

            for v in samples(ty) {
                for op in [
                    Intrinsic::Popcount,
                    Intrinsic::Ctlz,
                    Intrinsic::Cttz,
                    Intrinsic::Bswap,
                ] {
                    let x = b.iconst(ty, v);
                    let bits = b.iconst(ty, n);

                    out.push((ty, b.intrinsic(op, vec![x, bits], &[ty]).get(0)));
                }
            }
        }

        for (x, y) in [
            (3u64, 5u64),
            (u64::MAX, u64::MAX),
            (1 << 63, 6),
            (0x1234_5678_9abc, 0xdead_beef_f00d),
        ] {
            let a = b.iconst(Ty::I64, x);
            let c = b.iconst(Ty::I64, y);
            let r = b.intrinsic(Intrinsic::MulWide, vec![a, c], &[Ty::I64, Ty::I64]);

            out.push((Ty::I64, r.get(0)));
            out.push((Ty::I64, r.get(1)));
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn overflow_checks_at_every_width() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in INTS {
            let width = ty.numeric_size();
            let s = samples(ty);

            for &x in &s {
                for &y in &s[..8] {
                    for op in [
                        Intrinsic::SAddOverflow,
                        Intrinsic::UAddOverflow,
                        Intrinsic::SSubOverflow,
                        Intrinsic::USubOverflow,
                        Intrinsic::SMulOverflow,
                        Intrinsic::UMulOverflow,
                    ] {
                        // The interpreter multiplies in `i128`, which overflows for two
                        // 64-bit operands from 2^63 up.
                        if op == Intrinsic::UMulOverflow && x >= 1 << 63 && y >= 1 << 63 {
                            continue;
                        }

                        let a = b.iconst(Ty::I64, x);
                        let c = b.iconst(Ty::I64, y);
                        let w = b.iconst(Ty::I64, width);

                        out.push((Ty::I8, b.intrinsic(op, vec![a, c, w], &[Ty::I8]).get(0)));
                    }
                }
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn float_intrinsics_inline_and_through_libm() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in [Ty::F32, Ty::F64] {
            for v in [0.0f64, -0.0, 0.5, 1.5, 2.5, -2.5, -0.49, 7.75, 1e10, -3.3] {
                for op in [
                    Intrinsic::Sqrt,
                    Intrinsic::Floor,
                    Intrinsic::Ceil,
                    Intrinsic::Round,
                    Intrinsic::Trunc,
                    Intrinsic::Fabs,
                    Intrinsic::Sin,
                    Intrinsic::Cos,
                ] {
                    // Far from zero, the two C libraries' `sin` and `cos` may round differently.
                    if matches!(op, Intrinsic::Sin | Intrinsic::Cos) && v.abs() > 10.0 {
                        continue;
                    }

                    let x = b.fconst(ty, v);

                    out.push((ty, b.intrinsic(op, vec![x], &[ty]).get(0)));
                }

                let x = b.fconst(ty, v);
                let y = b.fconst(ty, 1.0 / 3.0);
                let z = b.fconst(ty, -0.1);

                out.push((ty, b.intrinsic(Intrinsic::Fma, vec![x, y, z], &[ty]).get(0)));
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn checks_that_pass_and_queries_that_answer_here() {
    check(folded(|b| {
        let i = b.iconst(Ty::I64, 3);
        let n = b.iconst(Ty::I64, 4);

        b.intrinsic(Intrinsic::BoundsCheck, vec![i, n], &[]);

        let (reason, zero) = (b.iconst(Ty::I64, 1), b.iconst(Ty::I64, 0));
        let warn = b.iconst(Ty::I8, 0);

        b.intrinsic(Intrinsic::CheckFailed, vec![reason, zero, zero, warn], &[]);
        b.intrinsic(Intrinsic::Pause, vec![], &[]);

        let x = b.iconst(Ty::I64, 77);
        let kept = b.intrinsic(Intrinsic::BlackBox, vec![x], &[Ty::I64]).get(0);
        let s = b.slot(16, 16);
        let p = b.slot_addr(s);
        let sha = b
            .intrinsic(
                Intrinsic::ArmSha(jaic::ir::ArmSha::Sha256h),
                vec![p, p, p, p],
                &[Ty::I8],
            )
            .get(0);

        vec![(Ty::I64, kept), (Ty::I8, sha)]
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_failed_bounds_check_stops_the_program() {
    let p = main_only(|b, _| {
        let i = b.iconst(Ty::I64, 4);
        let n = b.iconst(Ty::I64, 4);

        b.intrinsic(Intrinsic::BoundsCheck, vec![i, n], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });
    let ran = test_support::direct::run(Input::Program(p), arm64(), Via::TextAsm).unwrap();

    assert_ne!(ran.status, Some(0), "{ran:?}");
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn branches_loops_and_values_across_blocks() {
    check(main_only(|b, _| {
        // sum of i * i for odd i below 100, with a value from the entry block used in the loop.
        let sum = b.slot(8, 8);
        let i = b.slot(8, 8);
        let sp = b.slot_addr(sum);
        let ip = b.slot_addr(i);
        let zero = b.iconst(Ty::I64, 0);
        let three = b.iconst(Ty::I64, 3);

        b.store(Ty::I64, sp, zero);
        b.store(Ty::I64, ip, zero);
        let head = b.new_block();
        let body = b.new_block();
        let odd = b.new_block();
        let next = b.new_block();
        let done = b.new_block();

        b.jump(head);
        b.switch_to(head);
        let iv = b.load(Ty::I64, ip);
        let hundred = b.iconst(Ty::I64, 100);
        let more = b.cmp(CmpOp::ULt, Ty::I64, iv, hundred);

        b.branch(more, body, done);
        b.switch_to(body);
        let one = b.iconst(Ty::I64, 1);
        let bit = b.bin(BinOp::And, Ty::I64, iv, one);
        let is_odd = b.conv(ConvOp::Trunc, Ty::I64, Ty::I8, bit);

        b.branch(is_odd, odd, next);
        b.switch_to(odd);
        let sq = b.bin(BinOp::Mul, Ty::I64, iv, iv);
        let sv = b.load(Ty::I64, sp);
        let s2 = b.bin(BinOp::Add, Ty::I64, sv, sq);
        let s3 = b.bin(BinOp::Add, Ty::I64, s2, three);

        b.store(Ty::I64, sp, s3);
        b.jump(next);
        b.switch_to(next);
        let iv2 = b.bin(BinOp::Add, Ty::I64, iv, one);

        b.store(Ty::I64, ip, iv2);
        b.jump(head);
        b.switch_to(done);
        let r = b.load(Ty::I64, sp);

        b.ret(vec![r]);
    }));
}

fn refusal(p: Program, target: Target) -> String {
    test_support::direct::build(Input::Program(p), target, Via::TextAsm)
        .expect_err("the lowering refuses this")
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn what_arm64_does_not_do_is_refused_by_name() {
    let p = main_only(|b, _| {
        let n = b.iconst(Ty::I64, 39);
        let r = b
            .intrinsic(Intrinsic::Syscall, vec![n, n, n, n, n, n, n], &[Ty::I64])
            .get(0);

        b.ret(vec![r]);
    });

    assert_eq!(
        refusal(p, arm64()),
        "direct does not support `syscall`, an x86-64 instruction, on aarch64-linux (arm64), in 'main'"
    );


    // 30 integer arguments: 22 of them pass through a scratch register, so the call holds only
    // the eight argument registers and runs (the reference allocator refused it).
    let p = program(vec![
        (
            "wide",
            sig(&[Ty::I64; 30], &[Ty::I64]),
            Box::new(|b: &mut Builder, _: &[FuncId]| {
                // Registers and stack both: x0, x7, the first stack argument and the last.
                let mut v = b.param(0);

                for i in [7, 8, 29] {
                    let p = b.param(i);
                    let k = b.iconst(Ty::I64, 1000);
                    let m = b.bin(BinOp::Mul, Ty::I64, v, k);

                    v = b.bin(BinOp::Add, Ty::I64, m, p);
                }

                b.ret(vec![v]);
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b: &mut Builder, ids: &[FuncId]| {
                let args = (0..30).map(|i| b.iconst(Ty::I64, 3 * i + 1)).collect();
                let r = b.call(Callee::Func(ids[0]), args, &[Ty::I64]).get(0);

                b.ret(vec![r]);
            }) as Body,
        ),
    ]);

    check(p);
}

/// The program the flavour snapshots print: a call, arithmetic, a loop and a switch.
fn flavour_program() -> Program {
    program(vec![
        (
            "scale",
            sig(&[Ty::I64, Ty::F64], &[Ty::F64]),
            Box::new(|b, _| {
                let n = b.param(0);
                let x = b.param(1);
                let f = b.conv(ConvOp::SToF, Ty::I64, Ty::F64, n);
                let r = b.bin(BinOp::FMul, Ty::F64, f, x);

                b.ret(vec![r]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                let n = b.iconst(Ty::I64, 6);
                let x = b.fconst(Ty::F64, 1.5);
                let r = b.call(Callee::Func(ids[0]), vec![n, x], &[Ty::F64]).get(0);
                let i = b.conv(ConvOp::FToS, Ty::F64, Ty::I64, r);
                let d = b.iconst(Ty::I64, 4);
                let q = b.bin(BinOp::SDiv, Ty::I64, i, d);

                b.ret(vec![q]);
            }),
        ),
    ])
}

/// Builds the flavour program for `os`, checks the text against its snapshot (rewrite with
/// `INSTA_UPDATE=always`), and assembles it with `clang --target=triple`.
fn flavour(os: TargetOs, triple: &str, name: &str) {
    let target = Target::new(os, TargetCpu::Arm64);
    let s = test_support::direct::build(Input::Program(flavour_program()), target, Via::TextAsm)
        .unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(&s).unwrap();

    test_support::assert_snapshot!(name, text);

    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .arg(format!("--target={triple}"))
        .arg("-c")
        .arg(&s)
        .arg("-o")
        .arg(s.with_extension("o"))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "clang --target={triple} rejected the text:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_apple_flavour_assembles() {
    flavour(TargetOs::MacOS, "arm64-apple-macos11", "apple");
}

#[test]
fn the_windows_flavour_assembles() {
    flavour(TargetOs::Windows, "aarch64-pc-windows-msvc", "windows");
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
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
