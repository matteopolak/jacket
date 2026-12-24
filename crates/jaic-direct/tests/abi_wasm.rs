//! Ours: the WebAssembly convention of `jaic-direct`: a table of signatures with the wasm
//! parameter of every argument worked out by hand from the tool conventions, and a property test
//! that the parameters are numbered without gaps or overlaps.
//!
//! References are to the WebAssembly tool-conventions, "BasicCABI": "Function Signatures"
//! (scalars are wasm values, a struct or union with one scalar member is passed as that scalar,
//! other aggregates by pointer to a caller copy, the result of such an aggregate through a
//! pointer passed as the first parameter, a function returning one scalar returns a wasm value).
use jaic::abi::{Arch, SigPlan};
use jaic::ir::{AggLayout, CAbi, Conv, Sig, Ty};
use jaic::layout::DataLayout;
use jaic_direct::abi::{ArgLoc, ArgPlan, CallPlan, PieceTy, RetPlan, call_conv};
use jaic_direct::reg::PReg;

/// One IR parameter of a signature under test.
#[derive(Clone)]
enum P {
    S(Ty),
    A(AggLayout),
}

/// The result of a signature under test.
#[derive(Clone)]
enum R {
    Void,
    Scalars(Vec<Ty>),
    Agg(AggLayout),
    /// A `#cpp_return_type_is_non_pod` result.
    Forced(AggLayout),
}

use P::{A, S};

const I8: P = S(Ty::I8);
const I16: P = S(Ty::I16);
const I32: P = S(Ty::I32);
const I64: P = S(Ty::I64);
const F32: P = S(Ty::F32);
const F64: P = S(Ty::F64);
const PTR: P = S(Ty::Ptr);

/// A struct laid out with natural alignment and padding.
fn st(fields: &[Ty]) -> AggLayout {
    let data = DataLayout::lp64_little();
    let (mut at, mut align, mut out) = (0u64, 1u64, Vec::new());

    for &t in fields {
        let (s, a) = (t.size(&data), t.align(&data));

        at = at.next_multiple_of(a);
        out.push((at, t));
        at += s;
        align = align.max(a);
    }

    AggLayout {
        size: at.next_multiple_of(align),
        align,
        member_align: align,
        fields: out,
    }
}

/// A packed struct: no padding, alignment 1.
fn packed(fields: &[Ty]) -> AggLayout {
    let data = DataLayout::lp64_little();
    let mut at = 0;
    let mut out = Vec::new();

    for &t in fields {
        out.push((at, t));
        at += t.size(&data);
    }

    AggLayout {
        size: at,
        align: 1,
        member_align: 1,
        fields: out,
    }
}

/// An aggregate given as it is: size, alignment and (offset, class) fields.
fn raw(size: u64, align: u64, fields: &[(u64, Ty)]) -> AggLayout {
    AggLayout {
        size,
        align,
        member_align: align,
        fields: fields.to_vec(),
    }
}

/// An array of `n` of `ty`.
fn arr(ty: Ty, n: u64) -> AggLayout {
    let data = DataLayout::lp64_little();
    let s = ty.size(&data);

    raw(s * n, s, &(0..n).map(|k| (k * s, ty)).collect::<Vec<_>>())
}

fn build(
    params: &[P],
    ret: &R,
    varargs_from: Option<usize>,
    conv: Conv,
    this: bool,
) -> (Sig, SigPlan) {
    let split = varargs_from.unwrap_or(params.len());
    let ret_agg = match ret {
        R::Agg(l) | R::Forced(l) => Some(l.clone()),
        _ => None,
    };
    let mut ir: Vec<(Ty, Option<AggLayout>)> = Vec::new();
    let push = |ir: &mut Vec<(Ty, Option<AggLayout>)>, p: &P| match p {
        S(t) => ir.push((*t, None)),
        A(l) => ir.push((Ty::Ptr, Some(l.clone()))),
    };

    params[..split].iter().for_each(|p| push(&mut ir, p));

    if ret_agg.is_some() {
        ir.push((Ty::Ptr, None));
    }

    let fixed = ir.len() as u32;

    params[split..].iter().for_each(|p| push(&mut ir, p));

    let c_abi = (conv == Conv::C).then(|| {
        Box::new(CAbi {
            params: ir.iter().map(|p| p.1.clone()).collect(),
            ret: ret_agg,
            ret_indirect: matches!(ret, R::Forced(_)),
            ret_after_this: this,
            extend: Vec::new(),
            ret_extend: None,
        })
    });
    let sig = Sig {
        params: ir.iter().map(|p| p.0).collect(),
        returns: match ret {
            R::Scalars(t) => t.clone(),
            _ => Vec::new(),
        },
        conv,
        c_varargs: varargs_from.is_some(),
        c_fixed: if varargs_from.is_some() {
            fixed
        } else {
            0
        },
        c_abi,
    };
    let plan = SigPlan::new(&sig, Arch::Wasm, &DataLayout::lp64_little());

    (sig, plan)
}

fn plan_of(params: &[P], ret: &R, varargs_from: Option<usize>, conv: Conv, this: bool) -> CallPlan {
    let (sig, plan) = build(params, ret, varargs_from, conv, this);

    call_conv(Arch::Wasm, false).plan(&sig, &plan)
}

fn reg(r: PReg) -> String {
    match r.class() {
        jaic_direct::reg::RegClass::Float => format!("vf{}", r.hw()),
        jaic_direct::reg::RegClass::Int => format!("vi{}", r.hw()),
    }
}

/// A location is a wasm parameter: `p<k>` for `Stack { offset: 8 * k }`.
fn loc(l: ArgLoc) -> String {
    match l {
        ArgLoc::Reg(r) => format!("reg {}", reg(r)),
        ArgLoc::Stack {
            offset,
        } => format!("p{}", offset / 8),
    }
}

fn piece(t: PieceTy) -> &'static str {
    match t {
        PieceTy::I8 => "i8",
        PieceTy::I16 => "i16",
        PieceTy::I32 => "i32",
        PieceTy::I64 => "i64",
        PieceTy::F32 => "f32",
        PieceTy::F64 => "f64",
        PieceTy::F128 => "f128",
    }
}

fn show_args(plan: &CallPlan) -> String {
    plan.args
        .iter()
        .map(|a| match a {
            ArgPlan::Scalar {
                loc: l, ..
            } => loc(*l),
            ArgPlan::Pieces(ps) if ps.is_empty() => "()".into(),
            ArgPlan::Pieces(ps) => ps
                .iter()
                .map(|(p, l)| format!("{}@{}={}", piece(p.ty), p.offset, loc(*l)))
                .collect::<Vec<_>>()
                .join(","),
            ArgPlan::StackCopy {
                offset,
                size,
                align,
            } => format!("copy({offset},{size},{align})"),
            ArgPlan::Indirect {
                loc: l,
                size,
                align,
            } => format!("ind({},{size},{align})", loc(*l)),
            ArgPlan::Dropped => "-".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn show_ret(plan: &CallPlan) -> String {
    match &plan.ret {
        RetPlan::Scalars {
            in_regs,
            spill,
        } => {
            let regs = in_regs
                .iter()
                .map(|r| reg(*r))
                .collect::<Vec<_>>()
                .join(",");

            match spill {
                Some(l) => format!("{regs}+{}", loc(*l)),
                None => regs,
            }
        }
        RetPlan::Pieces(ps) => ps
            .iter()
            .map(|(p, r)| format!("{}@{}={}", piece(p.ty), p.offset, reg(*r)))
            .collect::<Vec<_>>()
            .join(","),
        RetPlan::Sret {
            loc: l,
            returned_in,
        } => format!(
            "sret {}->{}",
            loc(*l),
            returned_in.map_or("none".into(), reg)
        ),
        RetPlan::X87 => "x87".into(),
    }
}

/// One row: parameters, result, the index of the first variadic argument, the convention, and
/// what the plan must be: arguments, result, `stack_bytes`.
struct Row {
    name: &'static str,
    params: Vec<P>,
    ret: R,
    var: Option<usize>,
    conv: Conv,
    args: &'static str,
    out: &'static str,
    stack: u32,
}

fn row(
    name: &'static str,
    params: Vec<P>,
    ret: R,
    args: &'static str,
    out: &'static str,
    stack: u32,
) -> Row {
    Row {
        name,
        params,
        ret,
        var: None,
        conv: Conv::C,
        args,
        out,
        stack,
    }
}

fn jai(mut r: Row) -> Row {
    r.conv = Conv::Jai;
    r
}

fn variadic(mut r: Row, from: usize) -> Row {
    r.var = Some(from);
    r
}


fn rep(p: &P, n: usize) -> Vec<P> {
    vec![p.clone(); n]
}


#[allow(clippy::too_many_lines, clippy::vec_init_then_push)]
fn rows() -> Vec<Row> {
    use Ty::{F32 as TF32, F64 as TF64, I8 as T8, I16 as T16, I32 as T32, I64 as T64};

    let sc = |t: &[Ty]| R::Scalars(t.to_vec());
    let v = R::Void;
    let mut t = Vec::new();
    let big = st(&[Ty::I64, Ty::I64]);

    // Scalars: one wasm parameter each, in order, no stack.
    t.push(row("no arguments", vec![], v.clone(), "", "", 0));
    t.push(row("one i32", vec![I32], v.clone(), "p0", "", 0));
    t.push(row("one pointer", vec![PTR], v.clone(), "p0", "", 0));
    t.push(row("one f64", vec![F64], v.clone(), "p0", "", 0));
    t.push(row("one f32", vec![F32], v.clone(), "p0", "", 0));
    t.push(row("two ints", vec![I32, I64], v.clone(), "p0 p1", "", 0));
    t.push(row(
        "mixed",
        vec![I8, F32, I64, F64],
        v.clone(),
        "p0 p1 p2 p3",
        "",
        0,
    ));
    t.push(row(
        "seven",
        rep(&I64, 7),
        v.clone(),
        "p0 p1 p2 p3 p4 p5 p6",
        "",
        0,
    ));
    t.push(row(
        "twelve",
        rep(&F64, 12),
        v.clone(),
        "p0 p1 p2 p3 p4 p5 p6 p7 p8 p9 p10 p11",
        "",
        0,
    ));
    t.push(row(
        "pointer and float",
        vec![PTR, F32],
        v.clone(),
        "p0 p1",
        "",
        0,
    ));
    t.push(row(
        "narrow",
        vec![I8, I16, I32],
        v.clone(),
        "p0 p1 p2",
        "",
        0,
    ));

    // Results: one scalar is the wasm result value.
    t.push(row("returns i32", vec![], sc(&[T32]), "", "vi0", 0));
    t.push(row("returns i8", vec![I8], sc(&[T8]), "p0", "vi0", 0));
    t.push(row("returns i16", vec![I16], sc(&[T16]), "p0", "vi0", 0));
    t.push(row("returns i64", vec![I32], sc(&[T64]), "p0", "vi0", 0));
    t.push(row(
        "returns pointer",
        vec![PTR],
        sc(&[Ty::Ptr]),
        "p0",
        "vi0",
        0,
    ));
    t.push(row("returns f32", vec![], sc(&[TF32]), "", "vf0", 0));
    t.push(row("returns f64", vec![F64], sc(&[TF64]), "p0", "vf0", 0));

    // The Jai convention: results past the first go through a pointer that is parameter 0.
    t.push(jai(row(
        "jai two ints",
        vec![],
        sc(&[T64, T64]),
        "",
        "vi0+p0",
        0,
    )));
    t.push(jai(row(
        "jai two ints with arguments",
        vec![I32, F64],
        sc(&[T64, T64]),
        "p1 p2",
        "vi0+p0",
        0,
    )));
    t.push(jai(row(
        "jai int and float",
        vec![I64],
        sc(&[T64, TF64]),
        "p1",
        "vi0+p0",
        0,
    )));
    t.push(jai(row(
        "jai float first",
        vec![],
        sc(&[TF64, T64]),
        "",
        "vf0+p0",
        0,
    )));
    t.push(jai(row(
        "jai three",
        vec![F32],
        sc(&[T32, T32, TF32]),
        "p1",
        "vi0+p0",
        0,
    )));
    t.push(jai(row("jai five", vec![], sc(&[T8; 5]), "", "vi0+p0", 0)));
    t.push(jai(row(
        "jai one result",
        vec![I64],
        sc(&[T64]),
        "p0",
        "vi0",
        0,
    )));
    t.push(jai(row(
        "jai arguments only",
        rep(&I32, 3),
        v.clone(),
        "p0 p1 p2",
        "",
        0,
    )));

    // A struct or union with one scalar member of 4 or 8 bytes (`f32`, `f64`, `i64`, pointer)
    // is that scalar.
    t.push(row(
        "struct of i64",
        vec![A(st(&[Ty::I64]))],
        v.clone(),
        "i64@0=p0",
        "",
        0,
    ));
    t.push(row(
        "struct of f64",
        vec![A(st(&[Ty::F64]))],
        v.clone(),
        "f64@0=p0",
        "",
        0,
    ));
    t.push(row(
        "struct of f32",
        vec![A(st(&[Ty::F32]))],
        v.clone(),
        "f32@0=p0",
        "",
        0,
    ));
    t.push(row(
        "struct of pointer",
        vec![A(st(&[Ty::Ptr]))],
        v.clone(),
        "i64@0=p0",
        "",
        0,
    ));
    t.push(row(
        "array of one i64",
        vec![A(arr(Ty::I64, 1))],
        v.clone(),
        "i64@0=p0",
        "",
        0,
    ));
    t.push(row(
        "after a scalar",
        vec![I32, A(st(&[Ty::F64]))],
        v.clone(),
        "p0 f64@0=p1",
        "",
        0,
    ));

    // Every other aggregate is the address of a caller copy.
    for (name, shape, out) in [
        ("struct of i32", st(&[Ty::I32]), "ind(p0,4,4)"),
        ("struct of i8", st(&[Ty::I8]), "ind(p0,1,1)"),
        ("struct of i16", st(&[Ty::I16]), "ind(p0,2,2)"),
        ("two f32", st(&[Ty::F32, Ty::F32]), "ind(p0,8,4)"),
        ("two i64", st(&[Ty::I64, Ty::I64]), "ind(p0,16,8)"),
        ("two f64", st(&[Ty::F64, Ty::F64]), "ind(p0,16,8)"),
        ("three bytes", arr(Ty::I8, 3), "ind(p0,3,1)"),
        ("three i32", st(&[Ty::I32; 3]), "ind(p0,12,4)"),
        ("long double", raw(16, 16, &[(0, Ty::F80)]), "ind(p0,16,16)"),
        (
            "packed f64 i32",
            packed(&[Ty::F64, Ty::I32]),
            "ind(p0,12,1)",
        ),
        (
            "union of i64 and f64",
            raw(8, 8, &[(0, Ty::I64), (0, Ty::F64)]),
            "ind(p0,8,8)",
        ),
        ("big array", arr(Ty::I64, 128), "ind(p0,1024,8)"),
        ("i32 and i64", st(&[Ty::I32, Ty::I64]), "ind(p0,16,8)"),
    ] {
        t.push(row(name, vec![A(shape)], v.clone(), out, "", 0));
    }

    t.push(row(
        "empty struct",
        vec![I32, A(raw(0, 1, &[])), I32],
        v.clone(),
        "p0 () p1",
        "",
        0,
    ));
    t.push(row(
        "aggregates and scalars",
        vec![
            I32,
            A(big.clone()),
            F64,
            A(st(&[Ty::I64])),
            A(raw(0, 1, &[])),
            I8,
        ],
        v.clone(),
        "p0 ind(p1,16,8) p2 i64@0=p3 () p4",
        "",
        0,
    ));

    // Aggregate results: one scalar member comes back as a wasm value, the rest through the
    // first parameter, which shifts the others by one.
    t.push(row(
        "returns struct of i64",
        vec![I32],
        R::Agg(st(&[Ty::I64])),
        "p0 -",
        "i64@0=vi0",
        0,
    ));
    t.push(row(
        "returns struct of f64",
        vec![],
        R::Agg(st(&[Ty::F64])),
        "-",
        "f64@0=vf0",
        0,
    ));
    t.push(row(
        "returns struct of f32",
        vec![F32],
        R::Agg(st(&[Ty::F32])),
        "p0 -",
        "f32@0=vf0",
        0,
    ));
    t.push(row(
        "returns empty struct",
        vec![I32],
        R::Agg(raw(0, 1, &[])),
        "p0 -",
        "",
        0,
    ));
    t.push(row(
        "returns big struct",
        vec![I32],
        R::Agg(big.clone()),
        "p1 -",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "returns struct of i32",
        vec![],
        R::Agg(st(&[Ty::I32])),
        "-",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "returns two f32",
        vec![F64],
        R::Agg(st(&[Ty::F32; 2])),
        "p1 -",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "returns three bytes",
        vec![],
        R::Agg(arr(Ty::I8, 3)),
        "-",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "returns long double",
        vec![I32],
        R::Agg(raw(16, 16, &[(0, Ty::F80)])),
        "p1 -",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "non-pod struct of i64",
        vec![I64],
        R::Forced(st(&[Ty::I64])),
        "p1 -",
        "sret p0->none",
        0,
    ));
    t.push(row(
        "hidden pointer and aggregates",
        vec![A(big.clone()), A(st(&[Ty::F64])), I32],
        R::Agg(big.clone()),
        "ind(p1,16,8) f64@0=p2 p3 -",
        "sret p0->none",
        0,
    ));

    // Variadic: the plan treats every argument as positional (the lowering refuses such a
    // signature).
    t.push(variadic(
        row("printf", vec![PTR, I32, F64], v.clone(), "p0 p1 p2", "", 0),
        1,
    ));
    t.push(variadic(
        row(
            "variadic aggregate",
            vec![PTR, A(big.clone())],
            v.clone(),
            "p0 ind(p1,16,8)",
            "",
            0,
        ),
        1,
    ));
    t
}

#[test]
fn the_table_of_signatures() {
    let rows = rows();

    assert!(rows.len() >= 60, "{} rows", rows.len());

    let mut bad = Vec::new();

    for r in &rows {
        let plan = plan_of(&r.params, &r.ret, r.var, r.conv, false);
        let got = (show_args(&plan), show_ret(&plan), plan.stack_bytes);

        if got != (r.args.to_string(), r.out.to_string(), r.stack) {
            bad.push(format!(
                "{}: expected ({:?}, {:?}, {}), got {got:?}",
                r.name, r.args, r.out, r.stack
            ));
        }

        assert_eq!(plan.vector_count_in_al, None, "{}", r.name);
        assert!(plan.clobbers.is_empty(), "{}", r.name);
    }

    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn nothing_is_clobbered_and_the_stack_is_16_aligned() {
    let plan = plan_of(&[I64], &R::Void, None, Conv::C, false);

    assert!(plan.clobbers.is_empty());
    assert_eq!(call_conv(Arch::Wasm, false).stack_align(), 16);
}

/// Every wasm parameter position an argument or the hidden pointer takes.
fn params_of(plan: &CallPlan) -> Vec<u32> {
    let mut out = Vec::new();
    let mut at = |l: &ArgLoc| match l {
        ArgLoc::Stack {
            offset,
        } => {
            assert_eq!(offset % 8, 0);
            out.push(offset / 8);
        }
        ArgLoc::Reg(r) => panic!("a register {r:?} for a wasm parameter"),
    };

    for a in &plan.args {
        match a {
            ArgPlan::Scalar {
                loc, ..
            }
            | ArgPlan::Indirect {
                loc, ..
            } => at(loc),
            ArgPlan::Pieces(ps) => ps.iter().for_each(|(_, l)| at(l)),
            ArgPlan::StackCopy {
                ..
            } => panic!("an argument area copy in wasm"),
            ArgPlan::Dropped => {}
        }
    }

    match &plan.ret {
        RetPlan::Sret {
            loc, ..
        } => at(loc),
        RetPlan::Scalars {
            spill: Some(loc), ..
        } => at(loc),
        _ => {}
    }

    out
}

struct Rng(u64);

impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        (self.0 % n as u64) as usize
    }
}

fn shapes() -> Vec<AggLayout> {
    use Ty::{F32, F64, F80, I8, I16, I32, I64};

    vec![
        st(&[I64, I64]),
        st(&[I32, I64]),
        st(&[I16, I8, I32]),
        st(&[I64; 3]),
        st(&[I64; 5]),
        st(&[F32, F32]),
        st(&[F32; 3]),
        st(&[F32; 5]),
        st(&[F64, F64]),
        st(&[F64; 4]),
        st(&[I64, F64]),
        st(&[F64, I64]),
        st(&[F32, I32, F64]),
        st(&[F64, F32, F32]),
        st(&[I8; 3]),
        arr(I8, 9),
        arr(I32, 3),
        raw(8, 8, &[(0, I64), (0, F64)]),
        packed(&[I8, I32]),
        packed(&[I8, I64, I64]),
        packed(&[F32, F32]),
        packed(&[F64, I32]),
        raw(16, 16, &[(0, F80)]),
        raw(32, 32, &[(0, I64), (8, I64), (16, I64), (24, I64)]),
        arr(I64, 128),
        raw(0, 1, &[]),
    ]
}


#[test]
fn parameters_are_numbered_without_gaps() {
    let scalars = [Ty::I8, Ty::I16, Ty::I32, Ty::I64, Ty::Ptr, Ty::F32, Ty::F64];
    let shapes = shapes();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);

    for round in 0..4000 {
        let c_conv = rng.next(4) != 0;
        let n = rng.next(15);
        let mut params = Vec::new();

        for _ in 0..n {
            params.push(if c_conv && rng.next(3) == 0 {
                A(shapes[rng.next(shapes.len())].clone())
            } else {
                S(scalars[rng.next(scalars.len())])
            });
        }

        let ret = match rng.next(if c_conv {
            4
        } else {
            2
        }) {
            0 => R::Void,
            1 => R::Scalars(
                (0..rng.next(6))
                    .map(|_| scalars[rng.next(scalars.len())])
                    .collect(),
            ),
            2 => R::Agg(shapes[rng.next(shapes.len())].clone()),
            _ => R::Forced(shapes[rng.next(shapes.len())].clone()),
        };
        let conv = if c_conv {
            Conv::C
        } else {
            Conv::Jai
        };
        let (sig, sigplan) = build(&params, &ret, None, conv, false);
        let plan = call_conv(Arch::Wasm, false).plan(&sig, &sigplan);
        let what = format!("round {round}: {} / {}", show_args(&plan), show_ret(&plan));
        let mut got = params_of(&plan);

        got.sort_unstable();

        // The positions are exactly 0..n: one per scalar and per non-empty aggregate, plus the
        // hidden pointer.
        let hidden = matches!(plan.ret, RetPlan::Sret { .. })
            || matches!(
                plan.ret,
                RetPlan::Scalars {
                    spill: Some(_),
                    ..
                }
            );
        let expected = params
            .iter()
            .filter(|p| match p {
                S(_) => true,
                A(l) => l.size > 0,
            })
            .count()
            + usize::from(hidden);

        assert_eq!(got, (0..expected as u32).collect::<Vec<_>>(), "{what}");
        assert_eq!(plan.stack_bytes, 0, "{what}");

        // The hidden pointer is first; a Jai signature has it exactly when it has more than one
        // result.
        if hidden {
            assert!(
                got.contains(&0)
                    && matches!(
                        &plan.ret,
                        RetPlan::Sret {
                            loc: ArgLoc::Stack {
                                offset: 0
                            },
                            ..
                        } | RetPlan::Scalars {
                            spill: Some(ArgLoc::Stack {
                                offset: 0
                            }),
                            ..
                        }
                    ),
                "{what}"
            );
        }

        if let RetPlan::Scalars {
            in_regs,
            spill,
        } = &plan.ret
        {
            assert_eq!(spill.is_some(), sig.returns.len() > 1, "{what}");
            assert_eq!(in_regs.len(), sig.returns.len().min(1), "{what}");
        }

        // Pieces are one scalar of the wasm types.
        for a in &plan.args {
            if let ArgPlan::Pieces(ps) = a {
                assert!(ps.len() <= 1, "{what}");

                for (p, _) in ps {
                    assert!(
                        matches!(p.ty, PieceTy::I64 | PieceTy::F32 | PieceTy::F64),
                        "{what}"
                    );
                    assert_eq!(p.offset, 0, "{what}");
                }
            }
        }
    }
}
