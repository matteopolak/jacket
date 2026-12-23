//! Ours: arm64 calls beyond scalars in registers, through `same_as_interp` under `qemu-aarch64`:
//! by-value C aggregates in register pieces, on the stack, by caller copy and through the hidden
//! result pointer, between functions this backend compiles and against the C library (`lldiv`,
//! `div`, `cabs`, `cexp`, variadic `snprintf`); results past the return registers together with
//! stack arguments; jump tables. The Apple and Windows variants (stack packing, variadics) are
//! text snapshots assembled by `clang --target`, since they cannot run here.
mod a64_common;

use a64_common::{Body, check, fold, folded, program, program_with, sig};
use jaic::ir::{
    AggLayout, BlockId, Builder, CAbi, Callee, Conv, Foreign, ForeignId, FuncId, Global, GlobalId,
    Program, Sig, Term, Ty, Val,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via};

fn layout(size: u64, align: u64, fields: &[(u64, Ty)]) -> AggLayout {
    AggLayout {
        size,
        align,
        member_align: align,
        fields: fields.to_vec(),
    }
}

/// `{ s64, s64 }`: two `x` pieces.
fn pair() -> AggLayout {
    layout(16, 8, &[(0, Ty::I64), (8, Ty::I64)])
}

/// `{ s32, s32, s32 }`: 12 bytes, two `x` pieces, the second half full.
fn three() -> AggLayout {
    layout(12, 4, &[(0, Ty::I32), (4, Ty::I32), (8, Ty::I32)])
}

/// `{ u8, u8, u8 }`: one `x` piece of three bytes.
fn bytes3() -> AggLayout {
    layout(3, 1, &[(0, Ty::I8), (1, Ty::I8), (2, Ty::I8)])
}

/// `{ float32 x 4 }`: a homogeneous float aggregate in four `s` registers.
fn hfa4() -> AggLayout {
    layout(
        16,
        4,
        &[(0, Ty::F32), (4, Ty::F32), (8, Ty::F32), (12, Ty::F32)],
    )
}

/// `{ float64, float64 }`: two `d` registers (also C's `double complex`).
fn hfa2() -> AggLayout {
    layout(16, 8, &[(0, Ty::F64), (8, Ty::F64)])
}

/// `{ s64, float64 }`: not homogeneous, so two `x` pieces.
fn mixed() -> AggLayout {
    layout(16, 8, &[(0, Ty::I64), (8, Ty::F64)])
}

/// `{ s64 x 5 }`: 40 bytes, passed by a caller copy and returned through the hidden pointer.
fn big() -> AggLayout {
    layout(
        40,
        8,
        &[
            (0, Ty::I64),
            (8, Ty::I64),
            (16, Ty::I64),
            (24, Ty::I64),
            (32, Ty::I64),
        ],
    )
}

/// A C signature: each parameter a scalar or (`Some`) the address of a by-value aggregate; the
/// aggregate result, if any, through an out-pointer appended as the last parameter.
fn csig(params: &[(Ty, Option<AggLayout>)], ret: Option<AggLayout>, returns: &[Ty]) -> Sig {
    let mut tys: Vec<Ty> = params.iter().map(|p| p.0).collect();
    let mut aggs: Vec<Option<AggLayout>> = params.iter().map(|p| p.1.clone()).collect();

    if ret.is_some() {
        tys.push(Ty::Ptr);
        aggs.push(None);
    }

    Sig {
        conv: Conv::C,
        c_abi: Some(Box::new(CAbi {
            params: aggs,
            ret,
            ..CAbi::default()
        })),
        ..sig(&tys, returns)
    }
}

/// A slot of `layout`'s size (plus 8 bytes of sentinel) holding `values` at its fields, and its
/// address.
fn agg_value(b: &mut Builder, layout: &AggLayout, values: &[u64]) -> Val {
    let s = b.slot(layout.size + 8, 16);
    let p = b.slot_addr(s);
    let sentinel = b.iconst(Ty::I64, 0x5555_5555_5555_5555);
    let end = b.iconst(Ty::I64, layout.size);
    let at = b.ptr_add(p, end);

    b.store(Ty::I64, at, sentinel);

    for (&(off, ty), &v) in layout.fields.iter().zip(values) {
        let o = b.iconst(Ty::I64, off);
        let a = b.ptr_add(p, o);
        let x = if ty.is_float() {
            b.fconst(ty, v as f64 * 0.75)
        } else {
            b.iconst(ty, v)
        };

        b.store(ty, a, x);
    }

    p
}

/// Every field of the aggregate at `p`, then the sentinel after it.
fn agg_fields(b: &mut Builder, layout: &AggLayout, p: Val) -> Vec<(Ty, Val)> {
    let mut out = Vec::new();

    for &(off, ty) in &layout.fields {
        let o = b.iconst(Ty::I64, off);
        let a = b.ptr_add(p, o);

        out.push((ty, b.load(ty, a)));
    }

    let o = b.iconst(Ty::I64, layout.size);
    let a = b.ptr_add(p, o);

    out.push((Ty::I8, b.load(Ty::I8, a)));
    out
}

/// `callee(args) -> s64`: the fold of every field of every argument; `main` calls it with
/// aggregates of `layouts` holding distinct values.
fn args_program(params: Vec<(Ty, Option<AggLayout>)>) -> Program {
    let callee_sig = csig(&params, None, &[Ty::I64]);
    let p2 = params.clone();

    program(vec![
        (
            "callee",
            callee_sig.clone(),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let mut vals = Vec::new();

                for (i, (ty, agg)) in params.iter().enumerate() {
                    let v = b.param(i);

                    match agg {
                        Some(l) => {
                            let mut f = agg_fields(b, l, v);

                            f.pop();
                            vals.extend(f);
                        }
                        None => vals.push((*ty, v)),
                    }
                }

                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, ids: &[FuncId]| {
                let mut args = Vec::new();

                for (i, (ty, agg)) in p2.iter().enumerate() {
                    let base = 10 * (i as u64 + 1);

                    args.push(match agg {
                        Some(l) => {
                            let values: Vec<u64> =
                                (0..l.fields.len() as u64).map(|k| base + k).collect();

                            agg_value(b, l, &values)
                        }
                        None if ty.is_float() => b.fconst(*ty, base as f64 + 0.5),
                        None => b.iconst(*ty, base),
                    });
                }

                let r = b.call(Callee::Func(ids[0]), args, &[Ty::I64]).get(0);

                b.ret(vec![r]);
            }) as Body,
        ),
    ])
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn aggregates_in_register_pieces() {
    check(args_program(vec![
        (Ty::Ptr, Some(pair())),
        (Ty::Ptr, Some(three())),
        (Ty::I64, None),
        (Ty::Ptr, Some(hfa4())),
        (Ty::Ptr, Some(mixed())),
        (Ty::F64, None),
        (Ty::Ptr, Some(bytes3())),
    ]));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_large_aggregate_goes_by_caller_copy() {
    check(args_program(vec![
        (Ty::I64, None),
        (Ty::Ptr, Some(big())),
        (Ty::Ptr, Some(pair())),
        (Ty::Ptr, Some(big())),
    ]));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn aggregates_that_do_not_fit_the_registers_go_on_the_stack() {
    // Six integer registers, then a pair that needs two more than the two left... after a
    // scalar takes one: all of it on the stack, and no later integer uses a register.
    check(args_program(vec![
        (Ty::Ptr, Some(pair())),
        (Ty::Ptr, Some(pair())),
        (Ty::Ptr, Some(three())),
        (Ty::I64, None),
        (Ty::Ptr, Some(pair())),
        (Ty::I64, None),
    ]));
    // Four float pairs fill v0..v7; the fifth goes on the stack.
    check(args_program(vec![
        (Ty::Ptr, Some(hfa2())),
        (Ty::Ptr, Some(hfa2())),
        (Ty::Ptr, Some(hfa2())),
        (Ty::Ptr, Some(hfa2())),
        (Ty::Ptr, Some(hfa2())),
        (Ty::F64, None),
    ]));
}

/// `{ s64 x 40 }`: 320 bytes, past the unrolled copy.
fn huge() -> AggLayout {
    let fields: Vec<(u64, Ty)> = (0..40).map(|k| (8 * k, Ty::I64)).collect();

    layout(320, 8, &fields)
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn calls_with_more_operands_than_the_allocator_has_registers() {
    // Every kind of argument many times over: each is staged through scratch registers, so
    // none holds an allocatable register to the end of the call.
    let many = |n: usize, p: (Ty, Option<AggLayout>)| std::iter::repeat_n(p, n);

    check(args_program(
        many(30, (Ty::I64, None))
            .chain(many(24, (Ty::F64, None)))
            .collect(),
    ));
    check(args_program(many(20, (Ty::Ptr, Some(big()))).collect()));
    check(args_program(
        many(12, (Ty::Ptr, Some(hfa4())))
            .chain(many(12, (Ty::Ptr, Some(pair()))))
            .chain(many(8, (Ty::Ptr, Some(bytes3()))))
            .collect(),
    ));
    check(args_program(
        many(3, (Ty::Ptr, Some(huge())))
            .chain(many(16, (Ty::Ptr, Some(three()))))
            .chain(many(16, (Ty::F32, None)))
            .chain(many(16, (Ty::I16, None)))
            .collect(),
    ));
}

/// `make(seed) -> layout`, which fills the result's fields from `seed`, and `main`, which reads
/// them back with the byte after the result.
fn ret_program(l: AggLayout) -> Program {
    let l2 = l.clone();

    program(vec![
        (
            "make",
            csig(&[(Ty::I64, None)], Some(l.clone()), &[]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let seed = b.param(0);
                let out = b.param(1);

                for (k, &(off, ty)) in l.fields.iter().enumerate() {
                    let o = b.iconst(Ty::I64, off);
                    let a = b.ptr_add(out, o);
                    let kk = b.iconst(Ty::I64, k as u64 * 3 + 1);
                    let v = b.bin(jaic::ir::BinOp::Add, Ty::I64, seed, kk);
                    let x = if ty.is_float() {
                        b.conv(jaic::ir::ConvOp::SToF, Ty::I64, ty, v)
                    } else if ty == Ty::I64 {
                        v
                    } else {
                        b.conv(jaic::ir::ConvOp::Trunc, Ty::I64, ty, v)
                    };

                    b.store(ty, a, x);
                }

                b.ret(vec![]);
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, ids: &[FuncId]| {
                let zeros = vec![0; l2.fields.len()];
                let out = agg_value(b, &l2, &zeros);
                let seed = b.iconst(Ty::I64, 40);

                b.call(Callee::Func(ids[0]), vec![seed, out], &[]);

                let vals = agg_fields(b, &l2, out);
                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        ),
    ])
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn aggregate_results_in_pieces_write_only_their_bytes() {
    for l in [pair(), three(), bytes3(), hfa4(), hfa2(), mixed()] {
        check(ret_program(l));
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_large_result_comes_through_the_hidden_pointer() {
    check(ret_program(big()));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn spilled_results_and_stack_arguments_together() {
    check(program(vec![
        (
            "many",
            sig(&[Ty::I64; 11], &[Ty::I64; 5]),
            Box::new(|b: &mut Builder, _: &[FuncId]| {
                let mut out = Vec::new();

                for i in 0..5 {
                    let x = b.param(i * 2);
                    let y = b.param(i * 2 + 1);

                    out.push(b.bin(jaic::ir::BinOp::Sub, Ty::I64, x, y));
                }

                let last = b.param(10);

                out[4] = b.bin(jaic::ir::BinOp::Add, Ty::I64, out[4], last);
                b.ret(out);
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b: &mut Builder, ids: &[FuncId]| {
                let args: Vec<Val> = (0..11u64).map(|i| b.iconst(Ty::I64, i * i * 7)).collect();
                let r = b.call(Callee::Func(ids[0]), args, &[Ty::I64; 5]);
                let vals: Vec<(Ty, Val)> = (0..5).map(|i| (Ty::I64, r.get(i))).collect();
                let v = fold(b, &vals);

                b.ret(vec![v]);
            }) as Body,
        ),
    ]));
}

fn foreign(p: &mut Program, name: &str, sig: Sig) -> ForeignId {
    p.foreigns.push(Foreign {
        symbol: name.into(),
        library: None,
        sig,
        is_data: false,
    });
    ForeignId(p.foreigns.len() as u32 - 1)
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn the_c_library_agrees_on_aggregates() {
    let mut p = Program::default();
    let lldiv = foreign(
        &mut p,
        "lldiv",
        csig(&[(Ty::I64, None), (Ty::I64, None)], Some(pair()), &[]),
    );
    let div = foreign(
        &mut p,
        "div",
        csig(
            &[(Ty::I32, None), (Ty::I32, None)],
            Some(layout(8, 4, &[(0, Ty::I32), (4, Ty::I32)])),
            &[],
        ),
    );
    let cabs = foreign(
        &mut p,
        "cabs",
        csig(&[(Ty::Ptr, Some(hfa2()))], None, &[Ty::F64]),
    );
    let cexp = foreign(
        &mut p,
        "cexp",
        csig(&[(Ty::Ptr, Some(hfa2()))], Some(hfa2()), &[]),
    );
    let p = program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let mut vals = Vec::new();
                let q = agg_value(b, &pair(), &[0, 0]);
                let (x, y) = (
                    b.iconst(Ty::I64, (-1_000_003i64) as u64),
                    b.iconst(Ty::I64, 97),
                );

                b.call(Callee::Foreign(lldiv), vec![x, y, q], &[]);
                vals.extend(agg_fields(b, &pair(), q));

                let d = layout(8, 4, &[(0, Ty::I32), (4, Ty::I32)]);
                let q = agg_value(b, &d, &[0, 0]);
                let (x, y) = (
                    b.iconst(Ty::I32, 1234),
                    b.iconst(Ty::I32, (-7i32) as u32 as u64),
                );

                b.call(Callee::Foreign(div), vec![x, y, q], &[]);
                vals.extend(agg_fields(b, &d, q));

                // agg_value stores 0.75 * value: (3.0, 4.0) has magnitude 5.
                let z = agg_value(b, &hfa2(), &[4, 5]);

                vals.push((
                    Ty::F64,
                    b.call(Callee::Foreign(cabs), vec![z], &[Ty::F64]).get(0),
                ));

                let w = agg_value(b, &hfa2(), &[1, 2]);
                let e = agg_value(b, &hfa2(), &[0, 0]);

                b.call(Callee::Foreign(cexp), vec![w, e], &[]);
                vals.extend(agg_fields(b, &hfa2(), e));

                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        )],
    );

    check(p);
}

fn global(p: &mut Program, name: &str, init: &[u8]) -> GlobalId {
    p.add_global(Global {
        name: name.into(),
        size: init.len() as u64,
        align: 8,
        init: init.to_vec(),
        relocs: Vec::new(),
        read_only: true,
        export: None,
        section: None,
    })
}

/// `snprintf(buf, 64, "%d %.3f %s %lld %c %.2f", ...)`, whose bytes and result `main` folds: a
/// variadic call with floats and more arguments than registers on Apple.
fn snprintf_program() -> Program {
    let mut p = Program::default();
    let fmt = global(&mut p, "fmt", b"%d %.3f %s %lld %c %.2f\0");
    let word = global(&mut p, "word", b"arm64\0");
    let params = [
        Ty::Ptr,
        Ty::I64,
        Ty::Ptr,
        Ty::I32,
        Ty::F64,
        Ty::Ptr,
        Ty::I64,
        Ty::I32,
        Ty::F64,
    ];
    let snprintf = foreign(
        &mut p,
        "snprintf",
        Sig {
            conv: Conv::C,
            c_varargs: true,
            c_fixed: 3,
            ..sig(&params, &[Ty::I32])
        },
    );

    program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let s = b.slot(64, 8);
                let buf = b.slot_addr(s);
                let n = b.iconst(Ty::I64, 64);
                let f = b.global_addr(fmt);
                let w = b.global_addr(word);
                let args = vec![
                    buf,
                    n,
                    f,
                    b.iconst(Ty::I32, (-42i32) as u32 as u64),
                    b.fconst(Ty::F64, 1.875),
                    w,
                    b.iconst(Ty::I64, 1 << 40),
                    b.iconst(Ty::I32, u64::from(b'Z')),
                    b.fconst(Ty::F64, -0.125),
                ];
                let len = b.call(Callee::Foreign(snprintf), args, &[Ty::I32]).get(0);
                let mut vals = vec![(Ty::I32, len)];

                for i in 0..40u64 {
                    let o = b.iconst(Ty::I64, i);
                    let a = b.ptr_add(buf, o);

                    vals.push((Ty::I8, b.load(Ty::I8, a)));
                }

                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        )],
    )
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_variadic_c_call() {
    check(snprintf_program());
}

/// `snprintf` of twelve integers and twelve floats, alternating: a variadic call past every
/// argument register, whose text `main` folds.
fn long_snprintf_program() -> Program {
    let mut p = Program::default();
    let fmt = global(
        &mut p,
        "fmt",
        &b"%lld %.1f "
            .repeat(12)
            .into_iter()
            .chain([0])
            .collect::<Vec<u8>>(),
    );
    let mut params = vec![Ty::Ptr, Ty::I64, Ty::Ptr];

    for _ in 0..12 {
        params.extend([Ty::I64, Ty::F64]);
    }

    let snprintf = foreign(
        &mut p,
        "snprintf",
        Sig {
            conv: Conv::C,
            c_varargs: true,
            c_fixed: 3,
            ..sig(&params, &[Ty::I32])
        },
    );

    program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let s = b.slot(256, 8);
                let buf = b.slot_addr(s);
                let mut args = vec![buf, b.iconst(Ty::I64, 256), b.global_addr(fmt)];

                for k in 0..12u64 {
                    args.push(b.iconst(Ty::I64, 1000 * k + 7));
                    args.push(b.fconst(Ty::F64, k as f64 + 0.5));
                }

                let len = b.call(Callee::Foreign(snprintf), args, &[Ty::I32]).get(0);
                let mut vals = vec![(Ty::I32, len)];

                // The 109 bytes written, not the uninitialized ones past them.
                for i in 0..109u64 {
                    let o = b.iconst(Ty::I64, i);
                    let a = b.ptr_add(buf, o);

                    vals.push((Ty::I8, b.load(Ty::I8, a)));
                }

                let r = fold(b, &vals);

                b.ret(vec![r]);
            }) as Body,
        )],
    )
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_variadic_call_past_every_argument_register() {
    check(long_snprintf_program());
}

/// `pick(x)` switches over `cases`; `main` folds `pick` of every value in `probe`.
fn switch_program(ty: Ty, cases: Vec<(u64, u64)>, probe: Vec<u64>) -> Program {
    program(vec![
        (
            "pick",
            sig(&[ty], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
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
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, ids: &[FuncId]| {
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
            }) as Body,
        ),
    ])
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn dense_switches_jump_through_a_table() {
    // Every value from 0 to 29 but a few: a table with holes that go to the default.
    let cases: Vec<(u64, u64)> = (0..30u64)
        .filter(|i| i % 7 != 3)
        .map(|i| (i, i * 11))
        .collect();

    check(switch_program(
        Ty::I32,
        cases,
        (0..40).chain([u64::from(u32::MAX), 1 << 31]).collect(),
    ));
    // Starting far from zero, in a narrow type whose garbage bits must not matter.
    check(switch_program(
        Ty::I16,
        (1000..1012u64).map(|i| (i, i - 999)).collect(),
        (990..1020).chain([0, 0xffff]).collect(),
    ));
    check(switch_program(
        Ty::I64,
        (0..8u64).map(|i| ((1 << 40) + i, i + 1)).collect(),
        (0..10)
            .map(|i| (1 << 40) + i)
            .chain([0, u64::MAX])
            .collect(),
    ));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn values_read_back_folded() {
    // The fold itself, on a known value, so a broken fold cannot hide the other tests' results.
    check(folded(|b| vec![(Ty::I64, b.iconst(Ty::I64, 5))]));
}

/// The variants' program: global data, a variadic call, aggregates on the stack and a jump
/// table, built for `os` and checked as a snapshot and by `clang --target=triple`.
fn variant(os: TargetOs, triple: &str, name: &str) {
    let mut p = snprintf_program();
    let agg = args_program(vec![
        (Ty::Ptr, Some(pair())),
        (Ty::Ptr, Some(hfa4())),
        (Ty::Ptr, Some(big())),
        (Ty::I32, None),
        (Ty::F32, None),
    ]);
    // Nine integers: the last two on the stack, which Apple packs at their own size.
    let packed = args_program(vec![
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I64, None),
        (Ty::I8, None),
        (Ty::I16, None),
        (Ty::I32, None),
    ]);

    // Both programs' functions in one: the aggregate test's under other names.
    let base = p.funcs.len() as u32;

    for (i, f) in agg
        .funcs
        .into_iter()
        .chain(packed.funcs.into_iter().map(|f| {
            f.map(|mut f| {
                remap_calls(&mut f, 2);
                f
            })
        }))
        .enumerate()
    {
        let mut f = f.expect("a body");

        f.linkage = jaic::ir::Linkage::Internal;
        f.name = format!("agg{i}");
        remap_calls(&mut f, base);
        p.reserve_func_with_sig(f.name.clone(), f.sig.clone(), 0x200 + i as u64);
        *p.funcs.last_mut().unwrap() = Some(f);
    }

    let switch = switch_program(Ty::I32, (0..12u64).map(|i| (i, i)).collect(), vec![3]);
    let base = p.funcs.len() as u32;

    for (i, f) in switch.funcs.into_iter().enumerate() {
        let mut f = f.expect("a body");

        f.linkage = jaic::ir::Linkage::Internal;
        f.name = format!("sw{i}");
        remap_calls(&mut f, base);
        p.reserve_func_with_sig(f.name.clone(), f.sig.clone(), 0x300 + i as u64);
        *p.funcs.last_mut().unwrap() = Some(f);
    }

    let target = Target::new(os, TargetCpu::Arm64);
    let s = test_support::direct::build(Input::Program(p), target, Via::TextAsm)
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

/// Moves the direct calls of `f` (to functions of its own program) to start at `base`.
fn remap_calls(f: &mut jaic::ir::Func, base: u32) {
    for block in &mut f.blocks {
        for inst in &mut block.insts {
            if let jaic::ir::Inst::Call(call) = inst
                && let Callee::Func(id) = &mut call.callee
            {
                id.0 += base;
            }
        }
    }
}

#[test]
fn the_apple_variant_packs_the_stack_and_assembles() {
    variant(TargetOs::MacOS, "arm64-apple-macos11", "apple_calls");
}

#[test]
fn the_windows_variant_passes_variadic_floats_in_x_registers_and_assembles() {
    variant(
        TargetOs::Windows,
        "aarch64-pc-windows-msvc",
        "windows_calls",
    );
}

/// `mmap` two pages and make the second inaccessible: an aggregate placed to end at the first
/// page's end faults if a piece reads past it.
fn guard_page(p: &mut Program) -> (ForeignId, ForeignId) {
    let mmap = foreign(
        p,
        "mmap",
        Sig {
            conv: Conv::C,
            ..sig(
                &[Ty::Ptr, Ty::I64, Ty::I32, Ty::I32, Ty::I32, Ty::I64],
                &[Ty::Ptr],
            )
        },
    );
    let mprotect = foreign(
        p,
        "mprotect",
        Sig {
            conv: Conv::C,
            ..sig(&[Ty::Ptr, Ty::I64, Ty::I32], &[Ty::I32])
        },
    );

    (mmap, mprotect)
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn aggregate_pieces_read_nothing_past_the_aggregate() {
    for l in [
        three(),
        bytes3(),
        layout(7, 1, &[(0, Ty::I32), (4, Ty::I16), (6, Ty::I8)]),
    ] {
        let mut p = Program::default();
        let (mmap, mprotect) = guard_page(&mut p);
        let callee = csig(&[(Ty::Ptr, Some(l.clone()))], None, &[Ty::I64]);
        let l2 = l.clone();
        let p = program_with(
            p,
            vec![
                (
                    "callee",
                    callee,
                    Box::new(move |b: &mut Builder, _: &[FuncId]| {
                        let v = b.param(0);
                        // The fields only: the byte after the aggregate is the guard page.
                        let f: Vec<(Ty, Val)> = l2
                            .fields
                            .iter()
                            .map(|&(off, ty)| {
                                let o = b.iconst(Ty::I64, off);
                                let a = b.ptr_add(v, o);

                                (ty, b.load(ty, a))
                            })
                            .collect();
                        let r = fold(b, &f);

                        b.ret(vec![r]);
                    }) as Body,
                ),
                (
                    "main",
                    sig(&[], &[Ty::I64]),
                    Box::new(move |b: &mut Builder, ids: &[FuncId]| {
                        let null = b.iconst(Ty::Ptr, 0);
                        let len = b.iconst(Ty::I64, 8192);
                        let rw = b.iconst(Ty::I32, 3);
                        let flags = b.iconst(Ty::I32, 0x22);
                        let fd = b.iconst(Ty::I32, u64::from(u32::MAX));
                        let zero = b.iconst(Ty::I64, 0);
                        let page = b
                            .call(
                                Callee::Foreign(mmap),
                                vec![null, len, rw, flags, fd, zero],
                                &[Ty::Ptr],
                            )
                            .get(0);
                        let four_k = b.iconst(Ty::I64, 4096);
                        let guard = b.ptr_add(page, four_k);
                        let none = b.iconst(Ty::I32, 0);

                        b.call(
                            Callee::Foreign(mprotect),
                            vec![guard, four_k, none],
                            &[Ty::I32],
                        );

                        let back = b.iconst(Ty::I64, (-(l.size as i64)) as u64);
                        let at = b.ptr_add(guard, back);

                        for (k, &(off, ty)) in l.fields.iter().enumerate() {
                            let o = b.iconst(Ty::I64, off);
                            let a = b.ptr_add(at, o);
                            let x = b.iconst(ty, 0x30 + k as u64);

                            b.store(ty, a, x);
                        }

                        let r = b.call(Callee::Func(ids[0]), vec![at], &[Ty::I64]).get(0);

                        b.ret(vec![r]);
                    }) as Body,
                ),
            ],
        );

        check(p);
    }
}

/// `sumv(a: s64, b: float64, ..) -> s64`, a C variadic definition (the IR has no way to read the
/// variadic arguments, so only the fixed ones are bound), and `main`, which calls it with three
/// more arguments.
fn variadic_definition() -> Program {
    let vsig = Sig {
        conv: Conv::C,
        c_varargs: true,
        c_fixed: 2,
        ..sig(&[Ty::I64, Ty::F64], &[Ty::I64])
    };

    program(vec![
        (
            "sumv",
            vsig,
            Box::new(|b: &mut Builder, _: &[FuncId]| {
                let (a, x) = (b.param(0), b.param(1));
                let i = b.conv(jaic::ir::ConvOp::FToS, Ty::F64, Ty::I64, x);
                let r = b.bin(jaic::ir::BinOp::Add, Ty::I64, a, i);

                b.ret(vec![r]);
            }) as Body,
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b: &mut Builder, ids: &[FuncId]| {
                let args = vec![
                    b.iconst(Ty::I64, 40),
                    b.fconst(Ty::F64, 2.75),
                    b.iconst(Ty::I32, 9),
                    b.fconst(Ty::F64, 1.0),
                    b.iconst(Ty::I64, 7),
                ];
                let r = b.call(Callee::Func(ids[0]), args, &[Ty::I64]).get(0);

                b.ret(vec![r]);
            }) as Body,
        ),
    ])
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn a_variadic_definition_binds_its_fixed_parameters() {
    check(variadic_definition());
}

#[test]
fn a_windows_variadic_definition_takes_its_float_from_an_x_register() {
    let target = Target::new(TargetOs::Windows, TargetCpu::Arm64);
    let s =
        test_support::direct::build(Input::Program(variadic_definition()), target, Via::TextAsm)
            .unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(&s).unwrap();
    // `sumv` receives the float in x1 (Windows passes every argument of a variadic procedure
    // in integer registers) and `main` passes it there.
    let sumv = &text[text.find("sumv").unwrap()..];

    assert!(
        sumv.lines()
            .any(|l| l.starts_with("\tfmov\td") && l.ends_with(", x1")),
        "{text}"
    );

    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .args(["--target=aarch64-pc-windows-msvc", "-c"])
        .arg(&s)
        .arg("-o")
        .arg(s.with_extension("o"))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn windows_reaches_foreign_variables_through_imp_and_probes_big_frames() {
    let mut p = Program::default();

    // A variable of the C runtime's DLL (`ucrt`), which the toolchain imports through
    // `__imp_name`; one of a library it does not import is referenced by name.
    p.libraries.push(jaic::ir::Library {
        name: "ucrt".into(),
        system: true,
        link_always: false,
        no_dll: false,
        base_dir: String::new(),
    });
    p.foreigns.push(Foreign {
        symbol: "_environ".into(),
        library: Some(0),
        sig: sig(&[], &[]),
        is_data: true,
    });

    let p = program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b: &mut Builder, _: &[FuncId]| {
                let big = b.slot(20_000, 8);
                let a = b.slot_addr(big);
                let env = b.foreign_addr(ForeignId(0));
                let v = b.load(Ty::I64, env);

                b.store(Ty::I64, a, v);

                let r = b.load(Ty::I64, a);

                b.ret(vec![r]);
            }) as Body,
        )],
    );
    let target = Target::new(TargetOs::Windows, TargetCpu::Arm64);
    let s = test_support::direct::build(Input::Program(p), target, Via::TextAsm)
        .unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(&s).unwrap();

    assert!(text.contains("adrp\tx9, __imp__environ"), "{text}");
    // A load per page of the frame, from the top down.
    let probes = text
        .lines()
        .filter(|l| l.starts_with("\tldr\tx17, [x16"))
        .count();

    assert!(probes >= 5, "{text}");

    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .args(["--target=aarch64-pc-windows-msvc", "-c"])
        .arg(&s)
        .arg("-o")
        .arg(s.with_extension("o"))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Read back: the object's relocations name the import pointer.
    let relocs = std::process::Command::new(
        jacket_config::llvm::tool("llvm-readobj").unwrap_or_else(|e| panic!("{e}")),
    )
    .arg("--relocations")
    .arg(s.with_extension("o"))
    .output()
    .expect("the LLVM tool could not run");
    let relocs = String::from_utf8_lossy(&relocs.stdout);

    assert!(
        relocs.contains("IMAGE_REL_ARM64_PAGEBASE_REL21 __imp__environ"),
        "{relocs}"
    );
}


/// Byte aggregates of `n` bytes: on x86-64 the last piece is a tail of `n % 8` bytes that
/// `load_bytes` puts together from the staged address.
fn bytes(n: u64) -> AggLayout {
    let fields: Vec<(u64, Ty)> = (0..n).map(|i| (i, Ty::I8)).collect();

    layout(n, 1, &fields)
}

/// Many aggregates whose last piece is 3, 5, 6 or 7 bytes, passed in pieces on x86-64 from the
/// staged `r11`: each tail is read without a scratch register, and nothing past it.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn x86_64_stages_aggregates_with_short_tails() {
    let sizes = [3, 5, 6, 7, 13, 14, 15, 11];
    let p = args_program(
        sizes
            .iter()
            .cycle()
            .take(16)
            .map(|&n| (Ty::Ptr, Some(bytes(n))))
            .collect(),
    );

    for via in [Via::TextAsm, Via::TextAsmReference] {
        test_support::direct::same_as_interp(
            Input::Program(p.clone()),
            Target::new(TargetOs::Linux, TargetCpu::X64),
            via,
        );
    }
}

/// The same arguments on x86-64: each aggregate passed in pieces is staged in `r11`, its
/// `piece_source`, and `load_bytes` puts a short tail together without it, so no register is held
/// per aggregate.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn x86_64_stages_many_aggregates_in_pieces() {
    let many = |n: usize, p: (Ty, Option<AggLayout>)| std::iter::repeat_n(p, n);
    let p = args_program(many(16, (Ty::Ptr, Some(three()))).collect());

    for via in [Via::TextAsm, Via::TextAsmReference] {
        test_support::direct::same_as_interp(
            Input::Program(p.clone()),
            Target::new(TargetOs::Linux, TargetCpu::X64),
            via,
        );
    }
}
