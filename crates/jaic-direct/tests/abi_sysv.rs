//! Ours: the System V x86-64 conventions of `jaic-direct`: a table of signatures with the
//! register and stack locations worked out by hand from the psABI, and a property test that no
//! two arguments overlap.
//!
//! References are to the "System V Application Binary Interface, AMD64 Architecture Processor
//! Supplement" (draft 0.99.x): 3.2.3 "Parameter Passing" (classification, the register
//! assignment, the memory class and the stack layout), 3.2.3 "Returning of Values", and 3.5.7
//! "Variable Argument Lists" (`al` carries the vector register count).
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

fn build(params: &[P], ret: &R, varargs_from: Option<usize>, conv: Conv) -> (Sig, SigPlan) {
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
            ret_after_this: false,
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
    let plan = SigPlan::new(&sig, Arch::X86_64, &DataLayout::lp64_little());

    (sig, plan)
}

fn plan_of(params: &[P], ret: &R, varargs_from: Option<usize>, conv: Conv) -> CallPlan {
    let (sig, plan) = build(params, ret, varargs_from, conv);

    call_conv(Arch::X86_64, false).plan(&sig, &plan)
}

fn reg(r: PReg) -> String {
    if r.class() == jaic_direct::reg::RegClass::Float {
        return format!("xmm{}", r.hw());
    }

    [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9",
    ]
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
/// what the plan must be: arguments, result, `stack_bytes`, `al`.
struct Row {
    name: &'static str,
    params: Vec<P>,
    ret: R,
    var: Option<usize>,
    conv: Conv,
    args: &'static str,
    out: &'static str,
    stack: u32,
    al: Option<u8>,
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
        al: None,
    }
}

fn jai(mut r: Row) -> Row {
    r.conv = Conv::Jai;
    r
}

fn variadic(mut r: Row, from: usize, al: u8) -> Row {
    r.var = Some(from);
    r.al = Some(al);
    r
}

fn rep(p: &P, n: usize) -> Vec<P> {
    vec![p.clone(); n]
}

fn cat(a: Vec<P>, b: Vec<P>) -> Vec<P> {
    a.into_iter().chain(b).collect()
}

mod abi_sysv_rows;
use abi_sysv_rows::rows;

#[test]
fn the_table_of_signatures() {
    let rows = rows();

    assert!(rows.len() >= 60, "{} rows", rows.len());

    let mut bad = Vec::new();

    for r in &rows {
        let plan = plan_of(&r.params, &r.ret, r.var, r.conv);
        let got = (
            show_args(&plan),
            show_ret(&plan),
            plan.stack_bytes,
            plan.vector_count_in_al,
        );

        if got != (r.args.to_string(), r.out.to_string(), r.stack, r.al) {
            bad.push(format!(
                "{}: expected ({:?}, {:?}, {}, {:?}), got {got:?}",
                r.name, r.args, r.out, r.stack, r.al
            ));
        }
    }

    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_call_destroys_the_caller_saved_registers_only() {
    let plan = plan_of(&[I64], &R::Void, None, Conv::C);

    for hw in [0, 1, 2, 6, 7, 8, 9, 10, 11] {
        assert!(plan.clobbers.contains(PReg::int(hw)), "r{hw}");
    }

    for hw in [3, 5, 12, 13, 14, 15] {
        assert!(!plan.clobbers.contains(PReg::int(hw)), "r{hw}");
    }

    assert!((0..16).all(|hw| plan.clobbers.contains(PReg::float(hw))));
    assert_eq!(call_conv(Arch::X86_64, false).stack_align(), 16);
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

/// The shapes of `tests/compiler/native/c-aggregate-abi/generate.py`, as layouts.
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
        let (sig, sigplan) = build(&params, &ret, var, conv);
        let plan = call_conv(Arch::X86_64, false).plan(&sig, &sigplan);
        let what = format!("round {round}: {} / {}", show_args(&plan), show_ret(&plan));

        // Every register is used once, and the counts are the ABI's.
        let mut regs = registers_of(&plan);
        let total = regs.len();

        regs.sort();
        regs.dedup();
        assert_eq!(regs.len(), total, "{what}");
        assert!(
            regs.iter()
                .filter(|r| r.class() == jaic_direct::reg::RegClass::Int)
                .count()
                <= 6,
            "{what}"
        );
        assert!(
            regs.iter()
                .filter(|r| r.class() == jaic_direct::reg::RegClass::Float)
                .count()
                <= 8,
            "{what}"
        );

        let vectors = regs
            .iter()
            .filter(|r| r.class() == jaic_direct::reg::RegClass::Float)
            .count();

        assert_eq!(
            plan.vector_count_in_al,
            sig.c_varargs.then_some(vectors as u8),
            "{what}"
        );

        // Stack locations are aligned, disjoint, and inside `stack_bytes`.
        let mut uses = stack_use(&plan, &sig);

        uses.sort_unstable();

        for u in &uses {
            assert_eq!(u.0 % u.2, 0, "{what}: {u:?} is not aligned");
            assert!(u.2 >= 8, "{what}");
            assert!(
                u.1 <= plan.stack_bytes,
                "{what}: {u:?} past {}",
                plan.stack_bytes
            );
        }

        for w in uses.windows(2) {
            assert!(w[0].1 <= w[1].0, "{what}: {:?} overlaps {:?}", w[0], w[1]);
        }

        assert_eq!(plan.stack_bytes % 16, 0, "{what}");

        // A register piece is in a register of its class.
        for a in &plan.args {
            if let ArgPlan::Pieces(ps) = a {
                for (p, l) in ps {
                    let float = matches!(p.ty, PieceTy::F32 | PieceTy::F64);

                    if let ArgLoc::Reg(r) = l {
                        assert_eq!(
                            r.class() == jaic_direct::reg::RegClass::Float,
                            float,
                            "{what}"
                        );
                    }
                }
            }
        }
    }
}
