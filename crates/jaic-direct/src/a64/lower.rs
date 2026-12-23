//! The arm64 target of the lowering, written once over [`Emit`].
//!
//! Values: an `I8`/`I16`/`I32` value may have garbage above its width in its register. Operations
//! whose result depends only on the low bits (add, subtract, multiply, the bitwise operations,
//! left shifts, stores) use the register as it is; the others (compares, divisions, right shifts,
//! rotates, conversions, counts) extend it into a scratch register first, as the interpreter's
//! masking defines them.
//!
//! The frame is `stp x29, x30, [sp, #-16]!; mov x29, sp; sub sp, sp, #N` (two `sub`s, patched at
//! the end). Slots and value homes are below `x29`; outgoing stack arguments and results that do
//! not fit the return registers are at the bottom, from `sp`. Incoming stack arguments are at
//! `x29 + 16`. Only caller-saved registers are allocated, so nothing else is saved.
//!
//! `x16` and `x17` (`v31` for floats) are the lowering's own scratch registers inside
//! one instruction; addresses that need more than a base and a displacement are built in `x16`.
use jaic::ir::{BinOp, BlockId, Callee, CmpOp, Func, Inst, IntrinsicInst};
use jaic::ir::{Extend, Term, Ty, Val};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_asm::a64::{
    AddSub, Cond, Emit, Fpr, Gpr, Logic, Mem, ShiftOp, Size, Width, add_imm_ok, load_offset_ok,
    logical_imm_ok,
};
use jaic_asm::{Code, Label, Prec};
use jaic_object::{Epilogue, FrameDesc, SymId};

use super::refusals::{refuses_definition, refuses_sig};
use crate::abi::{ArgLoc, CallPlan, PieceTy, RetPlan};
use crate::check::{Refusal, Rule};
use crate::func::calls::CallTarget;
use crate::func::calls::c_result_extension;
use crate::func::cx::{Addr, AddrBase, Fits, FuncCx, Moves, Src};
use crate::func::frame::FrameLayout;
use crate::func::lower::{Env, TargetLower};
use crate::reg::{PReg, RegClass, RegInfo, RegSet};
use crate::symbols::{Helper, SymAccess};

const fn x(hw: u8) -> PReg {
    PReg::int(hw)
}

const fn v(hw: u8) -> PReg {
    PReg::float(hw)
}

pub(super) static REGS: RegInfo = RegInfo {
    allocatable: [
        &[
            x(9),
            x(10),
            x(11),
            x(12),
            x(13),
            x(14),
            x(0),
            x(1),
            x(2),
            x(3),
            x(4),
            x(5),
            x(6),
            x(7),
            x(8),
        ],
        &[
            v(0),
            v(1),
            v(2),
            v(3),
            v(4),
            v(5),
            v(6),
            v(7),
            v(16),
            v(17),
            v(18),
            v(19),
            v(20),
            v(21),
            v(22),
            v(23),
            v(24),
            v(25),
            v(26),
            v(27),
            v(28),
            v(29),
        ],
    ],
    scratch: [x(16), v(31)],
    frame: x(29),
    stack: x(31),
};

/// The first scratch register: addresses and the first operand of a sequence.
pub(super) const S0: Gpr = Gpr(16);
/// The second scratch register: constants and the second operand.
pub(super) const S1: Gpr = Gpr(17);
/// The scratch register of the moves the allocator asks for (`Moves`), which it may ask for in the
/// middle of an instruction, while `S0` and `S1` hold the target's operands.
pub(super) const S2: Gpr = Gpr(15);
/// The float scratch register.
pub(super) const F0: Fpr = Fpr(31);

/// What an AAPCS64 call destroys: `x0`-`x17`, `v0`-`v7` and `v16`-`v31` (the low halves of
/// `v8`-`v15` are kept by the callee, and nothing is allocated there).
pub(super) fn call_clobbers() -> RegSet {
    let mut set = RegSet::EMPTY;

    for hw in 0..18 {
        set.insert(x(hw));
    }

    for hw in (0..8).chain(16..32) {
        set.insert(v(hw));
    }

    set
}

/// Bytes of code one IR instruction may become at most, for the decision to invert conditional
/// branches (their reach is 1 MiB).
const BYTES_PER_INST: usize = 128;

/// The arm64 lowering over the emitter `E`.
pub struct A64Lower<'p, E: Emit> {
    /// The emitter.
    pub e: E,
    env: &'p Env<'p>,
    frame_token: u32,
    /// Bytes of outgoing arguments and spilled results the largest call needs.
    out_bytes: u32,
    /// The epilogues of the function so far (see [`FrameDesc::epilogues`]).
    epilogues: Vec<Epilogue>,
    /// The function may be larger than a conditional branch reaches.
    pub(super) far: bool,
    /// Null checks, the line failed checks report, and their stubs.
    pub(super) checks: super::checks::Checks,
    /// Where this function's parameters and results are.
    plan: std::sync::Arc<CallPlan>,
    /// Windows: the out-of-line probe of the frame's pages, and where it returns to.
    probe: Option<(Label, Label)>,
}

pub(super) fn gpr(r: PReg) -> Gpr {
    Gpr(r.hw())
}

pub(super) fn fpr(r: PReg) -> Fpr {
    Fpr(r.hw())
}

/// The register size integer operations of `ty` use: `w` for 32 bits and less.
pub(super) fn size(ty: Ty) -> Size {
    match ty {
        Ty::I8 | Ty::I16 | Ty::I32 | Ty::F32 => Size::W,
        _ => Size::X,
    }
}

/// The width of `ty` in memory.
pub(super) fn width(ty: Ty) -> Width {
    match ty {
        Ty::F128 => Width::B16,
        Ty::I8 => Width::B1,
        Ty::I16 => Width::B2,
        Ty::I32 | Ty::F32 => Width::B4,
        _ => Width::B8,
    }
}

pub(super) fn prec(ty: Ty) -> Prec {
    if ty == Ty::F32 {
        Prec::F32
    } else {
        Prec::F64
    }
}

/// The bits of an integer type.
pub(super) fn bits(ty: Ty) -> u32 {
    match ty {
        Ty::I8 => 8,
        Ty::I16 => 16,
        Ty::I32 => 32,
        _ => 64,
    }
}

/// `value` cut to the bits of `ty`.
pub(super) fn masked(ty: Ty, value: u64) -> u64 {
    match bits(ty) {
        64 => value,
        b => value & ((1 << b) - 1),
    }
}

fn int_cond(op: CmpOp) -> Cond {
    match op {
        CmpOp::Eq | CmpOp::FEq => Cond::Eq,
        CmpOp::Ne | CmpOp::FNe => Cond::Ne,
        CmpOp::SLt => Cond::Lt,
        CmpOp::SLe => Cond::Le,
        CmpOp::SGt => Cond::Gt,
        CmpOp::SGe => Cond::Ge,
        CmpOp::ULt => Cond::Lo,
        CmpOp::ULe => Cond::Ls,
        CmpOp::UGt => Cond::Hi,
        CmpOp::UGe => Cond::Hs,
        // After `fcmp`, these are false when either operand is NaN.
        CmpOp::FLt => Cond::Mi,
        CmpOp::FLe => Cond::Ls,
        CmpOp::FGt => Cond::Gt,
        CmpOp::FGe => Cond::Ge,
    }
}

pub(super) fn signed_cmp(op: CmpOp) -> bool {
    matches!(op, CmpOp::SLt | CmpOp::SLe | CmpOp::SGt | CmpOp::SGe)
}

/// Immediates of `add`, `sub` and `cmp`, either sign (the operation flips).
pub(super) struct AddImm;

impl Fits for AddImm {
    fn imm(&self, value: i64) -> bool {
        add_imm_ok(value.unsigned_abs()).is_some()
    }

    fn disp(&self, _disp: i64) -> bool {
        false
    }

    fn index(&self) -> bool {
        false
    }
}

/// Bitmask immediates of the logical operations on `ty`.
pub(super) struct LogicImm(pub(super) Ty);

impl Fits for LogicImm {
    fn imm(&self, value: i64) -> bool {
        logical_imm_ok(size(self.0), masked(self.0, value as u64))
    }

    fn disp(&self, _disp: i64) -> bool {
        false
    }

    fn index(&self) -> bool {
        false
    }
}

/// Addresses a load or store of `Width` takes.
struct MemFits(Width);

impl Fits for MemFits {
    fn imm(&self, _value: i64) -> bool {
        false
    }

    fn disp(&self, disp: i64) -> bool {
        i32::try_from(disp).is_ok_and(|d| load_offset_ok(self.0, d))
    }

    fn index(&self) -> bool {
        true
    }
}

fn is_int(ty: Ty) -> bool {
    matches!(ty, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::Ptr)
}

impl<'p, E: Emit> A64Lower<'p, E> {
    /// A lowering that emits through `e`, for the program and symbols of `env`.
    pub fn new(e: E, env: &'p Env<'p>) -> Self {
        A64Lower {
            e,
            env,
            frame_token: 0,
            out_bytes: 0,
            epilogues: Vec::new(),
            far: false,
            checks: super::checks::Checks::new(env),
            probe: None,
            plan: std::sync::Arc::new(CallPlan {
                args: Vec::new(),
                ret: RetPlan::Scalars {
                    in_regs: Vec::new(),
                    spill: None,
                },
                stack_bytes: 0,
                vector_count_in_al: None,
                float_copies: Vec::new(),
                clobbers: RegSet::EMPTY,
            }),
        }
    }

    /// The symbol of `helper`.
    pub(super) fn helper(&self, helper: Helper) -> SymId {
        self.env.symbols.helper(helper)
    }

    /// A conditional branch to `to`; over an unconditional one when the function may be larger
    /// than a conditional branch reaches.
    pub(super) fn bcond(&mut self, cond: Cond, to: Label) {
        if self.far {
            let skip = self.e.label();

            self.e.b_cond(cond.negate(), skip);
            self.e.b(to);
            self.e.bind(skip);
        } else {
            self.e.b_cond(cond, to);
        }
    }

    /// What every function of the program shares.
    pub(super) fn env(&self) -> &'p Env<'p> {
        self.env
    }

    /// A call in this function needs `bytes` of outgoing arguments.
    pub(super) fn note_outgoing(&mut self, bytes: u32) {
        self.out_bytes = self.out_bytes.max(bytes);
    }

    /// `src`, an integer of `ty` with garbage above its width, as a 64-bit value in `dst`:
    /// sign-extended when `signed`.
    pub(super) fn extend(&mut self, ty: Ty, signed: bool, dst: Gpr, src: Gpr) {
        let top = match ty {
            Ty::I8 => 7,
            Ty::I16 => 15,
            Ty::I32 => 31,
            _ => {
                if dst != src {
                    self.e.mov_rr(Size::X, dst, src);
                }

                return;
            }
        };

        if signed {
            self.e.sbfm(Size::X, dst, src, 0, top);
        } else {
            self.e.ubfm(Size::X, dst, src, 0, top);
        }
    }

    /// `dst = base + value` for any `value`; may use `S1`. `base` may be `sp` or `x29`.
    pub(super) fn add_const(&mut self, dst: Gpr, base: Gpr, value: i64) {
        if value == 0 {
            if dst != base {
                self.e.mov_rr(Size::X, dst, base);
            }
        } else if let Some((imm, shifted)) = add_imm_ok(value.unsigned_abs()) {
            let op = if value < 0 {
                AddSub::Sub
            } else {
                AddSub::Add
            };

            self.e
                .add_sub_ri(op, false, Size::X, dst, base, imm, shifted);
        } else {
            self.e.mov_imm(Size::X, S1, value as u64);
            self.e
                .add_sub_rr(AddSub::Add, false, Size::X, dst, base, S1);
        }
    }

    /// `cmp a, #value` for any `value`; may use `S1`.
    pub(super) fn cmp_const(&mut self, sz: Size, a: Gpr, value: u64) {
        if let Some((imm, shifted)) = add_imm_ok(value) {
            self.e
                .add_sub_ri(AddSub::Sub, true, sz, Gpr::ZR, a, imm, shifted);
        } else {
            self.e.mov_imm(sz, S1, value);
            self.e.add_sub_rr(AddSub::Sub, true, sz, Gpr::ZR, a, S1);
        }
    }

    /// `dst` = the address of the program's own `sym`.
    fn symbol_address(&mut self, cx: &mut FuncCx<'_>, dst: Val, sym: SymId) {
        let d = gpr(cx.def_reg(self, dst));

        if self.env.symbols.through_got(sym) {
            self.e.adrp_ldr_got(d, sym);
        } else {
            self.e.adrp_add_sym(d, sym, 0);
        }
    }

    /// `dst = &sym + disp`. A COFF page relocation carries no offset (the object writer refuses
    /// one) and a Mach-O one only 24 signed bits (8 MiB), so there a far offset is a separate
    /// add, through S2 when it needs a register.
    fn sym_addr(&mut self, dst: Gpr, sym: SymId, disp: i32) {
        let windows = self.env.target.os == TargetOs::Windows;

        if disp != 0 && (windows || !(-(1 << 23)..1 << 23).contains(&disp)) {
            self.e.adrp_add_sym(dst, sym, 0);
            self.add_const_with(dst, dst, i64::from(disp), S2);
        } else {
            self.e.adrp_add_sym(dst, sym, disp);
        }
    }

    /// The memory operand of `addr` for an access of `width`; builds what does not fit in `S0`
    /// (and may use `S1`).
    pub(super) fn mem(&mut self, addr: &Addr, width: Width) -> Mem {
        let mut disp = i64::from(addr.disp);
        let base = match addr.base {
            AddrBase::Reg(r) => gpr(r),
            AddrBase::Frame => Gpr::FP,
            AddrBase::Sym(sym) => {
                self.sym_addr(S0, sym, addr.disp);
                disp = 0;
                S0
            }
        };

        if let Some((index, shift)) = addr.index {
            let scale = width.bytes().trailing_zeros() as u8;

            self.add_const(S0, base, disp);

            if shift == 0 || shift == scale {
                return Mem::Indexed {
                    base: S0,
                    index: gpr(index),
                    extend: jaic_asm::a64::Extend::Lsl,
                    scaled: shift != 0,
                };
            }

            self.e
                .add_sub_rr_lsl(AddSub::Add, false, Size::X, S0, S0, gpr(index), shift);

            return Mem::offset(S0, 0);
        }

        if let Ok(d) = i32::try_from(disp)
            && load_offset_ok(width, d)
        {
            return Mem::offset(base, d);
        }

        self.add_const(S0, base, disp);
        Mem::offset(S0, 0)
    }

    /// A load of `ty` into `dst`; narrow integers are zero-extended.
    pub(super) fn load_ty(&mut self, ty: Ty, dst: PReg, mem: Mem) {
        if ty.is_float() || ty == Ty::F128 {
            self.e.fload(width(ty), fpr(dst), &mem);
        } else {
            self.e.load(width(ty), gpr(dst), &mem);
        }
    }

    pub(super) fn store_ty(&mut self, ty: Ty, src: PReg, mem: Mem) {
        if ty.is_float() || ty == Ty::F128 {
            self.e.fstore(width(ty), fpr(src), &mem);
        } else {
            self.e.store(width(ty), gpr(src), &mem);
        }
    }

    fn epilogue(&mut self) {
        let start = self.e.pos();

        self.e.mov_rr(Size::X, Gpr::SP, Gpr::FP);
        self.e.ldp(
            Size::X,
            Gpr::FP,
            Gpr::LR,
            &Mem::Post {
                base: Gpr::SP,
                disp: 16,
            },
        );

        let released = self.e.pos();

        self.e.ret();
        self.epilogues.push(Epilogue {
            start,
            released,
            end: self.e.pos(),
        });
    }

    /// An integer operand as a register, or as an immediate when it is a constant that `fits`.
    pub(super) fn src(&mut self, cx: &mut FuncCx<'_>, val: Val, fits: &impl Fits) -> Src {
        cx.use_src(self, val, fits)
    }
}

impl<E: Emit> A64Lower<'_, E> {
    /// The address a load or store of `w` through `addr` reaches. The hot form: `addr` in an
    /// integer register already, which needs no folding.
    fn access_addr(&mut self, cx: &mut FuncCx<'_>, addr: Val, w: Width) -> Addr {
        if let Some(r) = cx.held(addr)
            && r.class() == RegClass::Int
        {
            return Addr {
                base: AddrBase::Reg(r),
                index: None,
                disp: 0,
            };
        }

        cx.use_addr(self, addr, &MemFits(w))
    }

    /// The home at `disp` from the frame pointer, through `S2` when the offset does not fit.
    fn frame_mem(&mut self, disp: i32, width: Width) -> Mem {
        if load_offset_ok(width, disp) {
            return Mem::offset(Gpr::FP, disp);
        }

        self.add_const_with(S2, Gpr::FP, i64::from(disp), S2);
        Mem::offset(S2, 0)
    }

    /// `dst = base + value`, with `tmp` for a constant no instruction takes (`tmp` may be `dst`
    /// when `dst` is not `base`).
    fn add_const_with(&mut self, dst: Gpr, base: Gpr, value: i64, tmp: Gpr) {
        if add_imm_ok(value.unsigned_abs()).is_some() || value == 0 {
            self.add_const(dst, base, value);
        } else {
            self.e.mov_imm(Size::X, tmp, value as u64);
            self.e
                .add_sub_rr(AddSub::Add, false, Size::X, dst, base, tmp);
        }
    }
}

/// None of these touches `S0` or `S1`: the allocator asks for them between the target's own
/// instructions. `S2` is theirs.
impl<E: Emit> Moves for A64Lower<'_, E> {
    fn mov(&mut self, ty: Ty, dst: PReg, src: PReg) {
        if ty.is_float() {
            self.e.fmov_rr(prec(ty), fpr(dst), fpr(src));
        } else {
            self.e.mov_rr(Size::X, gpr(dst), gpr(src));
        }
    }

    fn load_const(&mut self, ty: Ty, dst: PReg, bits: u64) {
        if ty.is_float() {
            let sz = size(ty);

            if bits == 0 {
                self.e.fmov_from_gpr(prec(ty), fpr(dst), Gpr::ZR);
            } else {
                self.e.mov_imm(sz, S2, bits);
                self.e.fmov_from_gpr(prec(ty), fpr(dst), S2);
            }
        } else {
            self.e.mov_imm(Size::X, gpr(dst), bits);
        }
    }

    fn load_frame(&mut self, ty: Ty, dst: PReg, disp: i32) {
        let m = self.frame_mem(disp, width(ty));

        self.load_ty(ty, dst, m);
    }

    fn store_frame(&mut self, ty: Ty, disp: i32, src: PReg) {
        let m = self.frame_mem(disp, width(ty));

        self.store_ty(ty, src, m);
    }

    fn lea(&mut self, dst: PReg, addr: &Addr) {
        let d = gpr(dst);
        let disp = i64::from(addr.disp);

        match addr.base {
            AddrBase::Sym(sym) => self.sym_addr(d, sym, addr.disp),
            AddrBase::Reg(r) => self.add_const_with(d, gpr(r), disp, S2),
            AddrBase::Frame => self.add_const_with(d, Gpr::FP, disp, S2),
        }

        if let Some((index, shift)) = addr.index {
            self.e
                .add_sub_rr_lsl(AddSub::Add, false, Size::X, d, d, gpr(index), shift);
        }
    }
}

impl<E: Emit> TargetLower for A64Lower<'_, E> {
    fn reg_info(&self) -> &'static RegInfo {
        &REGS
    }

    #[inline]
    fn refuses(func: &Func, inst: &Inst, target: Target) -> Option<Refusal> {
        let name = || crate::check::inst_name(inst);
        let ok = match inst {
            Inst::IConst {
                ty, ..
            } => is_int(*ty),
            Inst::FConst {
                ty, ..
            } => ty.is_float(),
            Inst::Bin {
                op,
                ty,
                ..
            } => {
                let float_op = matches!(op, BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv);

                if float_op {
                    ty.is_float()
                } else {
                    is_int(*ty)
                }
            }
            Inst::Un {
                op,
                ty,
                ..
            } => {
                if *op == jaic::ir::UnOp::FNeg {
                    ty.is_float()
                } else {
                    is_int(*ty)
                }
            }
            Inst::Cmp {
                ty, ..
            } => is_int(*ty) || ty.is_float(),
            Inst::Conv {
                from,
                to,
                ..
            } => (is_int(*from) || from.is_float()) && (is_int(*to) || to.is_float()),
            Inst::SlotAddr {
                ..
            } => true,
            Inst::GlobalAddr {
                ..
            }
            | Inst::FuncAddr {
                ..
            }
            | Inst::ForeignAddr {
                ..
            }
            | Inst::PtrAdd {
                ..
            }
            | Inst::Loc {
                ..
            } => true,
            Inst::Load {
                ..
            }
            | Inst::Store {
                ..
            }
            | Inst::Copy {
                ..
            }
            | Inst::Vector {
                ..
            }
            | Inst::Zero {
                ..
            } => true,
            Inst::Call(call) => match &call.callee {
                Callee::Indirect(_, sig) => {
                    return refuses_sig(sig, target)
                        .map(|why| Refusal::fault(format!("{} ({why})", name())));
                }
                _ => true,
            },
            Inst::Intrinsic(i) => return super::intrinsics::refuses(func, i, target),
            Inst::Asm(_) => true,
        };

        (!ok).then(|| Refusal::fault(name()))
    }

    fn refuses_term(_func: &Func, _term: &Term, _target: Target) -> Option<Refusal> {
        None
    }

    fn refuses_func(func: &Func, target: Target) -> Option<Refusal> {
        if target.cpu != TargetCpu::Arm64 {
            return Some(Refusal::fault("this target's calling convention"));
        }

        // The prologue's two `sub`s reach 16 MiB; the rest of that is left for spills and
        // outgoing arguments.
        if func.slots.iter().map(|s| s.size).sum::<u64>() >= 15 << 20 {
            return Some(Refusal::new(
                Rule::FrameSize,
                "a stack frame of 15 MiB or more on arm64",
            ));
        }

        refuses_definition(&func.sig, target).map(Refusal::fault)
    }

    fn code(&mut self) -> &mut dyn Code {
        &mut self.e
    }

    fn begin(&mut self, cx: &mut FuncCx<'_>) {
        let func = cx.func();
        let insts: usize = func.blocks.iter().map(|b| b.insts.len() + 1).sum();

        self.far = insts * BYTES_PER_INST >= 1 << 20;
        self.checks.begin(cx);
        self.out_bytes = 0;
        self.epilogues.clear();
        self.plan = self.env.plan(&func.sig);
        self.e.stp(
            Size::X,
            Gpr::FP,
            Gpr::LR,
            &Mem::Pre {
                base: Gpr::SP,
                disp: -16,
            },
        );
        self.e.mov_rr(Size::X, Gpr::FP, Gpr::SP);
        self.frame_token = self.e.sub_sp_patchable();
        self.probe = None;

        // Windows grows the stack one guard page at a time: the frame's pages are touched in
        // order, from the top, before any use (out of line, since the size is known at the end).
        if self.env.target.os == TargetOs::Windows {
            let (probe, back) = (self.e.label(), self.e.label());

            self.e.b(probe);
            self.e.bind(back);
            self.probe = Some((probe, back));
        }
    }

    fn enter_block(&mut self, _cx: &mut FuncCx<'_>, block: BlockId) {
        self.checks.enter_block(block);
    }

    fn loc(&mut self, inst: &Inst) {
        self.checks.loc(inst);
    }

    fn inst(&mut self, cx: &mut FuncCx<'_>, inst: &Inst) {
        match inst {
            Inst::IConst {
                dst,
                ty,
                value,
            } => {
                let d = cx.def_reg(self, *dst);

                self.e.mov_imm(size(*ty), gpr(d), masked(*ty, *value));
            }
            Inst::FConst {
                dst,
                ty,
                value,
            } => {
                let bits = if *ty == Ty::F32 {
                    u64::from((value.0 as f32).to_bits())
                } else {
                    value.0.to_bits()
                };
                let d = cx.def_reg(self, *dst);

                self.load_const(*ty, d, bits);
            }
            Inst::Bin {
                dst,
                op,
                ty,
                a,
                b,
            } => self.bin(cx, *dst, *op, *ty, *a, *b),
            Inst::Un {
                dst,
                op,
                ty,
                a,
            } => match op {
                jaic::ir::UnOp::FNeg => {
                    let r = fpr(cx.use_reg(self, *a));
                    let d = fpr(cx.def_reg(self, *dst));

                    self.e.fneg(prec(*ty), d, r);
                }
                jaic::ir::UnOp::Neg => {
                    let r = gpr(cx.use_reg(self, *a));
                    let d = gpr(cx.def_reg(self, *dst));

                    self.e
                        .add_sub_rr_lsl(AddSub::Sub, true, size(*ty), d, Gpr::ZR, r, 0);
                }
                jaic::ir::UnOp::Not => {
                    let r = gpr(cx.use_reg(self, *a));
                    let d = gpr(cx.def_reg(self, *dst));

                    self.e.logic_rr(Logic::Orn, size(*ty), d, Gpr::ZR, r);
                }
            },
            Inst::Cmp {
                dst,
                op,
                ty,
                a,
                b,
            } => {
                // A compare whose only use is its block's branch is made there (`term`).
                if cx.is_lazy(*dst) {
                    return;
                }

                self.compare(cx, *op, *ty, *a, *b);

                let d = gpr(cx.def_reg(self, *dst));

                self.e.cset(Size::W, int_cond(*op), d);
            }
            Inst::Conv {
                dst,
                op,
                from,
                to,
                src,
            } => self.conv(cx, *dst, *op, *from, *to, *src),
            Inst::SlotAddr {
                dst,
                slot,
            } => {
                let d = cx.def_reg(self, *dst);
                let addr = cx.slot(*slot);
                let align = cx.func().slots[slot.0 as usize].align;

                if align > 16 {
                    // The frame gave the slot `align - 16` bytes more: its address rounds up.
                    self.lea(
                        d,
                        &Addr {
                            disp: addr.disp + align as i32 - 1,
                            ..addr
                        },
                    );
                    self.e
                        .logic_ri(Logic::And, Size::X, gpr(d), gpr(d), align.wrapping_neg());
                } else {
                    self.lea(d, &addr);
                }
            }
            Inst::GlobalAddr {
                dst,
                global,
            } => {
                let sym = self.env.symbols.global(*global);

                self.symbol_address(cx, *dst, sym);
            }
            Inst::FuncAddr {
                dst,
                func,
            } => {
                let sym = self.env.symbols.func(*func);

                self.symbol_address(cx, *dst, sym);
            }
            Inst::ForeignAddr {
                dst,
                foreign,
            } => {
                let (sym, access) = self.env.symbols.foreign(*foreign);
                let d = gpr(cx.def_reg(self, *dst));

                match access {
                    // The pointer `__imp_name` holds the address.
                    SymAccess::DllImport => {
                        self.e.adrp_add_sym(d, sym, 0);
                        self.e.load(Width::B8, d, &Mem::offset(d, 0));
                    }
                    // A function's import thunk.
                    _ if self.env.target.os == TargetOs::Windows => self.e.adrp_add_sym(d, sym, 0),
                    // Through the GOT whatever the access: the symbol may be in a shared library.
                    _ => self.e.adrp_ldr_got(d, sym),
                }
            }
            Inst::Load {
                dst,
                ty,
                addr,
            } => {
                let a = self.access_addr(cx, *addr, width(*ty));

                self.null_check_addr(cx, *addr, &a, jaic::ir::NULL_READ);

                let d = cx.def_reg(self, *dst);
                let m = self.mem(&a, width(*ty));

                self.load_ty(*ty, d, m);
                self.checks.note_load(*dst, *ty, *addr);
            }
            Inst::Store {
                ty,
                addr,
                value,
            } => {
                let a = self.access_addr(cx, *addr, width(*ty));

                self.null_check_addr(cx, *addr, &a, jaic::ir::NULL_WRITE);

                let r = cx.use_reg(self, *value);
                let m = self.mem(&a, width(*ty));

                self.store_ty(*ty, r, m);
                self.checks.note_store(*ty, *addr, *value);
            }
            Inst::PtrAdd {
                dst,
                base,
                offset,
                ..
            } => {
                let rb = gpr(cx.use_reg(self, *base));
                let so = self.src(cx, *offset, &AddImm);
                let d = gpr(cx.def_reg(self, *dst));

                match so {
                    Src::Reg(r) => self
                        .e
                        .add_sub_rr(AddSub::Add, false, Size::X, d, rb, gpr(r)),
                    Src::Imm(i) => self.add_const(d, rb, i),
                }
            }
            Inst::Copy {
                dst,
                src,
                size,
            } => self.copy_or_zero(cx, *dst, Some(*src), *size),
            Inst::Vector {
                spec,
                dst,
                a,
                b,
            } => self.vector(cx, *spec, *dst, *a, *b),
            Inst::Zero {
                dst,
                size,
            } => self.copy_or_zero(cx, *dst, None, *size),
            Inst::Call(_)
            | Inst::Intrinsic(_)
            | Inst::Asm(_)
            | Inst::Loc {
                ..
            } => {
                unreachable!("the driver lowers calls, intrinsics, `#asm` blocks and line markers")
            }
        }
    }

    fn llvm_intrinsic(
        &mut self,
        cx: &mut FuncCx<'_>,
        op: jaic::ir::LlvmIntrinsic,
        call: &jaic::ir::CallInst,
    ) {
        self.lower_llvm(cx, op, &call.args, &call.results);
    }

    fn asm(&mut self, cx: &mut FuncCx<'_>, asm: &jaic::ir::asm::AsmInst) {
        self.asm_block(cx, asm);
    }

    fn intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        self.lower_intrinsic(cx, inst);
    }

    fn term(&mut self, cx: &mut FuncCx<'_>, term: &Term, next: Option<BlockId>) {
        match term {
            Term::Jump(b) => {
                if next != Some(*b) {
                    self.e.b(cx.block_label(*b));
                }
            }
            Term::Branch {
                cond,
                then_block,
                else_block,
            } => {
                // The flags of a lazy compare, or of the condition tested against zero.
                let taken = if let Some(&Inst::Cmp {
                    op,
                    ty,
                    a,
                    b,
                    ..
                }) = cx.lazy_def(*cond)
                {
                    self.compare(cx, op, ty, a, b);
                    int_cond(op)
                } else {
                    let c = gpr(cx.use_reg(self, *cond));

                    self.e.logic_ri(Logic::Ands, Size::W, Gpr::ZR, c, 0xff);
                    Cond::Ne
                };

                if next == Some(*then_block) {
                    let l = cx.block_label(*else_block);

                    self.bcond(taken.negate(), l);
                } else {
                    let l = cx.block_label(*then_block);

                    self.bcond(taken, l);

                    if next != Some(*else_block) {
                        self.e.b(cx.block_label(*else_block));
                    }
                }
            }
            Term::Switch {
                value,
                ty,
                cases,
                default,
            } => self.switch(cx, *value, *ty, cases, *default),
            Term::Ret(values) => {
                let RetPlan::Scalars {
                    in_regs,
                    spill,
                } = self.plan.ret.clone()
                else {
                    let plan = self.plan.clone();

                    crate::func::calls::ret_aggregate(self, cx, &plan);
                    self.epilogue();

                    return;
                };

                for (i, &val) in values.iter().enumerate() {
                    if let Some(&r) = in_regs.get(i) {
                        cx.use_reg_in(self, val, r);
                        continue;
                    }

                    let Some(ArgLoc::Stack {
                        offset,
                    }) = spill
                    else {
                        unreachable!("results past the registers have a spill area");
                    };
                    let k = (i - in_regs.len()) as i32;
                    let r = cx.use_reg(self, val);
                    let ty = cx.ty(val);
                    let m = self.mem(
                        &Addr {
                            base: AddrBase::Frame,
                            index: None,
                            disp: 16 + offset as i32 + 8 * k,
                        },
                        width(ty),
                    );

                    self.store_ty(ty, r, m);
                }

                if let Some(extend) = c_result_extension(&cx.func().sig)
                    && let (Some(&v), Some(&r)) = (values.first(), in_regs.first())
                {
                    let ty = cx.ty(v);

                    self.extend_c(ty, extend == Extend::Sign, r);
                }

                self.epilogue();
            }
            Term::Unreachable => self.e.brk(1),
        }
    }

    fn call(&mut self, target: CallTarget, plan: &CallPlan) {
        self.out_bytes = self.out_bytes.max(plan.stack_bytes);

        match target {
            CallTarget::Sym(sym, SymAccess::Got) => {
                self.e.adrp_ldr_got(S0, sym);
                self.e.blr(S0);
            }
            CallTarget::Sym(sym, _) => self.e.bl_sym(sym),
            CallTarget::Reg(r) => self.e.blr(gpr(r)),
        }
    }

    fn store_stack_arg(&mut self, ty: Ty, sp_offset: u32, src: PReg) {
        self.out_bytes = self.out_bytes.max(sp_offset + 8);

        // `src` is usually `S0`, which `mem` builds a far address in: build it in `S1` instead.
        let w = width(ty);
        let m = match i32::try_from(sp_offset) {
            Ok(d) if load_offset_ok(w, d) => Mem::offset(Gpr::SP, d),
            _ => {
                self.add_const_with(S1, Gpr::SP, i64::from(sp_offset), S1);
                Mem::offset(S1, 0)
            }
        };

        self.store_ty(ty, src, m);
    }

    fn zero_extend(&mut self, ty: Ty, r: PReg) {
        self.extend(ty, false, gpr(r), gpr(r));
    }

    fn extend_c(&mut self, ty: Ty, signed: bool, r: PReg) {
        if matches!(ty, Ty::I8 | Ty::I16) {
            self.extend(ty, signed, gpr(r), gpr(r));
        }
    }

    fn load_param(&mut self, ty: Ty, dst: PReg, offset: u32) {
        let m = self.mem(
            &Addr {
                base: AddrBase::Frame,
                index: None,
                disp: 16 + offset as i32,
            },
            width(ty),
        );

        self.load_ty(ty, dst, m);
    }

    fn copy_source(&self) -> Option<PReg> {
        Some(PReg::int(S0.0))
    }

    fn piece_source(&self) -> Option<PReg> {
        Some(PReg::int(S0.0))
    }

    fn copy_bytes(&mut self, _cx: &mut FuncCx<'_>, dst: &Addr, src: &Addr, size: u64) {
        self.copy_addr(dst, src, size);
    }

    fn load_piece(&mut self, piece: PieceTy, dst: PReg, addr: &Addr) {
        let ty = crate::func::calls::piece_ty(piece);
        let m = self.mem(addr, width(ty));

        self.load_ty(ty, dst, m);
    }

    fn store_piece(&mut self, piece: PieceTy, addr: &Addr, src: PReg) {
        let ty = crate::func::calls::piece_ty(piece);
        let m = self.mem(addr, width(ty));

        self.store_ty(ty, src, m);
    }

    fn load_bytes(&mut self, dst: PReg, addr: &Addr, bytes: u32) {
        // The address in S1 (it may be based on `dst` or on S0, the `piece_source`, which the
        // aggregate's later pieces still need), the value gathered in S2 from loads of 4, 2 and
        // 1 bytes, each through `dst`: nothing past `bytes` is read.
        self.lea(PReg::int(S1.0), addr);

        let d = gpr(dst);
        let mut done = 0;

        for w in [Width::B4, Width::B2, Width::B1] {
            if bytes - done >= w.bytes() {
                let to = if done == 0 {
                    S2
                } else {
                    d
                };

                self.e.load(w, to, &Mem::offset(S1, done as i32));

                if done > 0 {
                    self.e
                        .shift_ri(ShiftOp::Lsl, Size::X, d, d, (8 * done) as u8);
                    self.e.logic_rr(Logic::Orr, Size::X, S2, S2, d);
                }

                done += w.bytes();
            }
        }

        self.e.mov_rr(Size::X, d, S2);
    }

    fn store_bytes(&mut self, addr: &Addr, src: PReg, bytes: u32) {
        // The address in S0 first (building it may use S1), then the value shifted down in S1.
        self.lea(PReg::int(S0.0), addr);
        self.e.mov_rr(Size::X, S1, gpr(src));

        let mut done = 0;

        for w in [Width::B4, Width::B2, Width::B1] {
            if bytes - done >= w.bytes() {
                self.e.store(w, S1, &Mem::offset(S0, done as i32));
                self.e
                    .shift_ri(ShiftOp::Lsr, Size::X, S1, S1, (8 * w.bytes()) as u8);
                done += w.bytes();
            }
        }
    }

    fn move_bits(&mut self, ty: Ty, dst: PReg, src: PReg) {
        if dst.class() == crate::reg::RegClass::Int {
            self.e.fmov_to_gpr(prec(ty), gpr(dst), fpr(src));
        } else {
            self.e.fmov_from_gpr(prec(ty), fpr(dst), gpr(src));
        }
    }

    fn load_stack_result(&mut self, ty: Ty, dst: PReg, sp_offset: u32) {
        self.out_bytes = self.out_bytes.max(sp_offset + 8);

        let m = self.mem(
            &Addr {
                base: AddrBase::Reg(PReg::int(31)),
                index: None,
                disp: sp_offset as i32,
            },
            width(ty),
        );

        self.load_ty(ty, dst, m);
    }

    fn end(&mut self, cx: &mut FuncCx<'_>, frame: &FrameLayout) -> FrameDesc {
        self.emit_stubs();

        let size = frame.size + self.out_bytes.next_multiple_of(16);

        if let Some((probe, back)) = self.probe {
            self.e.bind(probe);

            if size >= 4096 {
                for below in (4096..size).step_by(4096).chain([size]) {
                    let m = self.mem(
                        &Addr {
                            base: AddrBase::Frame,
                            index: None,
                            disp: -(below as i32),
                        },
                        Width::B8,
                    );

                    self.e.load(Width::B8, S1, &m);
                }
            }

            self.e.b(back);
        }

        self.e.patch_frame(self.frame_token, size);
        FrameDesc {
            func: cx.sym(),
            code_len: self.e.pos(),
            after_push: 4,
            after_set_fp: 8,
            prologue_len: 16,
            frame_size: size,
            saved: Vec::new(),
            frameless: false,
            epilogues: std::mem::take(&mut self.epilogues),
        }
    }
}
