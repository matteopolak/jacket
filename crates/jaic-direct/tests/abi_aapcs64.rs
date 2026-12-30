//! Ours: the AAPCS64 conventions of `jaic-direct` (Linux, Apple and Windows): a table of
//! signatures with the register and stack locations worked out by hand, and a property test that
//! no two arguments overlap.
//!
//! References: "Procedure Call Standard for the Arm 64-bit Architecture" (AAPCS64, Arm IHI 0055):
//! 6.8.2 "Parameter passing rules" (stage A initialization, stage B pre-padding and extension,
//! stage C assignment, rules C.1 to C.17) and 6.9 "Result return"; Apple's "Writing ARM64 code
//! for Apple platforms" ("Pass arguments to functions correctly": packed stack arguments, the
//! variadic arguments on the stack, no even-register rule); Microsoft's "Overview of ARM64 ABI
//! conventions" ("Parameter passing": the variadic rule, `x0` for a non-POD result pointer). The
//! rows marked "clang" were also checked against `clang --target=<triple> -S` of a C caller.
use jaic::abi::{Arch, SigPlan};
use jaic::ir::{AggLayout, CAbi, Conv, Sig, Ty};
use jaic::layout::DataLayout;
use jaic_direct::abi::{ArgLoc, ArgPlan, CallPlan, PieceTy, RetPlan, call_conv};
use jaic_direct::reg::{PReg, RegClass};

/// The flavour of the convention under test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T {
    Linux,
    Apple,
    Win,
}

impl T {
    fn arch(self) -> Arch {
        if self == T::Win {
            Arch::Win64Arm
        } else {
            Arch::Aarch64
        }
    }
}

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

/// `after_this`: the signature is a member function whose hidden pointer follows its object.
fn build(
    t: T,
    params: &[P],
    ret: &R,
    varargs_from: Option<usize>,
    conv: Conv,
    after_this: bool,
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
            ret_after_this: after_this,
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
    let plan = SigPlan::new(&sig, t.arch(), &DataLayout::lp64_little());

    (sig, plan)
}

fn plan_of(
    t: T,
    params: &[P],
    ret: &R,
    varargs_from: Option<usize>,
    conv: Conv,
    after_this: bool,
) -> CallPlan {
    let (sig, plan) = build(t, params, ret, varargs_from, conv, after_this);

    call_conv(t.arch(), t == T::Apple).plan(&sig, &plan)
}

fn reg(r: PReg) -> String {
    if r.class() == RegClass::Float {
        format!("v{}", r.hw())
    } else {
        format!("x{}", r.hw())
    }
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

/// One row: the flavour, parameters, result, the index of the first variadic argument, the
/// convention, and what the plan must be: arguments, result, `stack_bytes`.
struct Row {
    name: &'static str,
    t: T,
    params: Vec<P>,
    ret: R,
    var: Option<usize>,
    conv: Conv,
    after_this: bool,
    args: String,
    out: String,
    stack: u32,
}

fn row(
    name: &'static str,
    t: T,
    params: Vec<P>,
    ret: R,
    args: impl Into<String>,
    out: impl Into<String>,
    stack: u32,
) -> Row {
    Row {
        name,
        t,
        params,
        ret,
        var: None,
        conv: Conv::C,
        after_this: false,
        args: args.into(),
        out: out.into(),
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

fn after_this(mut r: Row) -> Row {
    r.after_this = true;
    r
}

fn rep(p: &P, n: usize) -> Vec<P> {
    vec![p.clone(); n]
}

fn cat(parts: &[Vec<P>]) -> Vec<P> {
    parts.iter().flatten().cloned().collect()
}

const X8: &str = "x0 x1 x2 x3 x4 x5 x6 x7";
const V8: &str = "v0 v1 v2 v3 v4 v5 v6 v7";

mod abi_aapcs64_rows;
use abi_aapcs64_rows::rows;

fn check_rows(want: T) {
    let rows: Vec<Row> = rows().into_iter().filter(|r| r.t == want).collect();
    let mut bad = Vec::new();

    for r in &rows {
        let plan = plan_of(r.t, &r.params, &r.ret, r.var, r.conv, r.after_this);
        let got = (show_args(&plan), show_ret(&plan), plan.stack_bytes);

        if got != (r.args.clone(), r.out.clone(), r.stack) {
            bad.push(format!(
                "{}: expected ({:?}, {:?}, {}), got {got:?}",
                r.name, r.args, r.out, r.stack
            ));
        }
    }

    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_table_has_enough_signatures() {
    assert!(rows().len() >= 60, "{} rows", rows().len());
}

#[test]
fn linux_table_of_signatures() {
    check_rows(T::Linux);
}

#[test]
fn apple_table_of_signatures() {
    check_rows(T::Apple);
}

#[test]
fn windows_table_of_signatures() {
    check_rows(T::Win);
}

#[test]
fn a_call_destroys_the_caller_saved_registers_only() {
    for t in [T::Linux, T::Apple, T::Win] {
        let plan = plan_of(t, &[I64], &R::Void, None, Conv::C, false);

        // x0-x17 (x16 and x17 are veneer scratch); x18 is the platform register.
        for hw in 0..18 {
            assert!(plan.clobbers.contains(PReg::int(hw)), "{t:?} x{hw}");
        }

        for hw in 18..31 {
            assert!(!plan.clobbers.contains(PReg::int(hw)), "{t:?} x{hw}");
        }

        // v8-v15 keep their low halves; the rest are destroyed.
        for hw in (0..8).chain(16..32) {
            assert!(plan.clobbers.contains(PReg::float(hw)), "{t:?} v{hw}");
        }

        for hw in 8..16 {
            assert!(!plan.clobbers.contains(PReg::float(hw)), "{t:?} v{hw}");
        }

        assert_eq!(call_conv(t.arch(), t == T::Apple).stack_align(), 16);
    }
}

/// A stack interval: (start, end, alignment).
fn stack_use(plan: &CallPlan, sig: &Sig, t: T) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::new();

    for (i, a) in plan.args.iter().enumerate() {
        let variadic = sig.c_varargs && i >= sig.c_fixed as usize;
        let packed = t == T::Apple && !variadic;

        match a {
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Stack {
                    offset,
                },
            } => {
                let (size, align) = match ty {
                    Ty::I8 => (1, 1),
                    Ty::I16 => (2, 2),
                    Ty::I32 | Ty::F32 => (4, 4),
                    Ty::F80 | Ty::F128 => (16, 16),
                    _ => (8, 8),
                };

                if packed {
                    out.push((*offset, offset + size, align));
                } else {
                    out.push((*offset, offset + size.max(8), align.max(8)));
                }
            }
            ArgPlan::Indirect {
                loc: ArgLoc::Stack {
                    offset,
                },
                ..
            } => out.push((*offset, offset + 8, 8)),
            ArgPlan::StackCopy {
                offset,
                size,
                align,
            } => out.push((*offset, offset + size, *align)),
            ArgPlan::Pieces(pieces) => {
                for (_, loc) in pieces {
                    if let ArgLoc::Stack {
                        offset,
                    } = loc
                    {
                        out.push((*offset, offset + 8, 8));
                    }
                }
            }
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

/// The shapes of `tests/compiler/native/c-aggregate-abi/generate.py`, as layouts, and the AAPCS64
/// ones: 16-byte alignment and the homogeneous float aggregates.
fn shapes() -> Vec<AggLayout> {
    use Ty::{F32, F64, I8, I16, I32, I64};

    vec![
        st(&[I64, I64]),
        st(&[I32, I64]),
        st(&[I16, I8, I32]),
        st(&[I64; 3]),
        st(&[I64; 5]),
        st(&[F32, F32]),
        st(&[F32; 3]),
        st(&[F32; 4]),
        st(&[F32; 5]),
        st(&[F64, F64]),
        st(&[F64; 3]),
        st(&[F64; 4]),
        st(&[I64, F64]),
        st(&[F64, I64]),
        st(&[F32, I32, F64]),
        st(&[F64, F32, F32]),
        st(&[I8; 3]),
        arr(I8, 9),
        arr(I32, 3),
        arr(F32, 2),
        raw(8, 8, &[(0, I64), (0, F64)]),
        packed(&[I8, I32]),
        packed(&[I8, I64, I64]),
        packed(&[F32, F32]),
        packed(&[F64, I32]),
        raw(16, 16, &[(0, I64), (8, I64)]),
        raw(32, 16, &[(0, I64), (8, I64), (16, I64), (24, I64)]),
        arr(I64, 128),
        raw(0, 1, &[]),
    ]
}

#[test]
fn no_two_arguments_overlap() {
    let mut scalars = vec![Ty::I8, Ty::I16, Ty::I32, Ty::I64, Ty::Ptr, Ty::F32, Ty::F64];
    let shapes = shapes();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);

    for round in 0..6000 {
        let t = [T::Linux, T::Apple, T::Win][round % 3];
        let c_conv = rng.next(4) != 0;
        let n = rng.next(16);

        // A quad `long double` scalar exists only where the target has one.
        scalars.truncate(7);

        if t == T::Linux {
            scalars.push(Ty::F128);
        }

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
        let this = c_conv && t == T::Win && matches!(ret, R::Forced(_)) && rng.next(2) == 0;
        let (sig, sigplan) = build(t, &params, &ret, var, conv, this);
        let plan = call_conv(t.arch(), t == T::Apple).plan(&sig, &sigplan);
        let what = format!(
            "round {round} {t:?}: {} / {}",
            show_args(&plan),
            show_ret(&plan)
        );

        // Every register is used once; there are eight of each class.
        let mut regs = registers_of(&plan);

        if let RetPlan::Sret {
            loc: ArgLoc::Reg(r),
            ..
        } = &plan.ret
        {
            regs.push(*r);
        }

        let total = regs.len();

        regs.sort();
        regs.dedup();
        assert_eq!(regs.len(), total, "{what}");

        let ints = regs
            .iter()
            .filter(|r| r.class() == RegClass::Int && r.hw() != 8)
            .count();
        let floats = regs.iter().filter(|r| r.class() == RegClass::Float).count();

        assert!(ints <= 8 && floats <= 8, "{what}");
        assert!(
            regs.iter().all(|r| r.hw() < 8 || r.hw() == 8 && ints <= 8),
            "{what}"
        );

        // Stack locations are aligned, disjoint, and inside `stack_bytes`.
        let mut uses = stack_use(&plan, &sig, t);

        uses.sort_unstable();

        for u in &uses {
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

        assert_eq!(plan.stack_bytes % 16, 0, "{what}");

        // A register piece is in a register of its class (Windows variadic pieces are integers).
        for a in &plan.args {
            if let ArgPlan::Pieces(ps) = a {
                for (p, l) in ps {
                    let float = matches!(p.ty, PieceTy::F32 | PieceTy::F64);

                    if let ArgLoc::Reg(r) = l {
                        assert_eq!(r.class() == RegClass::Float, float, "{what}");
                    }
                }
            }
        }

        // Once an argument of a class went to the stack, no later one of that class is in a
        // register (the counter is set to 8), except Apple's variadic ones, which are all there.
        let (mut int_full, mut float_full) = (false, false);

        for a in &plan.args {
            let (class, reg) = match a {
                ArgPlan::Scalar {
                    ty,
                    loc,
                } => (
                    ty.is_float() && !(t == T::Win && sig.c_varargs),
                    matches!(loc, ArgLoc::Reg(_)),
                ),
                ArgPlan::Indirect {
                    loc, ..
                } => (false, matches!(loc, ArgLoc::Reg(_))),
                ArgPlan::Pieces(ps) => (
                    ps.first()
                        .is_some_and(|(p, _)| matches!(p.ty, PieceTy::F32 | PieceTy::F64)),
                    true,
                ),
                _ => continue,
            };

            if matches!(a, ArgPlan::Pieces(ps) if ps.is_empty()) {
                continue;
            }

            let full = if class {
                &mut float_full
            } else {
                &mut int_full
            };

            assert!(!(*full && reg), "{what}: a register after the stack");

            if !reg {
                *full = true;
            }
        }
    }
}
