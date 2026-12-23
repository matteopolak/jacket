//! What a backend compiles itself, and the rewrite of the rest.
//!
//! A backend states its [`Capabilities`]. [`legalize_func`] then rewrites what it can into IR the
//! backend has (a 128-bit integer operation into 64-bit halves) and [`first_gap`] names the first
//! construct that is still beyond it, so each reason a build moves to another backend is one
//! entry of [`Gap`] here and not a table kept in step by hand in the backend.
//!
//! `float16`, `float128` and `long double` arithmetic a backend lacks becomes a call to the
//! matching procedure of `stdlib/internal/soft-numbers`. The compiler instantiates the ones the
//! program needs once it knows what the backend lacks (`Compiler::instantiate_soft_routines`) and
//! records them in `Program::soft_float_routines`; [`legalize_func`] replaces each operation with
//! the call.
use std::borrow::Cow;

use super::{
    BinOp, CallInst, Callee, CmpOp, ConvOp, Func, FuncId, Inst, Intrinsic, IntrinsicInst, Program,
    Ty, Val, WideFloat, WideIntArith as Arith, WideIntOp, WideOp,
};
use crate::fxhash::HashMap;

/// What a backend lowers itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Capabilities {
    /// `s128` and `u128` addition, multiplication, shifts, comparisons and the rest on values in
    /// memory. Without it the operations that 64-bit halves express are rewritten into them.
    pub int128: bool,
    /// Routines for the 128-bit operations the backend has no instructions for: division,
    /// remainder and float conversions always, and with no `int128` multiplication and shifts
    /// too (`__divti3`, `__floattidf`...). Windows toolchains have none.
    pub int128_routines: bool,
    /// `float16` arithmetic.
    pub float16: bool,
    /// `float128` arithmetic.
    pub float128: bool,
    /// x87 `long double` arithmetic.
    pub x87: bool,
    /// A C aggregate that holds only an x87 `long double` as a parameter or result (x86-64
    /// System V: the argument is on the stack, 16-byte aligned, and the result is in `st(0)`).
    pub x87_aggregates: bool,
    /// A C aggregate of binary128 `long double`s passed in vector registers (`AArch64` outside
    /// Apple), as a parameter or result.
    pub quad_aggregates: bool,
    /// The SSE4.2 string compares of `#asm` (`pcmpistri`, `pcmpestri`, `pcmpistrm`,
    /// `pcmpestrm`: `Intrinsic::StringCompare`).
    pub string_compare: bool,
    /// The vector operations (`Inst::Vector`). `ALL` has none: the loop a lane procedure is
    /// written as runs on every backend, and one that lowers vectors says which.
    pub vectors: super::VectorOps,
    /// Calls of `inline` procedures are replaced by their bodies before the backend sees them
    /// (`ir::inline_calls`), for one that does not do it itself.
    pub inline_calls: bool,
}

impl Capabilities {
    /// A backend that lowers every construct (LLVM).
    pub const ALL: Capabilities = Capabilities {
        int128: true,
        int128_routines: true,
        inline_calls: false,
        float16: true,
        float128: true,
        x87: true,
        x87_aggregates: true,
        quad_aggregates: true,
        string_compare: true,
        vectors: super::VectorOps::None,
    };
}

/// A construct a backend's [`Capabilities`] leave out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    DynamicAlloca,
    /// A `float16`, `float128` or `long double` operation whose soft-numbers procedure
    /// ([`soft_routine`]) the program does not have.
    Float16(WideOp),
    Float128(WideOp),
    X87(WideOp),
    /// A C `long double`, or a struct holding only one, passed or returned by value on x86-64.
    X87Aggregate,
    /// A C aggregate of binary128 `long double`s, passed or returned by value on `AArch64`.
    QuadAggregate,
    /// An `#asm` SSE4.2 string compare.
    StringCompare,
    /// A 128-bit integer operation that needs a routine (`/`, `%`, float conversions, and
    /// `*` and shifts without native `int128`) which the backend does not have.
    Int128(WideIntOp),
}

impl Gap {
    /// What the backend cannot compile, for a message.
    pub fn describe(&self) -> String {
        match self {
            Gap::DynamicAlloca => {
                "runtime-sized stack allocations (variadic arguments mixing spread arrays and values)"
                    .to_string()
            }
            Gap::Float16(op) => missing_routine("float16", soft_routine(*op, WideFloat::Binary16)),
            Gap::Float128(op) => {
                missing_routine("float128", soft_routine(*op, WideFloat::Binary128))
            }
            Gap::X87(op) => missing_routine("long double", soft_routine(*op, WideFloat::X87)),
            Gap::X87Aggregate => {
                "a C `long double`, or a struct holding only one, passed or returned by value on x86-64"
                    .to_string()
            }
            Gap::QuadAggregate => {
                "a C struct of binary128 `long double`s, passed or returned by value on AArch64"
                    .to_string()
            }
            Gap::StringCompare => {
                "the `#asm` SSE4.2 string compares (`pcmpistri`, `pcmpestri`, `pcmpistrm`, `pcmpestrm`)"
                    .to_string()
            }
            Gap::Int128(_) => "`s128` and `u128` division and float conversions on a target without the runtime routines"
                .to_string(),
        }
    }
}

fn missing_routine(format: &str, routine: String) -> String {
    format!(
        "a `{format}` operation, for which this program has no soft-numbers procedure `{routine}`"
    )
}

/// The first construct of `program` that `caps` leaves out, with the function it is in.
pub fn first_gap(program: &Program, caps: &Capabilities) -> Option<(String, Gap)> {
    for func in program.funcs.iter().flatten() {
        let found = func
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .find_map(|inst| gap_of(inst, *caps, &program.soft_float_routines));

        if let Some(gap) = found {
            let name = if func.name.is_empty() {
                func.origin.thunk_name().to_string()
            } else {
                func.name.clone()
            };

            return Some((name, gap));
        }
    }

    None
}

/// The construct `inst` is that `caps` leave out, if any: what [`first_gap`] looks for, one
/// instruction at a time, for a backend that walks the instructions anyway.
pub fn inst_gap(inst: &Inst, caps: &Capabilities, program: &Program) -> Option<Gap> {
    match inst {
        Inst::Intrinsic(_) => gap_of(inst, *caps, &program.soft_float_routines),
        _ => None,
    }
}

fn gap_of(inst: &Inst, caps: Capabilities, routines: &HashMap<String, FuncId>) -> Option<Gap> {
    match inst {
        Inst::Intrinsic(call) => match call.op {
            Intrinsic::Wide(op, fmt) => {
                float_gap(op, fmt, caps).filter(|_| !routines.contains_key(&soft_routine(op, fmt)))
            }
            Intrinsic::WideInt(op, _) => wide_int_gap(op, caps),
            Intrinsic::StringCompare(..) if !caps.string_compare => Some(Gap::StringCompare),
            _ => None,
        },
        _ => None,
    }
}

fn float_gap(op: WideOp, fmt: WideFloat, caps: Capabilities) -> Option<Gap> {
    match fmt {
        WideFloat::Binary16 if !caps.float16 => Some(Gap::Float16(op)),
        WideFloat::Binary128 | WideFloat::LongBinary128 if !caps.float128 => {
            Some(Gap::Float128(op))
        }
        WideFloat::X87 if !caps.x87 => Some(Gap::X87(op)),
        _ => None,
    }
}

/// The name of the soft-numbers procedure that does `op` on `fmt`.
pub fn soft_routine(op: WideOp, fmt: WideFloat) -> String {
    let format = match fmt {
        WideFloat::Binary16 => "float16",
        WideFloat::X87 => "long_double",
        WideFloat::Binary128 | WideFloat::LongBinary128 => "float128",
    };
    let operation = match op {
        WideOp::Arith(super::WideArith::Add) => "add",
        WideOp::Arith(super::WideArith::Sub) => "subtract",
        WideOp::Arith(super::WideArith::Mul) => "multiply",
        WideOp::Arith(super::WideArith::Div) => "divide",
        WideOp::Neg => "negate",
        WideOp::Cmp(_) => "compare",
        WideOp::FromF64 => "from_float64",
        WideOp::FromF32 => "from_float32",
        WideOp::FromS64 => "from_s64",
        WideOp::FromU64 => "from_u64",
        WideOp::FromS128 => "from_s128",
        WideOp::FromU128 => "from_u128",
        WideOp::ToF64 => "to_float64",
        WideOp::ToF32 => "to_float32",
        WideOp::ToS64 => "to_s64",
        WideOp::ToU64 => "to_u64",
        WideOp::ToS128 => "to_s128",
        WideOp::ToU128 => "to_u128",
        WideOp::ToF16 => "to_float16",
    };

    format!("__jaic_{format}_{operation}")
}

/// The soft-numbers procedures `func` needs on a backend with `caps`.
pub fn soft_routines_wanted(func: &Func, caps: Capabilities) -> Vec<String> {
    func.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|inst| as_soft(inst, caps))
        .map(|(_, op, fmt)| soft_routine(op, fmt))
        .collect()
}

/// A `float16`, `float128` or `long double` operation a backend with `caps` lacks.
fn as_soft(inst: &Inst, caps: Capabilities) -> Option<(&IntrinsicInst, WideOp, WideFloat)> {
    match inst {
        Inst::Intrinsic(call) => match call.op {
            Intrinsic::Wide(op, fmt) if float_gap(op, fmt, caps).is_some() => Some((call, op, fmt)),
            _ => None,
        },
        _ => None,
    }
}

/// The gap `op` on 128-bit integers meets on a backend with `caps`, if any.
pub fn wide_int_gap(op: WideIntOp, caps: Capabilities) -> Option<Gap> {
    (needs_routine(op, caps) && !caps.int128_routines).then_some(Gap::Int128(op))
}

/// Whether `op` is a call to a routine of the runtime library on a backend with `caps`.
fn needs_routine(op: WideIntOp, caps: Capabilities) -> bool {
    match op {
        WideIntOp::Arith(Arith::Div | Arith::Rem)
        | WideIntOp::FromF64
        | WideIntOp::FromF32
        | WideIntOp::ToF64
        | WideIntOp::ToF32 => true,
        WideIntOp::Arith(Arith::Mul)
        | WideIntOp::Shl
        | WideIntOp::Shr
        | WideIntOp::Overflows(Arith::Mul) => !caps.int128,
        _ => false,
    }
}

/// Whether `op` on 128-bit integers is expressible in 64-bit halves with straight-line code.
fn in_halves(op: WideIntOp) -> bool {
    matches!(
        op,
        WideIntOp::Arith(Arith::Add | Arith::Sub | Arith::And | Arith::Or | Arith::Xor)
            | WideIntOp::Neg
            | WideIntOp::Not
            | WideIntOp::Cmp(_)
            | WideIntOp::Overflows(Arith::Add | Arith::Sub)
            | WideIntOp::FromS64
            | WideIntOp::FromU64
            | WideIntOp::ToI64
    )
}

/// `func` with every construct of `caps`' gaps that can be rewritten into IR the backend has
/// rewritten; borrowed when there is nothing to do. A big-endian target keeps the high half
/// first, which the rewrite does not know yet: its functions are left alone.
///
/// A rewrite changes the body of one function and nothing else (signatures, globals and the
/// ids other functions call are as they were), so the backend asks for each function as it
/// lowers it and a program is never copied whole.
pub fn legalize_func<'a>(
    func: &'a Func,
    caps: Capabilities,
    little: bool,
    routines: &dyn Fn(&str) -> Option<FuncId>,
) -> Cow<'a, Func> {
    let split = !caps.int128 && little;
    let (mut halves, mut soft) = (false, false);

    // One walk, looking only at intrinsics, which most functions have none of.
    for block in &func.blocks {
        for inst in &block.insts {
            if !matches!(inst, Inst::Intrinsic(_)) {
                continue;
            }

            halves |= split && as_halves(inst).is_some();
            soft |= !soft && soft_call(inst, caps, routines).is_some();
        }
    }

    if !halves && !soft {
        return Cow::Borrowed(func);
    }

    let mut func = func.clone();

    if halves {
        split_int128(&mut func);
    }

    if soft {
        call_soft_routines(&mut func, caps, routines);
    }

    Cow::Owned(func)
}

/// The routine that stands for `inst`, when `caps` lack it and the program has one.
fn soft_call(
    inst: &Inst,
    caps: Capabilities,
    routines: &dyn Fn(&str) -> Option<FuncId>,
) -> Option<FuncId> {
    let (_, op, fmt) = as_soft(inst, caps)?;

    routines(&soft_routine(op, fmt))
}

/// Each operation `caps` lack, as a call to its soft-numbers procedure. A comparison's procedure
/// answers -1, 0 or 1 for the order and 2 when either operand is NaN.
fn call_soft_routines(
    func: &mut Func,
    caps: Capabilities,
    routines: &dyn Fn(&str) -> Option<FuncId>,
) {
    let Func {
        blocks,
        vals,
        trusted,
        ..
    } = func;

    for block in blocks {
        let mut emit = Emit {
            vals,
            out: Vec::with_capacity(block.insts.len() + 4),
            trusted,
        };

        for inst in std::mem::take(&mut block.insts) {
            let (Some(routine), Some((call, op, _))) =
                (soft_call(&inst, caps, routines), as_soft(&inst, caps))
            else {
                emit.out.push(inst);
                continue;
            };
            let callee = Callee::Func(routine);

            let WideOp::Cmp(cmp) = op else {
                emit.out.push(Inst::Call(Box::new(CallInst {
                    results: call.results.clone(),
                    callee,
                    args: call.args.clone(),
                    hint: super::InlineHint::Default,
                })));
                continue;
            };

            let order = emit.val(Ty::I32);

            emit.out.push(Inst::Call(Box::new(CallInst {
                results: vec![order],
                callee,
                args: call.args.clone(),
                hint: super::InlineHint::Default,
            })));
            emit.float_order_to(call.results[0], cmp, order);
        }

        block.insts = emit.out;
    }
}

fn as_halves(inst: &Inst) -> Option<(&IntrinsicInst, WideIntOp, bool)> {
    match inst {
        Inst::Intrinsic(call) => match call.op {
            Intrinsic::WideInt(op, signed) if in_halves(op) => Some((call, op, signed)),
            _ => None,
        },
        _ => None,
    }
}

/// A 128-bit integer as its low and high 64-bit halves.
#[derive(Clone, Copy)]
struct Pair {
    lo: Val,
    hi: Val,
}

/// Instructions being emitted in place of one.
struct Emit<'a> {
    vals: &'a mut Vec<Ty>,
    out: Vec<Inst>,
    trusted: &'a mut Vec<Val>,
}

impl Emit<'_> {
    fn val(&mut self, ty: Ty) -> Val {
        self.vals.push(ty);

        Val(self.vals.len() as u32 - 1)
    }

    fn konst(&mut self, ty: Ty, value: u64) -> Val {
        let dst = self.val(ty);

        self.out.push(Inst::IConst {
            dst,
            ty,
            value,
        });

        dst
    }

    fn bin(&mut self, op: BinOp, ty: Ty, a: Val, b: Val) -> Val {
        let dst = self.val(ty);

        self.bin_to(dst, op, ty, a, b);

        dst
    }

    fn bin_to(&mut self, dst: Val, op: BinOp, ty: Ty, a: Val, b: Val) {
        self.out.push(Inst::Bin {
            dst,
            op,
            ty,
            a,
            b,
        });
    }

    fn cmp(&mut self, op: CmpOp, a: Val, b: Val) -> Val {
        let dst = self.val(Ty::I8);

        self.cmp_to(dst, op, a, b);

        dst
    }

    fn cmp_to(&mut self, dst: Val, op: CmpOp, a: Val, b: Val) {
        self.out.push(Inst::Cmp {
            dst,
            op,
            ty: Ty::I64,
            a,
            b,
        });
    }

    /// Whether `order` (-1, 0, 1, or 2 when either operand is NaN) satisfies the float comparison
    /// `op`, into `dst`.
    fn float_order_to(&mut self, dst: Val, op: CmpOp, order: Val) {
        match op {
            CmpOp::FEq => self.is_order_to(dst, order, 0),
            CmpOp::FLt => self.is_order_to(dst, order, -1),
            CmpOp::FGt => self.is_order_to(dst, order, 1),
            CmpOp::FNe => {
                let equal = self.is_order(order, 0);
                let one = self.konst(Ty::I8, 1);

                self.bin_to(dst, BinOp::Xor, Ty::I8, equal, one);
            }
            CmpOp::FLe => {
                let (x, y) = (self.is_order(order, -1), self.is_order(order, 0));

                self.bin_to(dst, BinOp::Or, Ty::I8, x, y);
            }
            _ => {
                let (x, y) = (self.is_order(order, 1), self.is_order(order, 0));

                self.bin_to(dst, BinOp::Or, Ty::I8, x, y);
            }
        }
    }

    fn is_order(&mut self, order: Val, want: i32) -> Val {
        let dst = self.val(Ty::I8);

        self.is_order_to(dst, order, want);

        dst
    }

    fn is_order_to(&mut self, dst: Val, order: Val, want: i32) {
        let k = self.konst(Ty::I32, u64::from(want as u32));

        self.out.push(Inst::Cmp {
            dst,
            op: CmpOp::Eq,
            ty: Ty::I32,
            a: order,
            b: k,
        });
    }

    /// `cond` (an `I8` 0 or 1) as a 64-bit 0 or 1.
    fn bit(&mut self, cond: Val) -> Val {
        let dst = self.val(Ty::I64);

        self.out.push(Inst::Conv {
            dst,
            op: ConvOp::ZExt,
            from: Ty::I8,
            to: Ty::I64,
            src: cond,
        });

        dst
    }

    /// The 128-bit integer at address `addr`: what the intrinsic read through it, unchecked.
    fn load(&mut self, addr: Val) -> Pair {
        self.trusted.push(addr);

        let lo = self.val(Ty::I64);

        self.out.push(Inst::Load {
            dst: lo,
            ty: Ty::I64,
            addr,
        });

        let eight = self.konst(Ty::I64, 8);
        let at = self.val(Ty::Ptr);

        self.out.push(Inst::PtrAdd {
            dst: at,
            base: addr,
            offset: eight,
            inbounds: true,
        });

        let hi = self.val(Ty::I64);

        self.out.push(Inst::Load {
            dst: hi,
            ty: Ty::I64,
            addr: at,
        });
        self.trusted.push(at);

        Pair {
            lo,
            hi,
        }
    }

    fn store(&mut self, addr: Val, x: Pair) {
        self.trusted.push(addr);
        self.out.push(Inst::Store {
            ty: Ty::I64,
            addr,
            value: x.lo,
        });

        let eight = self.konst(Ty::I64, 8);
        let at = self.val(Ty::Ptr);

        self.out.push(Inst::PtrAdd {
            dst: at,
            base: addr,
            offset: eight,
            inbounds: true,
        });
        self.trusted.push(at);
        self.out.push(Inst::Store {
            ty: Ty::I64,
            addr: at,
            value: x.hi,
        });
    }

    fn add(&mut self, x: Pair, y: Pair) -> Pair {
        let lo = self.bin(BinOp::Add, Ty::I64, x.lo, y.lo);
        let wrapped = self.cmp(CmpOp::ULt, lo, x.lo);
        let carry = self.bit(wrapped);
        let hi = self.bin(BinOp::Add, Ty::I64, x.hi, y.hi);
        let hi = self.bin(BinOp::Add, Ty::I64, hi, carry);

        Pair {
            lo,
            hi,
        }
    }

    fn sub(&mut self, x: Pair, y: Pair) -> Pair {
        let lo = self.bin(BinOp::Sub, Ty::I64, x.lo, y.lo);
        let below = self.cmp(CmpOp::ULt, x.lo, y.lo);
        let borrow = self.bit(below);
        let hi = self.bin(BinOp::Sub, Ty::I64, x.hi, y.hi);
        let hi = self.bin(BinOp::Sub, Ty::I64, hi, borrow);

        Pair {
            lo,
            hi,
        }
    }

    fn halves(&mut self, op: BinOp, x: Pair, y: Pair) -> Pair {
        Pair {
            lo: self.bin(op, Ty::I64, x.lo, y.lo),
            hi: self.bin(op, Ty::I64, x.hi, y.hi),
        }
    }

    fn zero(&mut self) -> Pair {
        let zero = self.konst(Ty::I64, 0);

        Pair {
            lo: zero,
            hi: zero,
        }
    }

    /// `x == y` (or `!=`) into `dst`.
    fn equality_to(&mut self, dst: Val, ne: bool, x: Pair, y: Pair) {
        let d = self.halves(BinOp::Xor, x, y);
        let any = self.bin(BinOp::Or, Ty::I64, d.lo, d.hi);
        let zero = self.konst(Ty::I64, 0);

        self.cmp_to(
            dst,
            if ne {
                CmpOp::Ne
            } else {
                CmpOp::Eq
            },
            any,
            zero,
        );
    }

    /// `x op y` for an ordering into `dst`: the high halves decide (signed or not, as `op`), and
    /// the low halves, always unsigned, when the high halves are equal.
    fn order_to(&mut self, dst: Val, op: CmpOp, x: Pair, y: Pair) {
        let (high, low) = match op {
            CmpOp::SLt => (CmpOp::SLt, CmpOp::ULt),
            CmpOp::SLe => (CmpOp::SLt, CmpOp::ULe),
            CmpOp::SGt => (CmpOp::SGt, CmpOp::UGt),
            CmpOp::SGe => (CmpOp::SGt, CmpOp::UGe),
            CmpOp::ULt => (CmpOp::ULt, CmpOp::ULt),
            CmpOp::ULe => (CmpOp::ULt, CmpOp::ULe),
            CmpOp::UGt => (CmpOp::UGt, CmpOp::UGt),
            _ => (CmpOp::UGt, CmpOp::UGe),
        };
        let same = self.cmp(CmpOp::Eq, x.hi, y.hi);
        let by_high = self.cmp(high, x.hi, y.hi);
        let by_low = self.cmp(low, x.lo, y.lo);
        let low_decides = self.bin(BinOp::And, Ty::I8, same, by_low);

        self.bin_to(dst, BinOp::Or, Ty::I8, by_high, low_decides);
    }

    /// Whether the sign bit of `v` is set, into `dst`.
    fn negative_to(&mut self, dst: Val, v: Val) {
        let zero = self.konst(Ty::I64, 0);

        self.cmp_to(dst, CmpOp::SLt, v, zero);
    }
}

fn split_int128(func: &mut Func) {
    let Func {
        blocks,
        vals,
        trusted,
        ..
    } = func;

    for block in blocks {
        if !block.insts.iter().any(|i| as_halves(i).is_some()) {
            continue;
        }

        let mut emit = Emit {
            vals,
            out: Vec::with_capacity(block.insts.len() + 16),
            trusted,
        };

        for inst in std::mem::take(&mut block.insts) {
            let Some((call, op, signed)) = as_halves(&inst) else {
                emit.out.push(inst);
                continue;
            };

            rewrite(&mut emit, call, op, signed);
        }

        block.insts = emit.out;
    }
}

fn rewrite(e: &mut Emit, call: &IntrinsicInst, op: WideIntOp, signed: bool) {
    let args = &call.args;

    match op {
        WideIntOp::Arith(kind) => {
            let (x, y) = (e.load(args[1]), e.load(args[2]));
            let r = match kind {
                Arith::Add => e.add(x, y),
                Arith::Sub => e.sub(x, y),
                Arith::And => e.halves(BinOp::And, x, y),
                Arith::Or => e.halves(BinOp::Or, x, y),
                _ => e.halves(BinOp::Xor, x, y),
            };

            e.store(args[0], r);
        }
        WideIntOp::Neg => {
            let x = e.load(args[1]);
            let zero = e.zero();
            let r = e.sub(zero, x);

            e.store(args[0], r);
        }
        WideIntOp::Not => {
            let x = e.load(args[1]);
            let ones = e.konst(Ty::I64, u64::MAX);
            let all = Pair {
                lo: ones,
                hi: ones,
            };
            let r = e.halves(BinOp::Xor, x, all);

            e.store(args[0], r);
        }
        WideIntOp::Cmp(cmp) => {
            let (x, y) = (e.load(args[0]), e.load(args[1]));
            let dst = call.results[0];

            match cmp {
                CmpOp::Eq => e.equality_to(dst, false, x, y),
                CmpOp::Ne => e.equality_to(dst, true, x, y),
                _ => e.order_to(dst, cmp, x, y),
            }
        }
        WideIntOp::Overflows(kind) => {
            let (x, y) = (e.load(args[0]), e.load(args[1]));
            let dst = call.results[0];

            match (kind, signed) {
                // The sum wrapped below `x`.
                (Arith::Add, false) => {
                    let sum = e.add(x, y);

                    e.order_to(dst, CmpOp::ULt, sum, x);
                }
                (Arith::Sub, false) => e.order_to(dst, CmpOp::ULt, x, y),
                // The result's sign differs from both operands' (a sum) or from `x`'s where the
                // operands' signs differ (a difference).
                _ => {
                    let add = kind == Arith::Add;
                    let r = if add {
                        e.add(x, y)
                    } else {
                        e.sub(x, y)
                    };
                    let x_flip = e.bin(BinOp::Xor, Ty::I64, x.hi, r.hi);
                    let other = if add {
                        e.bin(BinOp::Xor, Ty::I64, y.hi, r.hi)
                    } else {
                        e.bin(BinOp::Xor, Ty::I64, x.hi, y.hi)
                    };
                    let both = e.bin(BinOp::And, Ty::I64, x_flip, other);

                    e.negative_to(dst, both);
                }
            }
        }
        WideIntOp::FromS64 | WideIntOp::FromU64 => {
            let lo = args[1];
            let hi = if op == WideIntOp::FromS64 {
                let sixty_three = e.konst(Ty::I64, 63);

                e.bin(BinOp::AShr, Ty::I64, lo, sixty_three)
            } else {
                e.konst(Ty::I64, 0)
            };

            e.store(
                args[0],
                Pair {
                    lo,
                    hi,
                },
            );
        }
        _ => {
            // `ToI64`: the low half.
            e.trusted.push(args[0]);
            e.out.push(Inst::Load {
                dst: call.results[0],
                ty: Ty::I64,
                addr: args[0],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::interp::SandboxHost;
    use crate::ir::{FuncId, Linkage};
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    /// `program` with each function legalized.
    fn legalized(program: &Program, caps: Capabilities, little: bool) -> Program {
        let mut legal = program.clone();

        for func in legal.funcs.iter_mut().flatten() {
            *func = legalize_func(func, caps, little, &|_| None).into_owned();
        }

        legal
    }

    /// Folds the results of every operation that 64-bit halves express, over operands that sit
    /// on both sides of each carry, borrow and sign boundary, into one number.
    const SOURCE: &str = r#"
        make :: (hi: u64, lo: u64) -> u128 {
            x: u128 = hi;
            x = (x << 64) | lo;
            return x;
        }

        fold :: (h: u64, x: u64) -> u64 #no_aoc {
            return h * 1099511628211 + x;
        }

        absorb :: (h: u64, x: u128) -> u64 {
            return fold(fold(h, cast,trunc(u64) x), cast,trunc(u64) (x >> 64));
        }

        check :: () -> u64 {
            edges: [8] u64 = .[0, 1, 2, 0x7fff_ffff_ffff_ffff, 0x8000_0000_0000_0000, 0x8000_0000_0000_0001, 0xffff_ffff_ffff_fffe, 0xffff_ffff_ffff_ffff];
            h: u64 = 14695981039346656037;

            for ah: edges for al: edges for bh: edges for bl: edges {
                a := make(ah, al);
                b := make(bh, bl);
                sa := cast,no_check(s128) a;
                sb := cast,no_check(s128) b;

                h = absorb(h, a + b);
                h = absorb(h, a - b);
                h = absorb(h, a & b);
                h = absorb(h, a | b);
                h = absorb(h, a ^ b);
                h = absorb(h, ~a);
                h = absorb(h, cast,no_check(u128) (-sa));
                h = absorb(h, cast,no_check(u128) (sa + sb));
                h = absorb(h, cast,no_check(u128) (sa - sb));
                h = fold(h, ifx a == b then 1 else 2);
                h = fold(h, ifx a != b then 3 else 4);
                h = fold(h, ifx a < b then 5 else 6);
                h = fold(h, ifx a <= b then 7 else 8);
                h = fold(h, ifx a > b then 9 else 10);
                h = fold(h, ifx a >= b then 11 else 12);
                h = fold(h, ifx sa < sb then 13 else 14);
                h = fold(h, ifx sa <= sb then 15 else 16);
                h = fold(h, ifx sa > sb then 17 else 18);
                h = fold(h, ifx sa >= sb then 19 else 20);
            }

            return h;
        }

        #program_export "probe" probe :: () -> u64 { return check(); }
    "#;

    fn compile() -> Compiler {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .ct
            .interp
            .set_host(Box::new(SandboxHost::default()));

        if let Err(error) = compiler.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
            panic!("{}", error.render(&compiler.src.sources));
        }

        compiler.ct.interp.compile_time = false;
        compiler
    }

    fn probe(program: &Program) -> FuncId {
        let at = program
            .funcs
            .iter()
            .position(|f| {
                f.as_ref()
                    .is_some_and(|f| f.linkage == Linkage::Export("probe".into()))
            })
            .expect("the probe is exported");

        FuncId(at as u32)
    }

    fn wide_int_ops(program: &Program) -> usize {
        program
            .funcs
            .iter()
            .flatten()
            .flat_map(|f| f.blocks.iter().flat_map(|b| &b.insts))
            .filter(|i| as_halves(i).is_some())
            .count()
    }

    /// A backend like `direct`: no 128-bit instructions, the runtime library's routines.
    const NO_INT128: Capabilities = Capabilities {
        int128: false,
        ..Capabilities::ALL
    };

    /// The program computes the same number with its 128-bit operations as with the halves they
    /// were rewritten into.
    #[test]
    fn halves_compute_what_the_128_bit_operations_do() {
        let mut native = compile();
        let id = probe(&native.out.program);
        let want = native
            .ct
            .interp
            .call(&native.out.program, id, &[])
            .expect("the program runs");
        let mut halved = compile();
        let legal = legalized(&halved.out.program, NO_INT128, true);

        assert!(
            wide_int_ops(&halved.out.program) > 0,
            "the source has operations to rewrite"
        );
        assert_eq!(wide_int_ops(&legal), 0);

        let got = halved
            .ct
            .interp
            .call(&legal, id, &[])
            .expect("the legalized program runs");

        assert_eq!(got, want);
    }

    #[test]
    fn a_backend_with_the_capability_gets_the_program_as_it_is() {
        let compiler = compile();

        assert!(
            compiler
                .out
                .program
                .funcs
                .iter()
                .flatten()
                .all(|f| matches!(
                    legalize_func(f, Capabilities::ALL, true, &|_| None),
                    Cow::Borrowed(_)
                ))
        );
    }

    #[test]
    fn a_big_endian_target_is_left_alone() {
        let compiler = compile();

        assert!(
            compiler
                .out
                .program
                .funcs
                .iter()
                .flatten()
                .all(|f| matches!(
                    legalize_func(f, NO_INT128, false, &|_| None),
                    Cow::Borrowed(_)
                ))
        );
    }

    /// A `float128` operation the backend lacks becomes a call to the procedure the program
    /// holds for it; a comparison turns the order it answers with into the boolean.
    #[test]
    fn missing_float_operations_call_their_soft_routines() {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .compile_sources(&[ProgramSource::String(
                "add :: (a: float128, b: float128) -> float128 { return a + b; }\n\
                 less :: (a: float128, b: float128) -> bool { return a < b; }\n\
                 main :: () { x := add(1, 2); y := less(x, 4); }"
                    .into(),
            )])
            .expect("the source compiles");
        let program = &compiler.out.program;
        let soft = FuncId(0);
        let caps = Capabilities {
            float128: false,
            ..Capabilities::ALL
        };
        let routines: HashMap<String, FuncId> = [
            ("__jaic_float128_add".to_string(), soft),
            ("__jaic_float128_compare".to_string(), soft),
        ]
        .into_iter()
        .collect();
        let wide = |f: &Func| {
            f.blocks
                .iter()
                .flat_map(|b| &b.insts)
                .filter(|i| as_soft(i, caps).is_some())
                .count()
        };
        let calls = |f: &Func| {
            f.blocks
                .iter()
                .flat_map(|b| &b.insts)
                .filter(|i| matches!(i, Inst::Call(c) if matches!(c.callee, Callee::Func(id) if id == soft)))
                .count()
        };
        let (mut seen_wide, mut seen_calls) = (0, 0);

        for func in program.funcs.iter().flatten() {
            let legal = legalize_func(func, caps, true, &|name| routines.get(name).copied());

            assert_eq!(wide(&legal), 0, "{}", func.name);
            seen_wide += wide(func);
            seen_calls += calls(&legal) - calls(func);
        }

        assert!(seen_wide >= 2, "the source has operations to replace");
        assert_eq!(seen_calls, seen_wide);
        assert_eq!(
            first_gap(program, &caps).map(|(_, gap)| matches!(gap, Gap::Float128(_))),
            Some(true),
            "without the procedures the operations are a gap"
        );
        let (_, gap) = first_gap(program, &caps).unwrap();

        assert!(
            gap.describe().contains("`__jaic_float128_"),
            "the message names the routine: {}",
            gap.describe()
        );

        let mut with = program.clone();

        with.soft_float_routines = routines;
        assert_eq!(first_gap(&with, &caps), None);
    }

    /// What needs a routine the backend lacks is a gap, named with its function.
    #[test]
    fn what_needs_a_missing_routine_is_a_gap() {
        let compiler = compile();
        let no_routines = Capabilities {
            int128_routines: false,
            inline_calls: false,
            ..NO_INT128
        };

        // Without routines the shifts the source uses have no implementation.
        let gap = first_gap(&compiler.out.program, &no_routines).expect("a shift is a gap");

        assert!(
            matches!(gap.1, Gap::Int128(WideIntOp::Shl | WideIntOp::Shr)),
            "{gap:?}"
        );
        // A backend with routines, or with the instructions, has none.
        assert!(first_gap(&compiler.out.program, &NO_INT128).is_none());
        assert!(first_gap(&compiler.out.program, &Capabilities::ALL).is_none());
        // The instructions make the shifts native, so only a division would need a routine.
        let native = Capabilities {
            int128_routines: false,
            inline_calls: false,
            ..Capabilities::ALL
        };

        assert!(first_gap(&compiler.out.program, &native).is_none());
    }
}
