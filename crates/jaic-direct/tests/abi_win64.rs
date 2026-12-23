//! Ours: the Microsoft x64 convention of `jaic-direct`: a table of signatures with the register
//! and stack locations worked out by hand from the ABI document, and property tests that no two
//! arguments overlap.
//!
//! References are to Microsoft Learn, "x64 calling convention" (C++ ABI documentation):
//! "Parameter passing" (four slots by position, `rcx, rdx, r8, r9` or `xmm0-xmm3`, the rest on
//! the stack, aggregates of 1, 2, 4 or 8 bytes as integers and the others by reference),
//! "Return values" (`rax`, `xmm0`, hidden pointer in `rcx` returned in `rax`), "Varargs" (floats
//! duplicated in the integer register) and "Caller/callee space allocation" (32 bytes of home
//! space); "x64 type and storage layout" for aggregates; "Member functions" for the hidden
//! pointer after `this`.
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
    let plan = SigPlan::new(&sig, Arch::Win64, &DataLayout::lp64_little());

    (sig, plan)
}

fn plan_of(params: &[P], ret: &R, varargs_from: Option<usize>, conv: Conv, this: bool) -> CallPlan {
    let (sig, plan) = build(params, ret, varargs_from, conv, this);

    call_conv(Arch::Win64, false).plan(&sig, &plan)
}

fn reg(r: PReg) -> String {
    if r.class() == jaic_direct::reg::RegClass::Float {
        return format!("xmm{}", r.hw());
    }

    ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi"]
        .get(r.hw() as usize)
        .map_or_else(|| format!("r{}", r.hw()), |s| (*s).to_string())
}

fn loc(l: ArgLoc) -> String {
    match l {
        ArgLoc::Reg(r) => reg(r),
        ArgLoc::Stack {
            offset,
        } => format!("s{offset}"),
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
    this: bool,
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
        this: false,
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

/// A C++ member function: the hidden result pointer follows the first argument.
fn member(mut r: Row) -> Row {
    r.this = true;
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

    // "Parameter passing": positional slots; the integer and the float register of a slot are
    // the same slot. The worked examples of the document are `func1(int, int, int, int, int,
    // int)` (a-d in registers, e and f on the stack at 32 and 40) and `func2(int, double, int,
    // float)` (rcx, xmm1, r8, xmm3).
    t.push(row("no arguments", vec![], v.clone(), "", "", 32));
    t.push(row("one i32", vec![I32], v.clone(), "rcx", "", 32));
    t.push(row("pointer", vec![PTR], v.clone(), "rcx", "", 32));
    t.push(row(
        "four ints",
        rep(&I64, 4),
        v.clone(),
        "rcx rdx r8 r9",
        "",
        32,
    ));
    t.push(row(
        "five ints",
        rep(&I64, 5),
        v.clone(),
        "rcx rdx r8 r9 s32",
        "",
        48,
    ));
    t.push(row(
        "document func1",
        rep(&I32, 6),
        v.clone(),
        "rcx rdx r8 r9 s32 s40",
        "",
        48,
    ));
    t.push(row(
        "seven ints",
        rep(&I64, 7),
        v.clone(),
        "rcx rdx r8 r9 s32 s40 s48",
        "",
        64,
    ));
    t.push(row(
        "ten ints",
        rep(&I8, 10),
        v.clone(),
        "rcx rdx r8 r9 s32 s40 s48 s56 s64 s72",
        "",
        80,
    ));
    t.push(row(
        "f64 then i32",
        vec![F64, I32],
        v.clone(),
        "xmm0 rdx",
        "",
        32,
    ));
    t.push(row(
        "document func2",
        vec![I32, F64, I32, F32],
        v.clone(),
        "rcx xmm1 r8 xmm3",
        "",
        32,
    ));
    t.push(row(
        "i32 f32 f64 i64",
        vec![I32, F32, F64, I64],
        v.clone(),
        "rcx xmm1 xmm2 r9",
        "",
        32,
    ));
    t.push(row(
        "two ints two floats",
        vec![I64, I64, F64, F64],
        v.clone(),
        "rcx rdx xmm2 xmm3",
        "",
        32,
    ));
    t.push(row(
        "four floats",
        rep(&F64, 4),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3",
        "",
        32,
    ));
    t.push(row(
        "five floats",
        rep(&F32, 5),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 s32",
        "",
        48,
    ));
    t.push(row(
        "narrow and float",
        vec![F32, I8, I16, F64],
        v.clone(),
        "xmm0 rdx r8 xmm3",
        "",
        32,
    ));
    t.push(row(
        "alternating past four",
        vec![PTR, F64, PTR, F64, F64],
        v.clone(),
        "rcx xmm1 r8 xmm3 s32",
        "",
        48,
    ));
    t.push(row(
        "eight mixed",
        vec![I32, F64, I32, F64, F32, I64, F64, I8],
        v.clone(),
        "rcx xmm1 r8 xmm3 s32 s40 s48 s56",
        "",
        64,
    ));

    // "Return values": `rax` for an integer or a pointer, `xmm0` for a float.
    t.push(row("returns i32", vec![], sc(&[T32]), "", "rax", 32));
    t.push(row("returns i8", vec![I8], sc(&[T8]), "rcx", "rax", 32));
    t.push(row("returns i16", vec![I16], sc(&[T16]), "rcx", "rax", 32));
    t.push(row(
        "returns pointer",
        vec![PTR],
        sc(&[Ty::Ptr]),
        "rcx",
        "rax",
        32,
    ));
    t.push(row(
        "returns f64",
        vec![F64],
        sc(&[TF64]),
        "xmm0",
        "xmm0",
        32,
    ));
    t.push(row(
        "returns f32",
        vec![I32],
        sc(&[TF32]),
        "rcx",
        "xmm0",
        32,
    ));

    // The Jai convention shares the slots; results past two integers and one float come back in
    // 8-byte slots after the arguments.
    t.push(jai(row(
        "jai int and float",
        vec![I64],
        sc(&[T64, TF64]),
        "rcx",
        "rax,xmm0",
        32,
    )));
    t.push(jai(row(
        "jai two ints",
        vec![],
        sc(&[T64, T64]),
        "",
        "rax,rdx",
        32,
    )));
    t.push(jai(row(
        "jai two floats",
        vec![],
        sc(&[TF64, TF64]),
        "",
        "xmm0+s32",
        48,
    )));
    t.push(jai(row(
        "jai three results",
        vec![],
        sc(&[T64, TF64, T64]),
        "",
        "rax,xmm0,rdx",
        32,
    )));
    t.push(jai(row(
        "jai three ints",
        vec![],
        sc(&[T64, T64, T64]),
        "",
        "rax,rdx+s32",
        48,
    )));
    t.push(jai(row(
        "jai float int float",
        vec![],
        sc(&[TF64, T64, TF64]),
        "",
        "xmm0,rax+s32",
        48,
    )));
    t.push(jai(row(
        "jai spill after stack arguments",
        rep(&I64, 5),
        sc(&[T64, T64]),
        "rcx rdx r8 r9 s32",
        "rax,rdx",
        48,
    )));
    t.push(jai(row(
        "jai spill after register arguments",
        rep(&I64, 4),
        sc(&[T64, T64, T64]),
        "rcx rdx r8 r9",
        "rax,rdx+s32",
        48,
    )));
    t.push(jai(row(
        "jai four results",
        vec![],
        sc(&[T32; 4]),
        "",
        "rax,rdx+s32",
        48,
    )));
    t.push(jai(row(
        "jai floats in slots",
        vec![F64, I64],
        sc(&[T64]),
        "xmm0 rdx",
        "rax",
        32,
    )));

    // "x64 type and storage layout": an aggregate of 1, 2, 4 or 8 bytes is one integer in its
    // slot, whatever its members.
    for (name, shape, out) in [
        ("struct of i8", st(&[Ty::I8]), "i8@0=rcx"),
        ("struct of i16", st(&[Ty::I16]), "i16@0=rcx"),
        ("struct of i32", st(&[Ty::I32]), "i32@0=rcx"),
        ("struct of f32", st(&[Ty::F32]), "i32@0=rcx"),
        ("struct of i64", st(&[Ty::I64]), "i64@0=rcx"),
        ("struct of f64", st(&[Ty::F64]), "i64@0=rcx"),
        ("two f32", st(&[Ty::F32, Ty::F32]), "i64@0=rcx"),
        ("two i32", st(&[Ty::I32, Ty::I32]), "i64@0=rcx"),
        ("two i16", st(&[Ty::I16, Ty::I16]), "i32@0=rcx"),
        ("four i8", st(&[Ty::I8; 4]), "i32@0=rcx"),
        ("i8 and i16", st(&[Ty::I8, Ty::I16]), "i32@0=rcx"),
        ("i32 and i8", st(&[Ty::I32, Ty::I8]), "i64@0=rcx"),
    ] {
        t.push(row(name, vec![A(shape)], v.clone(), out, "", 32));
    }

    // Anything else is the address of a caller copy in the slot.
    for (name, shape, out) in [
        ("three bytes", arr(Ty::I8, 3), "ind(rcx,3,1)"),
        ("five bytes", packed(&[Ty::I8, Ty::I32]), "ind(rcx,5,1)"),
        ("two i64", st(&[Ty::I64, Ty::I64]), "ind(rcx,16,8)"),
        ("three i32", st(&[Ty::I32; 3]), "ind(rcx,12,4)"),
        ("three i64", arr(Ty::I64, 3), "ind(rcx,24,8)"),
        ("two f64", st(&[Ty::F64, Ty::F64]), "ind(rcx,16,8)"),
        ("three f32", st(&[Ty::F32; 3]), "ind(rcx,12,4)"),
        (
            "long double",
            raw(16, 16, &[(0, Ty::F80)]),
            "ind(rcx,16,16)",
        ),
        ("big array", arr(Ty::I64, 128), "ind(rcx,1024,8)"),
    ] {
        t.push(row(name, vec![A(shape)], v.clone(), out, "", 32));
    }

    t.push(row(
        "empty struct",
        vec![I32, A(raw(0, 1, &[])), I32],
        v.clone(),
        "rcx () rdx",
        "",
        32,
    ));
    t.push(row(
        "indirect takes a slot",
        vec![I64, A(big.clone()), I64, I64, I64],
        v.clone(),
        "rcx ind(rdx,16,8) r8 r9 s32",
        "",
        48,
    ));
    t.push(row(
        "small struct on the stack",
        vec![I64, I64, I64, I64, A(st(&[Ty::I32]))],
        v.clone(),
        "rcx rdx r8 r9 copy(32,4,8)",
        "",
        48,
    ));
    t.push(row(
        "pointer to a copy on the stack",
        vec![I64, I64, I64, I64, A(big.clone())],
        v.clone(),
        "rcx rdx r8 r9 ind(s32,16,8)",
        "",
        48,
    ));
    t.push(row(
        "struct after a float",
        vec![F64, A(st(&[Ty::I32]))],
        v.clone(),
        "xmm0 i32@0=rdx",
        "",
        32,
    ));
    t.push(row(
        "struct in the fourth slot",
        vec![I64, F64, F64, A(st(&[Ty::F64])), I32],
        v.clone(),
        "rcx xmm1 xmm2 i64@0=r9 s32",
        "",
        48,
    ));

    // "Return values" of aggregates: 1, 2, 4 or 8 bytes in `rax`, others through the hidden
    // pointer, which is the first argument and comes back in `rax`.
    t.push(row(
        "returns small struct",
        vec![I32],
        R::Agg(st(&[Ty::I32])),
        "rcx -",
        "i32@0=rax",
        32,
    ));
    t.push(row(
        "returns struct of f64",
        vec![],
        R::Agg(st(&[Ty::F64])),
        "-",
        "i64@0=rax",
        32,
    ));
    t.push(row(
        "returns two f32",
        vec![],
        R::Agg(st(&[Ty::F32; 2])),
        "-",
        "i64@0=rax",
        32,
    ));
    t.push(row(
        "returns struct of i8",
        vec![],
        R::Agg(st(&[Ty::I8])),
        "-",
        "i8@0=rax",
        32,
    ));
    t.push(row(
        "returns empty struct",
        vec![I32],
        R::Agg(raw(0, 1, &[])),
        "rcx -",
        "",
        32,
    ));
    t.push(row(
        "returns big struct",
        vec![I32],
        R::Agg(big.clone()),
        "rdx -",
        "sret rcx->rax",
        32,
    ));
    t.push(row(
        "returns three bytes",
        vec![],
        R::Agg(arr(Ty::I8, 3)),
        "-",
        "sret rcx->rax",
        32,
    ));
    t.push(row(
        "returns long double",
        vec![],
        R::Agg(raw(16, 16, &[(0, Ty::F80)])),
        "-",
        "sret rcx->rax",
        32,
    ));
    t.push(row(
        "non-pod small struct",
        vec![I64],
        R::Forced(st(&[Ty::I32])),
        "rdx -",
        "sret rcx->rax",
        32,
    ));
    t.push(row(
        "hidden pointer pushes arguments out",
        rep(&I64, 4),
        R::Agg(big.clone()),
        "rdx r8 r9 s32 -",
        "sret rcx->rax",
        48,
    ));
    t.push(row(
        "float after hidden pointer",
        vec![F64],
        R::Agg(big.clone()),
        "xmm1 -",
        "sret rcx->rax",
        32,
    ));
    t.push(row(
        "struct after hidden pointer",
        vec![A(st(&[Ty::I64]))],
        R::Agg(big.clone()),
        "i64@0=rdx -",
        "sret rcx->rax",
        32,
    ));

    // "Member functions": the hidden pointer follows `this`.
    t.push(member(row(
        "member returns big",
        vec![PTR, I32],
        R::Agg(big.clone()),
        "rcx r8 -",
        "sret rdx->rax",
        32,
    )));
    t.push(member(row(
        "member with stack arguments",
        vec![PTR, I64, I64, I64],
        R::Agg(big.clone()),
        "rcx r8 r9 s32 -",
        "sret rdx->rax",
        48,
    )));
    t.push(member(row(
        "member returns small",
        vec![PTR, I32],
        R::Agg(st(&[Ty::I32])),
        "rcx rdx -",
        "i32@0=rax",
        32,
    )));
    t.push(member(row(
        "member non-pod",
        vec![PTR],
        R::Forced(st(&[Ty::I32])),
        "rcx -",
        "sret rdx->rax",
        32,
    )));
    t.push(member(row(
        "member only this",
        vec![PTR],
        R::Agg(big.clone()),
        "rcx -",
        "sret rdx->rax",
        32,
    )));

    // "Varargs": a variadic float is in the integer register of its slot as well (the plan
    // names the `xmm` register); everything else is as for fixed arguments.
    t.push(variadic(
        row(
            "printf",
            vec![PTR, I32, F64],
            v.clone(),
            "rcx rdx xmm2",
            "",
            32,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "float varargs past four",
            vec![PTR, F64, F64, F64, F64],
            v.clone(),
            "rcx xmm1 xmm2 xmm3 s32",
            "",
            48,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "variadic big struct",
            vec![PTR, A(big.clone())],
            v.clone(),
            "rcx ind(rdx,16,8)",
            "",
            32,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "variadic small float struct",
            vec![PTR, A(st(&[Ty::F32; 2]))],
            v.clone(),
            "rcx i64@0=rdx",
            "",
            32,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "variadic returns big",
            vec![PTR, I32],
            R::Agg(big.clone()),
            "rdx - r8",
            "sret rcx->rax",
            32,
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
        let plan = plan_of(&r.params, &r.ret, r.var, r.conv, r.this);
        let got = (show_args(&plan), show_ret(&plan), plan.stack_bytes);

        if got != (r.args.to_string(), r.out.to_string(), r.stack) {
            bad.push(format!(
                "{}: expected ({:?}, {:?}, {}), got {got:?}",
                r.name, r.args, r.out, r.stack
            ));
        }

        assert_eq!(plan.vector_count_in_al, None, "{}", r.name);
    }

    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_call_destroys_the_caller_saved_registers_only() {
    let plan = plan_of(&[I64], &R::Void, None, Conv::C, false);

    // "Register usage": rax, rcx, rdx, r8-r11 and xmm0-xmm5 are volatile.
    for hw in [0, 1, 2, 8, 9, 10, 11] {
        assert!(plan.clobbers.contains(PReg::int(hw)), "r{hw}");
    }

    for hw in [3, 5, 6, 7, 12, 13, 14, 15] {
        assert!(!plan.clobbers.contains(PReg::int(hw)), "r{hw}");
    }

    assert!((0..6).all(|hw| plan.clobbers.contains(PReg::float(hw))));
    assert!((6..16).all(|hw| !plan.clobbers.contains(PReg::float(hw))));
    assert_eq!(call_conv(Arch::Win64, false).stack_align(), 16);
}

/// A stack interval: (start, end, alignment).
fn stack_use(plan: &CallPlan, sig: &Sig) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::new();

    for a in &plan.args {
        match a {
            ArgPlan::Scalar {
                loc: ArgLoc::Stack {
                    offset,
                },
                ..
            }
            | ArgPlan::Indirect {
                loc: ArgLoc::Stack {
                    offset,
                },
                ..
            } => out.push((*offset, offset + 8, 8)),
            ArgPlan::Pieces(ps) => {
                for (_, l) in ps {
                    if let ArgLoc::Stack {
                        offset,
                    } = l
                    {
                        out.push((*offset, offset + 8, 8));
                    }
                }
            }
            ArgPlan::StackCopy {
                offset,
                size,
                align,
            } => out.push((*offset, offset + size.next_multiple_of(8), *align)),
            _ => {}
        }
    }

    if let RetPlan::Scalars {
        in_regs,
        spill: Some(ArgLoc::Stack {
            offset,
        }),
    } = &plan.ret
    {
        let n = (sig.returns.len() - in_regs.len()) as u32;

        out.push((*offset, offset + 8 * n, 8));
    }

    out
}

/// The slot number of an argument register, `None` for any other register.
fn slot_of(r: PReg) -> Option<usize> {
    let ints = [1, 2, 8, 9];

    match r.class() {
        jaic_direct::reg::RegClass::Int => ints.iter().position(|&h| h == r.hw()),
        jaic_direct::reg::RegClass::Float => (r.hw() < 4).then_some(r.hw() as usize),
    }
}

/// The registers the arguments and the hidden pointer are in.
fn registers_of(plan: &CallPlan) -> Vec<PReg> {
    let mut out = Vec::new();

    for a in &plan.args {
        match a {
            ArgPlan::Scalar {
                loc: ArgLoc::Reg(r),
                ..
            }
            | ArgPlan::Indirect {
                loc: ArgLoc::Reg(r),
                ..
            } => out.push(*r),
            ArgPlan::Pieces(ps) => {
                for (_, l) in ps {
                    if let ArgLoc::Reg(r) = l {
                        out.push(*r);
                    }
                }
            }
            _ => {}
        }
    }

    if let RetPlan::Sret {
        loc: ArgLoc::Reg(r),
        ..
    } = &plan.ret
    {
        out.push(*r);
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
fn no_two_arguments_overlap() {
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
        let var =
            (c_conv && rng.next(4) == 0 && !params.is_empty()).then(|| rng.next(params.len()));
        let conv = if c_conv {
            Conv::C
        } else {
            Conv::Jai
        };
        let this = c_conv && !params.is_empty() && rng.next(3) == 0;
        let (sig, sigplan) = build(&params, &ret, var, conv, this);
        let plan = call_conv(Arch::Win64, false).plan(&sig, &sigplan);
        let what = format!("round {round}: {} / {}", show_args(&plan), show_ret(&plan));

        // Registers: each used once, of the four slots; a slot has one register in use, and
        // the slots in use are 0, 1, ... with no gap.
        let regs = registers_of(&plan);
        let mut slots: Vec<usize> = regs
            .iter()
            .map(|r| {
                slot_of(*r).unwrap_or_else(|| panic!("{what}: {r:?} is not an argument register"))
            })
            .collect();

        slots.sort_unstable();

        let count = slots.len();

        slots.dedup();
        assert_eq!(slots.len(), count, "{what}: a slot is used twice");
        assert!(slots.iter().enumerate().all(|(i, s)| i == *s), "{what}");

        // Stack locations start at the home space, are aligned and disjoint, and end inside
        // `stack_bytes`; once an argument is on the stack all four slots are in registers.
        let mut uses = stack_use(&plan, &sig);

        uses.sort_unstable();

        for u in &uses {
            assert!(u.0 >= 32, "{what}: {u:?} is in the home space");
            assert_eq!(u.0 % u.2, 0, "{what}: {u:?} is not aligned");
            assert!(
                u.1 <= plan.stack_bytes,
                "{what}: {u:?} past {}",
                plan.stack_bytes
            );
        }

        for w in uses.windows(2) {
            assert!(w[0].1 <= w[1].0, "{what}: {:?} overlaps {:?}", w[0], w[1]);
        }

        if uses.iter().any(|u| u.0 >= 32) && !matches!(plan.ret, RetPlan::Scalars { .. }) {
            assert_eq!(slots.len(), 4, "{what}: stack use with free slots");
        }

        assert_eq!(plan.stack_bytes % 16, 0, "{what}");
        assert!(plan.stack_bytes >= 32, "{what}");
        assert_eq!(plan.vector_count_in_al, None, "{what}");

        // A register piece is an integer in an integer register.
        for a in &plan.args {
            if let ArgPlan::Pieces(ps) = a {
                for (p, l) in ps {
                    assert!(
                        matches!(
                            p.ty,
                            PieceTy::I8 | PieceTy::I16 | PieceTy::I32 | PieceTy::I64
                        ),
                        "{what}"
                    );

                    if let ArgLoc::Reg(r) = l {
                        assert_eq!(r.class(), jaic_direct::reg::RegClass::Int, "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_variadic_float_in_a_register_slot_is_copied_to_the_integer_register_of_the_slot() {
    // printf(fmt, i32, f64 in slot 2, f64 in slot 3, f64 on the stack): only the register slots.
    let plan = plan_of(
        &[PTR, I32, F64, F64, F64],
        &R::Void,
        Some(2),
        Conv::C,
        false,
    );

    assert_eq!(
        plan.float_copies,
        vec![(2, PReg::int(8)), (3, PReg::int(9))]
    );

    // A fixed float parameter is the callee's own and is not copied.
    let plan = plan_of(&[PTR, F64, F64], &R::Void, Some(2), Conv::C, false);

    assert_eq!(plan.float_copies, vec![(2, PReg::int(8))]);
    assert!(
        plan_of(&[F64, F64], &R::Void, None, Conv::C, false)
            .float_copies
            .is_empty()
    );
}
