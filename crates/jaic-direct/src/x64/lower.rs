//! The x86-64 target of the lowering, written once over [`Emit`].
//!
//! Values: an integer value in a register or a home is zero-extended from its type's width to
//! 64 bits, as the interpreter's register words are. Every definition keeps that, so a use reads
//! the whole register; an operation of a narrow type computes at 32 bits and extends.
//!
//! Failed checks (null pointers, bounds, division by zero) branch to code after the function
//! body that reports through `Program::check_failed` and stops at `ud2`, so the hot path is a
//! compare and a branch not taken.
use jaic::abi::Arch;
use jaic::ir::{
    BlockId, CallInst, CheckReason, Extend, Func, Inst, IntrinsicInst, LlvmIntrinsic, Term, Ty, Val,
};
use jaic::target::Target;
use jaic::target_features::{Feature, FeatureSet};
use jaic_asm::x64::{Alu, Base, Cond, Emit, Gpr, Mem, Scale, Shift, Size, Xmm};
use jaic_asm::{Code, Label, Prec};
use jaic_object::{Epilogue, FrameDesc, RelocKind, SymId};

use super::regs::{REGS, WIN_REGS};
use super::select::{self, Compare};
use crate::abi::{ArgLoc, CallPlan, PieceTy, RetPlan};
use crate::check::Refusal;
use crate::func::calls::CallTarget;
use crate::func::calls::c_result_extension;
use crate::func::calls::piece_ty;
use crate::func::cx::{Addr, AddrBase, FuncCx, Moves};
use crate::func::frame::FrameLayout;
use crate::func::lower::{Env, TargetLower};
use crate::reg::{PReg, RegClass, RegInfo};
use crate::symbols::SymAccess;

/// Addresses below this are never mapped: an access there is a null-pointer access.
const FIRST_PAGE: i32 = 4096;

/// Copies and fills up to this size are unrolled moves; larger ones are `rep movsb`/`rep stosb`.
pub(super) const UNROLL: u64 = 256;

/// An operand of a failed-check report.
#[derive(Clone, Copy, Debug)]
pub(super) enum Opnd {
    Reg(Gpr),
    Imm(i64),
}

/// Out-of-line code: a failed check that reports and stops.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stub {
    label: Label,
    reason: u64,
    a: Opnd,
    b: Opnd,
    line: u32,
    file: u32,
    /// The line marker in effect at the check, for the debugger's line table.
    mark: Option<u32>,
}

/// How failed checks are reported: `check_failed(reason, a, b, fatal, line, file)`.
struct Reporter {
    sym: SymId,
    args: Vec<ArgLoc>,
    stack_bytes: u32,
}

/// The x86-64 lowering over the emitter `E`.
pub struct X64Lower<'a, E: Emit> {
    /// The emitter.
    pub e: E,
    pub(super) env: Option<&'a Env<'a>>,
    frame_token: u32,
    /// The largest outgoing argument area of a call in this function.
    outgoing: u32,
    /// The epilogues of the function so far (see [`FrameDesc::epilogues`]).
    epilogues: Vec<Epilogue>,
    stubs: Vec<Stub>,
    /// Per value: the integer constant it is, for operands that fold.
    pub(super) consts: Vec<Option<u64>>,
    nulls: crate::func::nulls::Nulls,
    /// The source position of the last `Inst::Loc`.
    pub(super) line: u32,
    pub(super) file: u32,
    /// How many `Inst::Loc` markers of the function have been met.
    marks: u32,
    reporter: Option<Reporter>,
    /// The registers of the target's convention.
    pub(super) regs: &'static RegInfo,
    /// The float scratch register.
    pub(super) xs: Xmm,
    /// Whether this function may use AVX2: it is declared `#target_features` with it.
    pub(super) avx2: bool,
    /// Whether the vector piece being emitted is a `ymm` one.
    pub(super) wide: bool,
    /// Windows: frames are probed page by page, out of line after the prologue.
    probe: Option<(Label, Label)>,
    pub(super) windows: bool,
}

pub(super) fn gpr(r: PReg) -> Gpr {
    Gpr(r.hw())
}

pub(super) fn xmm(r: PReg) -> Xmm {
    Xmm(r.hw())
}

/// The width an integer type is stored and compared at.
pub(super) fn size_of(ty: Ty) -> Size {
    match ty {
        Ty::I8 => Size::B1,
        Ty::I16 => Size::B2,
        Ty::I32 | Ty::F32 => Size::B4,
        _ => Size::B8,
    }
}

/// The width an integer type computes at: 32 bits for the narrow ones.
pub(super) fn arith_size(ty: Ty) -> Size {
    match ty {
        Ty::I8 | Ty::I16 | Ty::I32 => Size::B4,
        _ => Size::B8,
    }
}

/// Bits of an integer type.
pub(super) fn bits_of(ty: Ty) -> u32 {
    size_of(ty).bytes() * 8
}

pub(super) fn prec(ty: Ty) -> Prec {
    match ty {
        Ty::F32 | Ty::I32 | Ty::I16 | Ty::I8 => Prec::F32,
        _ => Prec::F64,
    }
}

/// `value` masked to the width of `ty`.
pub(super) fn mask(ty: Ty, value: u64) -> u64 {
    match ty {
        Ty::I8 => value & 0xff,
        Ty::I16 => value & 0xffff,
        Ty::I32 | Ty::F32 => value & 0xffff_ffff,
        _ => value,
    }
}

/// `value` of type `ty` sign-extended to 64 bits.
pub(super) fn sext(ty: Ty, value: u64) -> i64 {
    match ty {
        Ty::I8 => value as u8 as i8 as i64,
        Ty::I16 => value as u16 as i16 as i64,
        Ty::I32 => value as u32 as i32 as i64,
        _ => value as i64,
    }
}

/// The immediate an operation of `size` sees for constant `value`, if it has one.
pub(super) fn imm_at(size: Size, value: u64) -> Option<i32> {
    match size {
        Size::B1 => Some(i32::from(value as u8 as i8)),
        Size::B2 => Some(i32::from(value as u16 as i16)),
        Size::B4 => Some(value as u32 as i32),
        Size::B8 => i32::try_from(value as i64).ok(),
    }
}

pub(super) fn mem(addr: &Addr) -> Mem {
    let scale = |shift| match shift {
        0 => Scale::S1,
        1 => Scale::S2,
        2 => Scale::S4,
        _ => Scale::S8,
    };

    Mem {
        base: match addr.base {
            AddrBase::Reg(r) => Base::Reg(gpr(r)),
            AddrBase::Frame => Base::Reg(Gpr::RBP),
            AddrBase::Sym(s) => Base::Rip(s),
        },
        index: addr.index.map(|(r, s)| (gpr(r), scale(s))),
        disp: addr.disp,
    }
}

pub(super) fn plus(m: &Mem, by: i32) -> Mem {
    Mem {
        disp: m.disp + by,
        ..*m
    }
}

impl<'a, E: Emit> X64Lower<'a, E> {
    /// A lowering that emits through `e`, for the program of `env`.
    pub fn new(e: E, env: &'a Env<'a>) -> Self {
        let reporter = env.program.check_failed.and_then(|id| {
            let sig = env.program.func_sig(id)?;
            let plan = env.plan(sig);
            let args = plan
                .args
                .iter()
                .map(|a| match a {
                    crate::abi::ArgPlan::Scalar {
                        loc, ..
                    } => Some(*loc),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;

            (args.len() == 6).then(|| Reporter {
                sym: env.symbols.func(id),
                args,
                stack_bytes: plan.stack_bytes,
            })
        });

        let windows = env.target.os == jaic::target::TargetOs::Windows;
        let regs = if windows {
            &WIN_REGS
        } else {
            &REGS
        };

        X64Lower {
            e,
            env: Some(env),
            regs,
            xs: xmm(regs.scratch[1]),
            avx2: false,
            wide: false,
            probe: None,
            windows,
            frame_token: 0,
            outgoing: 0,
            epilogues: Vec::new(),
            stubs: Vec::new(),
            consts: Vec::new(),
            nulls: crate::func::nulls::Nulls::default(),
            line: 0,
            file: 0,
            marks: 0,
            reporter,
        }
    }

    /// The relocation of a call to a procedure: ELF's PLT call, Mach-O's branch, COFF's REL32.
    /// A data reference (`X64Pc32`, Mach-O's `SIGNED`) cannot reach a function in a dylib.
    pub(super) fn call_kind(&self) -> RelocKind {
        RelocKind::X64Plt32
    }

    pub(super) fn env(&self) -> &'a Env<'a> {
        self.env
            .expect("a lowering that emits code has its program")
    }

    /// The results where the plan of the function says, then the epilogue.
    fn ret(&mut self, cx: &mut FuncCx<'_>, values: &[Val]) {
        let plan = self.env().plan(&cx.func().sig);
        let RetPlan::Scalars {
            in_regs,
            spill,
        } = &plan.ret
        else {
            crate::func::calls::ret_aggregate(self, cx, &plan);
            self.epilogue();

            return;
        };

        // Results past the registers: each through a scratch register to the caller's area.
        if let Some(ArgLoc::Stack {
            offset,
        }) = spill
        {
            for (k, &v) in values.iter().skip(in_regs.len()).enumerate() {
                let ty = cx.ty(v);
                let s = self.regs.scratch[RegClass::of(ty).index()];

                cx.copy_to(self, v, s);
                self.store_from(
                    ty,
                    &Mem::base(Gpr::RBP, 16 + (*offset + 8 * k as u32) as i32),
                    s,
                );
            }
        }

        for (&v, &r) in values.iter().zip(in_regs) {
            cx.use_reg_in(self, v, r);
        }

        if let Some(extend) = c_result_extension(&cx.func().sig)
            && let (Some(&v), Some(&r)) = (values.first(), in_regs.first())
        {
            let ty = cx.ty(v);

            self.extend_c(ty, extend == Extend::Sign, r);
        }

        self.epilogue();
    }

    fn epilogue(&mut self) {
        let start = self.e.pos();

        // Windows' unwinder recognises an epilogue that starts with `lea rsp, [rbp+N]` (or
        // `add rsp, N`), not with `mov rsp, rbp`.
        if self.windows {
            self.e.lea(Gpr::RSP, &Mem::base(Gpr::RBP, 0));
        } else {
            self.e.mov_rr(Size::B8, Gpr::RSP, Gpr::RBP);
        }

        self.e.pop(Gpr::RBP);

        let released = self.e.pos();

        self.e.ret();
        self.epilogues.push(Epilogue {
            start,
            released,
            end: self.e.pos(),
        });
    }

    /// Makes `r` hold a value of `ty` zero-extended from its width.
    pub(super) fn ext(&mut self, ty: Ty, r: Gpr) {
        match ty {
            Ty::I8 => self.e.movzx_rr(Size::B1, r, r),
            Ty::I16 => self.e.movzx_rr(Size::B2, r, r),
            Ty::I32 => self.e.mov_rr(Size::B4, r, r),
            _ => {}
        }
    }

    /// The constant `v` is, if it is one.
    pub(super) fn konst(&self, v: Val) -> Option<u64> {
        self.consts.get(v.0 as usize).copied().flatten()
    }

    /// `v` in a general register; a float value's bits are moved to a temporary.
    pub(super) fn int_use(&mut self, cx: &mut FuncCx<'_>, v: Val) -> Gpr {
        let ty = cx.ty(v);
        let r = cx.use_reg(self, v);

        if r.class() == RegClass::Float {
            let t = cx.temp(self, RegClass::Int);

            self.e.fbits_to_gpr(prec(ty), gpr(t), xmm(r));

            return gpr(t);
        }

        gpr(r)
    }

    /// `v` in an `xmm` register as a float of precision `p`; an integer value's bits are moved.
    pub(super) fn float_use(&mut self, cx: &mut FuncCx<'_>, v: Val, p: Prec) -> Xmm {
        let ty = cx.ty(v);
        let r = cx.use_reg(self, v);

        if r.class() == RegClass::Int {
            let t = cx.temp(self, RegClass::Float);

            self.e.fbits_from_gpr(p, xmm(t), gpr(r));

            return xmm(t);
        }

        if prec(ty) != p {
            let t = cx.temp(self, RegClass::Float);

            self.e.fbits_to_gpr(prec(ty), Gpr::R11, xmm(r));
            self.e.fbits_from_gpr(p, xmm(t), Gpr::R11);

            return xmm(t);
        }

        xmm(r)
    }

    /// Branches to a report of `reason` when `cond` holds.
    pub(super) fn check(&mut self, cond: Cond, reason: CheckReason, a: Opnd, b: Opnd) {
        let label = self.stub(reason as u64, a, b);

        self.e.jcc(cond, label);
    }

    /// A new out-of-line report of `reason` at the current line; its label.
    pub(super) fn stub(&mut self, reason: u64, a: Opnd, b: Opnd) -> Label {
        let label = self.e.label();

        self.stubs.push(Stub {
            label,
            reason,
            a,
            b,
            line: self.line,
            file: self.file,
            mark: self.marks.checked_sub(1),
        });
        label
    }

    /// Checks that the address in `r` (the value `addr`) is not in the first page, when the
    /// null-check state says it must be checked.
    /// The memory an access through `addr` reaches. With a null check, `addr` in a register,
    /// checked; without one, folded (a slot's frame address, a symbol, base plus displacement).
    pub(super) fn access(&mut self, cx: &mut FuncCx<'_>, addr: Val, kind: u64) -> Mem {
        // The hot form: the address in an integer register already.
        if let Some(r) = cx.held(addr)
            && r.class() == RegClass::Int
        {
            let needed = self.nulls.needed(cx, addr);

            self.checked(needed, gpr(r), kind);

            return Self::at(gpr(r));
        }

        let needed = self.nulls.needed(cx, addr);

        if needed || cx.ty(addr).is_float() {
            let a = self.int_use(cx, addr);

            self.checked(needed, a, kind);

            return Self::at(a);
        }

        mem(&cx.use_addr(self, addr, &AnyDisp))
    }

    /// `dst` = the address of the program's own `sym`.
    fn symbol_address(&mut self, cx: &mut FuncCx<'_>, dst: Val, sym: SymId) {
        let d = gpr(cx.def_reg(self, dst));

        if self.env().symbols.through_got(sym) {
            self.e.mov_got(d, sym);
        } else {
            self.e.lea_sym(d, sym, 0);
        }
    }

    pub(super) fn null_check(&mut self, cx: &FuncCx<'_>, addr: Val, r: Gpr, kind: u64) {
        let needed = self.nulls.needed(cx, addr);

        self.checked(needed, r, kind);
    }

    /// The null check of the address in `r`, when `needed`.
    fn checked(&mut self, needed: bool, r: Gpr, kind: u64) {
        if needed {
            self.e.alu_ri(Alu::Cmp, Size::B8, r, FIRST_PAGE);
            self.check(
                Cond::B,
                CheckReason::NullPointer,
                Opnd::Imm(kind as i64),
                Opnd::Reg(r),
            );
        }
    }

    /// Puts the report arguments in place and calls the reporter, with `a` in `r11` and `b` in
    /// `rax` already, then stops when `fatal`. Every register may be destroyed.
    pub(super) fn report(&mut self, reason: u64, fatal: bool, line: u32, file: u32) {
        let Some(rep) = self.reporter.take() else {
            return;
        };
        let file_sym = self.env().symbols.file(file);

        self.outgoing = self.outgoing.max(rep.stack_bytes);

        for (k, loc) in rep.args.iter().enumerate() {
            let r = match loc {
                ArgLoc::Reg(r) => gpr(*r),
                ArgLoc::Stack {
                    ..
                } => Gpr::R10,
            };

            match k {
                1 => self.e.mov_rr(Size::B8, r, Gpr::R11),
                2 => self.e.mov_rr(Size::B8, r, Gpr::RAX),
                5 => match file_sym {
                    Some(s) => self.e.lea_sym(r, s, 0),
                    None => self.e.alu_rr(Alu::Xor, Size::B4, r, r),
                },
                _ => {
                    let value = match k {
                        0 => reason,
                        3 => u64::from(fatal),
                        _ => u64::from(line),
                    };

                    self.e.mov_ri(Size::B8, r, value as i64);
                }
            }

            if let ArgLoc::Stack {
                offset,
            } = loc
            {
                self.e
                    .mov_mr(Size::B8, &Mem::base(Gpr::RSP, *offset as i32), Gpr::R10);
            }
        }

        self.e.call_sym(rep.sym, self.call_kind());
        self.reporter = Some(rep);
    }

    fn emit_stubs(&mut self, cx: &mut FuncCx<'_>) {
        let mut stubs = std::mem::take(&mut self.stubs);
        // One reporting tail per source file of the function's checks (nearly always one).
        let mut tails: Vec<(u32, Label)> = Vec::new();

        // The latest check first: the scopes that are still open where the body ends are those of
        // the latest checks, and each then stays one range of code.
        for stub in stubs.iter().rev() {
            self.e.bind(stub.label);

            if let Some(n) = stub.mark {
                cx.mark_line_again(self.e.pos(), n);
            }

            if self.reporter.is_none() {
                self.e.ud2();
                continue;
            }

            // `a` to r11 and `b` to rax; through the stack when either is in the other's place.
            match (stub.a, stub.b) {
                (Opnd::Reg(a), Opnd::Reg(b)) => {
                    self.e.push(a);
                    self.e.push(b);
                    self.e.pop(Gpr::RAX);
                    self.e.pop(Gpr::R11);
                }
                (a, b) => {
                    match b {
                        Opnd::Reg(r) if r != Gpr::RAX => self.e.mov_rr(Size::B8, Gpr::RAX, r),
                        Opnd::Reg(_) => {}
                        Opnd::Imm(v) => self.e.mov_ri(Size::B8, Gpr::RAX, v),
                    }

                    match a {
                        Opnd::Reg(r) if r != Gpr::R11 => self.e.mov_rr(Size::B8, Gpr::R11, r),
                        Opnd::Reg(_) => {}
                        Opnd::Imm(v) => self.e.mov_ri(Size::B8, Gpr::R11, v),
                    }
                }
            }

            // The reason and the line, for the tail to unpack.
            self.e.mov_ri(
                Size::B8,
                Gpr::R10,
                ((stub.reason << 32) | u64::from(stub.line)) as i64,
            );

            let tail = if let Some(&(_, l)) = tails.iter().find(|t| t.0 == stub.file) {
                l
            } else {
                let l = self.e.label();

                tails.push((stub.file, l));
                l
            };

            // A call, so that the reporter returns into this stub: a debugger stopped under
            // it reads the check's line. The tail passes that return address on.
            self.e.call(tail);
        }

        for (file, label) in tails {
            self.e.bind(label);
            self.report_packed(file);
        }

        stubs.clear();
        self.stubs = stubs;
    }

    /// The tail of the check stubs of `file`: calls the reporter, fatally, with `a` in r11, `b` in
    /// rax and the reason and line packed in r10 (`reason << 32 | line`). Reached by a call, it
    /// jumps to the reporter, which so takes the stub's return address as its own; the
    /// arguments on the stack lie beyond that address.
    fn report_packed(&mut self, file: u32) {
        let Some(rep) = self.reporter.take() else {
            return;
        };
        let file_sym = self.env().symbols.file(file);

        self.outgoing = self.outgoing.max(rep.stack_bytes);

        // Arguments from r11 and rax that go to the stack first, then the registers (none of
        // which is r10, r11 or rax), then the rest of the stack through r11.
        for pass in 0..3 {
            for (k, loc) in rep.args.iter().enumerate() {
                let on_stack = matches!(loc, ArgLoc::Stack { .. });
                let order = match (on_stack, k) {
                    (true, 1 | 2) => 0,
                    (false, _) => 1,
                    _ => 2,
                };

                if order != pass {
                    continue;
                }

                let r = match (loc, k) {
                    (ArgLoc::Reg(r), _) => gpr(*r),
                    (_, 2) => Gpr::RAX,
                    _ => Gpr::R11,
                };

                debug_assert!(on_stack || ![Gpr::R10, Gpr::R11, Gpr::RAX].contains(&r));

                match k {
                    1 if r != Gpr::R11 => self.e.mov_rr(Size::B8, r, Gpr::R11),
                    2 if r != Gpr::RAX => self.e.mov_rr(Size::B8, r, Gpr::RAX),
                    1 | 2 => {}
                    0 => {
                        self.e.mov_rr(Size::B8, r, Gpr::R10);
                        self.e.shift_ri(Shift::Shr, Size::B8, r, 32);
                    }
                    // A 32-bit move clears the upper half.
                    4 => self.e.mov_rr(Size::B4, r, Gpr::R10),
                    5 => match file_sym {
                        Some(s) => self.e.lea_sym(r, s, 0),
                        None => self.e.alu_rr(Alu::Xor, Size::B4, r, r),
                    },
                    _ => self.e.mov_ri(Size::B8, r, 1),
                }

                if let ArgLoc::Stack {
                    offset,
                } = loc
                {
                    self.e
                        .mov_mr(Size::B8, &Mem::base(Gpr::RSP, *offset as i32 + 8), r);
                }
            }
        }

        self.e.jmp_sym(rep.sym, self.call_kind());
        self.reporter = Some(rep);
    }

    /// `[base]` for an address held in `r`.
    /// A load of `ty` into `dst` (zero-extending narrow integers), by `dst`'s class.
    fn load_into(&mut self, ty: Ty, dst: PReg, m: &Mem) {
        if dst.class() == RegClass::Float {
            if ty == Ty::F128 {
                // A binary128 piece: all 16 bytes of the register.
                self.e.movdqu_rm(xmm(dst), m);
            } else {
                self.e.fmov_rm(prec(ty), xmm(dst), m);
            }

            return;
        }

        match size_of(ty) {
            Size::B1 => self.e.movzx_rm(Size::B1, gpr(dst), m),
            Size::B2 => self.e.movzx_rm(Size::B2, gpr(dst), m),
            s => self.e.mov_rm(s, gpr(dst), m),
        }
    }

    /// A store of `ty`'s width from `src`.
    fn store_from(&mut self, ty: Ty, m: &Mem, src: PReg) {
        if src.class() == RegClass::Float {
            if ty == Ty::F128 {
                self.e.movdqu_mr(m, xmm(src));
            } else if ty.is_float() || matches!(ty, Ty::I32 | Ty::I64 | Ty::Ptr) {
                self.e.fmov_mr(prec(ty), m, xmm(src));
            } else {
                self.e.fbits_to_gpr(Prec::F32, Gpr::R11, xmm(src));
                self.e.mov_mr(size_of(ty), m, Gpr::R11);
            }

            return;
        }

        self.e.mov_mr(size_of(ty), m, gpr(src));
    }

    fn term_branch(
        &mut self,
        cx: &mut FuncCx<'_>,
        then: BlockId,
        other: BlockId,
        cond: Cond,
        next: Option<BlockId>,
    ) {
        if next == Some(then) {
            self.e.jcc(cond.negate(), cx.block_label(other));
        } else {
            self.e.jcc(cond, cx.block_label(then));

            if next != Some(other) {
                self.e.jmp(cx.block_label(other));
            }
        }
    }

    /// A switch over `cases` (sorted by value) by binary search: up to four cases are a chain of
    /// compares.
    fn switch(
        &mut self,
        cx: &mut FuncCx<'_>,
        r: Gpr,
        size: Size,
        cases: &[(u64, BlockId)],
        default: Label,
    ) {
        if cases.len() <= 4 {
            for &(value, block) in cases {
                self.cmp_imm(size, r, value);
                self.e.jcc(Cond::E, cx.block_label(block));
            }

            self.e.jmp(default);

            return;
        }

        let mid = cases.len() / 2;
        let (value, block) = cases[mid];
        let upper = self.e.label();

        self.cmp_imm(size, r, value);
        self.e.jcc(Cond::E, cx.block_label(block));
        self.e.jcc(Cond::A, upper);
        self.switch(cx, r, size, &cases[..mid], default);
        self.e.bind(upper);
        self.switch(cx, r, size, &cases[mid + 1..], default);
    }

    /// `cmp r, value` at `size`, through `r11` when the value has no immediate.
    pub(super) fn cmp_imm(&mut self, size: Size, r: Gpr, value: u64) {
        if let Some(imm) = imm_at(size, value) {
            self.e.alu_ri(Alu::Cmp, size, r, imm);
        } else {
            self.e.mov_ri(Size::B8, Gpr::R11, value as i64);
            self.e.alu_rr(Alu::Cmp, size, r, Gpr::R11);
        }
    }
}

impl<E: Emit> Moves for X64Lower<'_, E> {
    fn mov(&mut self, ty: Ty, dst: PReg, src: PReg) {
        match (dst.class(), src.class()) {
            (RegClass::Float, RegClass::Float) => self.e.fmov_rr(Prec::F64, xmm(dst), xmm(src)),
            (RegClass::Int, RegClass::Int) => self.e.mov_rr(Size::B8, gpr(dst), gpr(src)),
            (RegClass::Int, RegClass::Float) => self.e.fbits_to_gpr(prec(ty), gpr(dst), xmm(src)),
            (RegClass::Float, RegClass::Int) => {
                self.e.fbits_from_gpr(prec(ty), xmm(dst), gpr(src));
            }
        }
    }

    fn load_const(&mut self, ty: Ty, dst: PReg, bits: u64) {
        if dst.class() == RegClass::Float {
            if bits == 0 {
                self.e.fxor(Prec::F64, xmm(dst), xmm(dst));
            } else {
                self.e.mov_ri(Size::B8, Gpr::R11, bits as i64);
                self.e.fbits_from_gpr(prec(ty), xmm(dst), Gpr::R11);
            }
        } else {
            self.e.mov_ri(Size::B8, gpr(dst), mask(ty, bits) as i64);
        }
    }

    fn load_frame(&mut self, ty: Ty, dst: PReg, disp: i32) {
        self.load_into(ty, dst, &Mem::base(Gpr::RBP, disp));
    }

    fn store_frame(&mut self, ty: Ty, disp: i32, src: PReg) {
        let m = Mem::base(Gpr::RBP, disp);

        if ty == Ty::F128 {
            // An incoming binary128 piece: all 16 bytes of its `xmm` register.
            self.e.movdqu_mr(&m, xmm(src));
        } else if src.class() == RegClass::Float {
            self.e.fmov_mr(prec(ty), &m, xmm(src));
        } else {
            self.e.mov_mr(Size::B8, &m, gpr(src));
        }
    }

    fn lea(&mut self, dst: PReg, addr: &Addr) {
        self.e.lea(gpr(dst), &mem(addr));
    }
}

impl<E: Emit> TargetLower for X64Lower<'_, E> {
    fn reg_info(&self) -> &'static RegInfo {
        self.regs
    }

    #[inline]
    fn refuses(func: &Func, inst: &Inst, target: Target) -> Option<Refusal> {
        super::refuse::inst(func, inst, target)
    }

    fn refuses_term(_func: &Func, _term: &Term, _target: Target) -> Option<Refusal> {
        None
    }

    fn refuses_func(func: &Func, target: Target) -> Option<Refusal> {
        super::refuse::func(func, target)
    }

    fn code(&mut self) -> &mut dyn Code {
        &mut self.e
    }

    fn begin(&mut self, cx: &mut FuncCx<'_>) {
        let func = cx.func();

        self.outgoing = 0;
        self.epilogues.clear();
        self.stubs.clear();
        self.line = 0;
        self.marks = 0;
        self.file = func.source_file;
        self.avx2 =
            FeatureSet::declared(Arch::X86_64, func.target_features.as_deref()).has(Feature::Avx2);
        self.consts.clear();
        self.consts.resize(func.vals.len(), None);

        for block in &func.blocks {
            for inst in &block.insts {
                if let Inst::IConst {
                    dst,
                    ty,
                    value,
                } = inst
                {
                    self.consts[dst.0 as usize] = Some(mask(*ty, *value));
                }
            }
        }

        self.nulls.renew(cx);

        self.e.push(Gpr::RBP);
        self.e.mov_rr(Size::B8, Gpr::RBP, Gpr::RSP);
        self.frame_token = self.e.sub_rsp_patchable();
        self.probe = None;

        if self.windows {
            let (probe, back) = (self.e.label(), self.e.label());

            self.e.jmp(probe);
            self.e.bind(back);
            self.probe = Some((probe, back));
        }
    }

    fn enter_block(&mut self, _cx: &mut FuncCx<'_>, block: BlockId) {
        self.nulls.enter_block(block);
    }

    fn out_of_line(&mut self, cx: &mut FuncCx<'_>) {
        self.emit_stubs(cx);
    }

    fn loc(&mut self, inst: &Inst) {
        if let Inst::Loc {
            line,
            file,
            ..
        } = inst
        {
            self.line = *line;
            self.file = *file;
            self.marks += 1;
        }
    }

    fn inst(&mut self, cx: &mut FuncCx<'_>, inst: &Inst) {
        self.lower_inst(cx, inst);
    }

    fn asm(&mut self, cx: &mut FuncCx<'_>, asm: &jaic::ir::asm::AsmInst) {
        self.asm_block(cx, asm);
    }

    fn intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        self.lower_intrinsic(cx, inst);
    }

    fn llvm_intrinsic(&mut self, cx: &mut FuncCx<'_>, op: LlvmIntrinsic, call: &CallInst) {
        self.lower_llvm(cx, op, call);
    }

    fn term(&mut self, cx: &mut FuncCx<'_>, term: &Term, next: Option<BlockId>) {
        match term {
            Term::Jump(b) => {
                if next != Some(*b) {
                    self.e.jmp(cx.block_label(*b));
                }
            }
            Term::Branch {
                cond,
                then_block,
                else_block,
            } => {
                // An integer compare whose only use this is: compare and jump.
                if let Some(&Inst::Cmp {
                    op,
                    ty,
                    a,
                    b,
                    ..
                }) = cx.lazy_def(*cond)
                    && let Compare::Int(cond) = select::compare(op)
                {
                    self.int_compare(cx, ty, a, b);
                    self.term_branch(cx, *then_block, *else_block, cond, next);

                    return;
                }

                let size = size_of(cx.ty(*cond));
                let c = self.int_use(cx, *cond);

                self.e.test_rr(size, c, c);
                self.term_branch(cx, *then_block, *else_block, Cond::Ne, next);
            }
            Term::Switch {
                value,
                ty,
                cases,
                default,
            } => {
                let r = self.int_use(cx, *value);
                let mut sorted: Vec<(u64, BlockId)> =
                    cases.iter().map(|&(v, b)| (mask(*ty, v), b)).collect();

                sorted.sort_by_key(|c| c.0);
                sorted.dedup_by_key(|c| c.0);

                let default = cx.block_label(*default);

                self.switch(cx, r, size_of(*ty), &sorted, default);
            }
            Term::Unreachable => self.e.ud2(),
            Term::Ret(values) => self.ret(cx, values),
        }
    }

    fn store_stack_arg(&mut self, ty: Ty, sp_offset: u32, src: PReg) {
        self.store_from(ty, &Mem::base(Gpr::RSP, sp_offset as i32), src);
    }

    fn zero_extend(&mut self, ty: Ty, r: PReg) {
        self.ext(ty, gpr(r));
    }

    fn extend_c(&mut self, ty: Ty, signed: bool, r: PReg) {
        let from = match ty {
            Ty::I8 => Size::B1,
            Ty::I16 => Size::B2,
            _ => return,
        };

        if signed {
            self.e.movsx_rr(from, Size::B4, gpr(r), gpr(r));
        } else {
            self.e.movzx_rr(from, gpr(r), gpr(r));
        }
    }

    fn load_param(&mut self, ty: Ty, dst: PReg, offset: u32) {
        self.load_into(ty, dst, &Mem::base(Gpr::RBP, 16 + offset as i32));
    }

    fn load_stack_result(&mut self, ty: Ty, dst: PReg, sp_offset: u32) {
        self.load_into(ty, dst, &Mem::base(Gpr::RSP, sp_offset as i32));
    }

    fn copy_bytes(&mut self, _cx: &mut FuncCx<'_>, dst: &Addr, src: &Addr, size: u64) {
        self.copy_mem(&mem(dst), &mem(src), size);
    }

    fn load_piece(&mut self, piece: PieceTy, dst: PReg, addr: &Addr) {
        self.load_into(piece_ty(piece), dst, &mem(addr));
    }

    fn store_piece(&mut self, piece: PieceTy, addr: &Addr, src: PReg) {
        self.store_from(piece_ty(piece), &mem(addr), src);
    }

    fn copy_source(&self) -> Option<PReg> {
        Some(self.regs.scratch[0])
    }

    fn load_x87(&mut self, addr: &Addr) {
        self.e.fld_m80(&mem(addr));
    }

    fn store_x87(&mut self, addr: &Addr) {
        self.e.fstp_m80(&mem(addr));
    }

    fn move_bits(&mut self, ty: Ty, dst: PReg, src: PReg) {
        self.e.fbits_to_gpr(prec(ty), gpr(dst), xmm(src));
    }

    fn piece_source(&self) -> Option<PReg> {
        Some(self.regs.scratch[0])
    }

    fn load_bytes(&mut self, dst: PReg, addr: &Addr, bytes: u32) {
        let m = mem(addr);

        let d = gpr(dst);

        if m.base == Base::Reg(Gpr::R11) || m.index.is_some_and(|i| i.0 == Gpr::R11) {
            self.load_bytes_without_r11(d, &m, bytes);

            return;
        }

        match bytes {
            1 => self.e.movzx_rm(Size::B1, d, &m),
            2 => self.e.movzx_rm(Size::B2, d, &m),
            4 => self.e.mov_rm(Size::B4, d, &m),
            8 => self.e.mov_rm(Size::B8, d, &m),
            3 => {
                self.e.movzx_rm(Size::B1, Gpr::R11, &plus(&m, 2));
                self.e.shift_ri(Shift::Shl, Size::B4, Gpr::R11, 16);
                self.e.movzx_rm(Size::B2, d, &m);
                self.e.alu_rr(Alu::Or, Size::B4, d, Gpr::R11);
            }
            _ => {
                // 5, 6 or 7: the bytes past the first four, then the first four.
                if bytes == 6 {
                    self.e.movzx_rm(Size::B2, Gpr::R11, &plus(&m, 4));
                } else {
                    self.e
                        .movzx_rm(Size::B1, Gpr::R11, &plus(&m, bytes as i32 - 1));

                    if bytes == 7 {
                        self.e.shift_ri(Shift::Shl, Size::B4, Gpr::R11, 16);
                        self.e.alu_rm(Alu::Or, Size::B2, Gpr::R11, &plus(&m, 4));
                    }
                }

                self.e.shift_ri(Shift::Shl, Size::B8, Gpr::R11, 32);
                self.e.mov_rm(Size::B4, d, &m);
                self.e.alu_rr(Alu::Or, Size::B8, d, Gpr::R11);
            }
        }
    }

    fn store_bytes(&mut self, addr: &Addr, src: PReg, bytes: u32) {
        let m = mem(addr);

        let s = gpr(src);

        match bytes {
            1 => self.e.mov_mr(Size::B1, &m, s),
            2 => self.e.mov_mr(Size::B2, &m, s),
            4 => self.e.mov_mr(Size::B4, &m, s),
            8 => self.e.mov_mr(Size::B8, &m, s),
            3 => {
                self.e.mov_mr(Size::B2, &m, s);
                self.e.shift_ri(Shift::Shr, Size::B4, s, 16);
                self.e.mov_mr(Size::B1, &plus(&m, 2), s);
            }
            _ => {
                self.e.mov_mr(Size::B4, &m, s);
                self.e.shift_ri(Shift::Shr, Size::B8, s, 32);

                if bytes == 5 {
                    self.e.mov_mr(Size::B1, &plus(&m, 4), s);
                } else {
                    self.e.mov_mr(Size::B2, &plus(&m, 4), s);

                    if bytes == 7 {
                        self.e.shift_ri(Shift::Shr, Size::B4, s, 16);
                        self.e.mov_mr(Size::B1, &plus(&m, 6), s);
                    }
                }
            }
        }
    }

    fn call(&mut self, target: CallTarget, plan: &CallPlan) {
        self.outgoing = self.outgoing.max(plan.stack_bytes);

        if let Some(n) = plan.vector_count_in_al {
            if matches!(target, CallTarget::Reg(r) if gpr(r) == Gpr::RAX) {
                self.e.mov_rr(Size::B8, Gpr::R11, Gpr::RAX);
            }

            self.e.mov_ri(Size::B4, Gpr::RAX, i64::from(n));
        }

        match target {
            CallTarget::Sym(sym, SymAccess::Direct) => self.e.call_sym(sym, self.call_kind()),
            CallTarget::Sym(sym, SymAccess::Got) => {
                self.e.mov_got(Gpr::R11, sym);
                self.e.call_r(Gpr::R11);
            }
            CallTarget::Sym(sym, SymAccess::DllImport) => self.e.call_m(&Mem::rip(sym, 0)),
            // `al` was just written: a pointer in `rax` moved to `r11` before that.
            CallTarget::Reg(r) if gpr(r) == Gpr::RAX && plan.vector_count_in_al.is_some() => {
                self.e.call_r(Gpr::R11);
            }
            CallTarget::Reg(r) => self.e.call_r(gpr(r)),
        }
    }

    fn end(&mut self, cx: &mut FuncCx<'_>, frame: &FrameLayout) -> FrameDesc {
        let size = frame.size + self.outgoing.next_multiple_of(16);

        // Each page of a Windows frame is touched in order, from the top, before any use.
        if let Some((probe, back)) = self.probe {
            self.e.bind(probe);

            if size >= 4096 {
                for below in (4096..size).step_by(4096).chain([size]) {
                    self.e
                        .mov_rm(Size::B8, Gpr::R11, &Mem::base(Gpr::RBP, -(below as i32)));
                }
            }

            self.e.jmp(back);
        }

        self.e.patch_frame(self.frame_token, size);
        FrameDesc {
            func: cx.sym(),
            code_len: self.e.pos(),
            after_push: 1,
            after_set_fp: 4,
            prologue_len: 11,
            frame_size: size,
            saved: Vec::new(),
            frameless: false,
            epilogues: std::mem::take(&mut self.epilogues),
        }
    }
}

impl<E: Emit> X64Lower<'_, E> {
    fn lower_inst(&mut self, cx: &mut FuncCx<'_>, inst: &Inst) {
        match inst {
            Inst::IConst {
                dst,
                ty,
                value,
            } => {
                let d = cx.def_reg(self, *dst);
                let v = mask(*ty, *value);

                if d.class() == RegClass::Float {
                    self.load_const(*ty, d, v);
                } else if v == 0 {
                    self.e.alu_rr(Alu::Xor, Size::B4, gpr(d), gpr(d));
                } else {
                    self.e.mov_ri(Size::B8, gpr(d), v as i64);
                }
            }
            Inst::FConst {
                dst,
                ty,
                value,
            } => {
                let d = cx.def_reg(self, *dst);
                let bits = if *ty == Ty::F32 {
                    u64::from((value.0 as f32).to_bits())
                } else {
                    value.0.to_bits()
                };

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
            } => self.un(cx, *dst, *op, *ty, *a),
            Inst::Cmp {
                dst,
                op,
                ty,
                a,
                b,
            } => {
                // A lazy integer compare is emitted by its `Branch`, which jumps on the flags.
                let branches = matches!(select::compare(*op), Compare::Int(_)) && cx.is_lazy(*dst);

                if !branches {
                    self.cmp(cx, *dst, *op, *ty, *a, *b);
                }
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
                let d = gpr(cx.def_reg(self, *dst));
                let addr = cx.slot(*slot);
                let align = cx.func().slots[slot.0 as usize].align;

                if align > 16 {
                    self.e.lea(d, &plus(&mem(&addr), align as i32 - 1));
                    self.e.alu_ri(Alu::And, Size::B8, d, -(align as i32));
                } else {
                    self.e.lea(d, &mem(&addr));
                }
            }
            Inst::GlobalAddr {
                dst,
                global,
            } => {
                let sym = self.env().symbols.global(*global);

                self.symbol_address(cx, *dst, sym);
            }
            Inst::FuncAddr {
                dst,
                func,
            } => {
                let sym = self.env().symbols.func(*func);

                self.symbol_address(cx, *dst, sym);
            }
            Inst::ForeignAddr {
                dst,
                foreign,
            } => {
                let (sym, access) = self.env().symbols.foreign(*foreign);
                let d = gpr(cx.def_reg(self, *dst));

                match access {
                    // The pointer `__imp_name` holds the address.
                    SymAccess::DllImport => self.e.mov_rm(Size::B8, d, &Mem::rip(sym, 0)),
                    // COFF has no GOT: a procedure's address is its import thunk's, a variable's
                    // its own, through a `REL32`.
                    _ if self.env().target.os == jaic::target::TargetOs::Windows => {
                        self.e.lea_sym(d, sym, 0);
                    }
                    // Through the GOT whatever the access: the symbol may be in a shared library.
                    _ => self.e.mov_got(d, sym),
                }
            }
            Inst::Load {
                dst,
                ty,
                addr,
            } => {
                let m = self.access(cx, *addr, jaic::ir::NULL_READ);
                let d = cx.def_reg(self, *dst);

                self.load_into(*ty, d, &m);
                self.nulls.load(*dst, *ty, *addr);
            }
            Inst::Store {
                ty,
                addr,
                value,
            } => {
                let m = self.access(cx, *addr, jaic::ir::NULL_WRITE);

                match self.konst(*value).and_then(|c| imm_at(size_of(*ty), c)) {
                    Some(imm) if !ty.is_float() && !cx.ty(*value).is_float() => {
                        self.e.mov_mi(size_of(*ty), &m, imm);
                    }
                    _ => {
                        let v = cx.use_reg(self, *value);

                        self.store_from(*ty, &m, v);
                    }
                }

                self.nulls.store(*ty, *addr, *value);
            }
            Inst::PtrAdd {
                dst,
                base,
                offset,
                ..
            } => {
                let oty = cx.ty(*offset);
                let folded = self
                    .konst(*offset)
                    .and_then(|c| i32::try_from(sext(oty, c)).ok());

                if let Some(imm) = folded {
                    let d = gpr(cx.def_reuse(self, *dst, *base));

                    if imm != 0 {
                        self.e.alu_ri(Alu::Add, Size::B8, d, imm);
                    }
                } else {
                    let o = self.int_use(cx, *offset);
                    let d = gpr(cx.def_reuse(self, *dst, *base));

                    if matches!(oty, Ty::I8 | Ty::I16 | Ty::I32) {
                        self.e.movsx_rr(size_of(oty), Size::B8, Gpr::R11, o);
                        self.e.alu_rr(Alu::Add, Size::B8, d, Gpr::R11);
                    } else {
                        self.e.alu_rr(Alu::Add, Size::B8, d, o);
                    }
                }
            }
            Inst::Copy {
                dst,
                src,
                size,
            } => {
                // A large one is a call, which places its operands itself.
                if *size > UNROLL {
                    self.bulk_call(cx, *dst, Some(*src), *size);
                } else {
                    let d = self.int_use(cx, *dst);
                    let s = self.int_use(cx, *src);

                    if *size > 0 {
                        self.null_check(cx, *dst, d, jaic::ir::NULL_COPY);
                        self.null_check(cx, *src, s, jaic::ir::NULL_COPY);
                    }

                    self.copy_mem(&Self::at(d), &Self::at(s), *size);
                }
            }
            Inst::Vector {
                spec,
                dst,
                a,
                b,
            } => self.vector(cx, *spec, *dst, *a, *b),
            Inst::Zero {
                dst,
                size,
            } => {
                if *size > UNROLL {
                    self.bulk_call(cx, *dst, None, *size);
                } else {
                    let d = self.int_use(cx, *dst);

                    if *size > 0 {
                        self.null_check(cx, *dst, d, jaic::ir::NULL_FILL);
                    }

                    self.zero_mem(&Self::at(d), *size);
                }
            }
            other => unreachable!(
                "`lower_func` lowers {} itself",
                crate::check::inst_name(other)
            ),
        }
    }
}

/// Any displacement: x86-64 takes 32 bits, which is what an `Addr` holds.
struct AnyDisp;

impl crate::func::cx::Fits for AnyDisp {
    fn imm(&self, _: i64) -> bool {
        false
    }

    fn disp(&self, disp: i64) -> bool {
        i32::try_from(disp).is_ok()
    }

    fn index(&self) -> bool {
        false
    }
}
