//! Failed checks on arm64: null pointers, bounds, division by zero, `CheckFailed`.
//!
//! As on x86-64, a check is a compare and a branch not taken; the failing side is a stub after
//! the function body that calls `Program::check_failed(reason, a, b, fatal, line, file)` (when
//! the program has that reporter) and stops at `brk #1`. Null checks follow `ir::NullChecks`,
//! which says which accesses need one.
use jaic::ir::{CheckReason, Inst, Val};
use jaic_asm::Label;
use jaic_asm::a64::{AddSubOp, Cond, Emit, Gpr, Mem, ShiftOp, Size};
use jaic_object::SymId;

use super::lower::{A64Lower, S0, S1};
use crate::abi::{ArgLoc, ArgPlan};
use crate::func::cx::FuncCx;
use crate::func::lower::Env;

/// Addresses below this are never mapped: an access there is a null-pointer access.
const FIRST_PAGE: u64 = 4096;

/// An operand of a failed-check report.
#[derive(Clone, Copy, Debug)]
pub(super) enum Opnd {
    Reg(Gpr),
    Imm(u64),
    /// A register plus a displacement below a page, added when the stub reports.
    RegPlus(Gpr, u16),
}

/// Out-of-line code: a failed check that reports and stops.
#[derive(Clone, Copy, Debug)]
struct Stub {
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

/// The check state of one function, and the program's reporter.
pub(super) struct Checks {
    nulls: crate::func::nulls::Nulls,
    /// The source position of the last `Inst::Loc`.
    line: u32,
    file: u32,
    /// How many `Inst::Loc` markers of the function have been met.
    marks: u32,
    stubs: Vec<Stub>,
    reporter: Option<Reporter>,
    /// Per value: the integer constant it is (a check's reason and fatality are constants).
    consts: Vec<Option<u64>>,
}

impl Checks {
    /// The reporter of `env`'s program, when it has one of six scalar parameters.
    pub(super) fn new(env: &Env<'_>) -> Checks {
        let reporter = env.program.check_failed.and_then(|id| {
            let sig = env.program.func_sig(id)?;
            let plan = env.plan(sig);
            let args = plan
                .args
                .iter()
                .map(|a| match a {
                    ArgPlan::Scalar {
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

        Checks {
            nulls: crate::func::nulls::Nulls::default(),
            line: 0,
            file: 0,
            marks: 0,
            stubs: Vec::new(),
            reporter,
            consts: Vec::new(),
        }
    }

    /// Starts `func`.
    pub(super) fn begin(&mut self, cx: &FuncCx<'_>) {
        let func = cx.func();

        self.nulls.renew(cx);

        self.stubs.clear();
        self.line = 0;
        self.file = 0;
        self.marks = 0;
        self.consts.clear();
        self.consts.resize(func.vals.len(), None);

        for block in &func.blocks {
            for inst in &block.insts {
                if let Inst::IConst {
                    dst,
                    value,
                    ..
                } = inst
                {
                    self.consts[dst.0 as usize] = Some(*value);
                }
            }
        }
    }

    /// A new block (in a debug build, the reference null-check analysis is told).
    pub(super) fn enter_block(&mut self, block: jaic::ir::BlockId) {
        self.nulls.enter_block(block);
    }

    /// A load of `dst` from `addr`, or a store to it (in a debug build, the reference null-check
    /// analysis is told).
    pub(super) fn note_load(&mut self, dst: Val, ty: jaic::ir::Ty, addr: Val) {
        self.nulls.load(dst, ty, addr);
    }

    pub(super) fn note_store(&mut self, ty: jaic::ir::Ty, addr: Val, value: Val) {
        self.nulls.store(ty, addr, value);
    }

    /// An `Inst::Loc`: where later checks say they are.
    pub(super) fn loc(&mut self, inst: &Inst) {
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

    /// The constant `v` is; `check::scan` lets only constant reasons and fatalities through.
    pub(super) fn constant(&self, v: Val) -> Option<u64> {
        self.consts.get(v.0 as usize).copied().flatten()
    }

    /// The line and file later checks report.
    pub(super) fn position(&self) -> (u32, u32) {
        (self.line, self.file)
    }

    /// Whether the program reports failed checks.
    pub(super) fn reports(&self) -> bool {
        self.reporter.is_some()
    }
}

/// The register a check stub leaves its reason and line in for the reporting tail.
const PACKED: Gpr = Gpr(10);

impl<E: Emit> A64Lower<'_, E> {
    /// A new out-of-line report of `reason` at the current line; its label.
    pub(super) fn stub(&mut self, reason: u64, a: Opnd, b: Opnd) -> Label {
        let label = self.e.label();
        let (line, file) = (self.checks.line, self.checks.file);

        self.checks.stubs.push(Stub {
            label,
            reason,
            a,
            b,
            line,
            file,
            mark: self.checks.marks.checked_sub(1),
        });
        label
    }

    /// Branches to a report of `reason` when `cond` holds.
    pub(super) fn check(&mut self, cond: Cond, reason: CheckReason, a: Opnd, b: Opnd) {
        let label = self.stub(reason as u64, a, b);

        self.bcond(cond, label);
    }

    /// Checks that the address in `r` (the value `addr`) is not in the first page, when the
    /// null-check state says it must be checked.
    pub(super) fn null_check(&mut self, cx: &FuncCx<'_>, addr: Val, r: Gpr, kind: u64) {
        let needed = self.checks.nulls.needed(cx, addr);

        if needed {
            self.cmp_const(Size::X, r, FIRST_PAGE);
            self.check(
                Cond::Lo,
                CheckReason::NullPointer,
                Opnd::Imm(kind),
                Opnd::Reg(r),
            );
        }
    }

    /// A null check of the address `addr`, which `a` reaches: a register, or a register with the
    /// displacement or index of a member folded in (`p.b`), whose effective address is checked
    /// in `S1`, the address a report gives. A frame or symbol base is never null.
    pub(super) fn null_check_addr(
        &mut self,
        cx: &FuncCx<'_>,
        addr: Val,
        a: &crate::func::cx::Addr,
        kind: u64,
    ) {
        let crate::func::cx::AddrBase::Reg(r) = a.base else {
            return;
        };

        if a.index.is_none() && a.disp == 0 {
            self.null_check(cx, addr, Gpr(r.hw()), kind);
            return;
        }

        if !self.checks.nulls.needed(cx, addr) {
            return;
        }

        // A member a small way past the base: the address is in the first page exactly when the
        // base is below the page less the displacement, and the stub adds the two to report it.
        if a.index.is_none()
            && let Ok(disp) = u16::try_from(a.disp)
            && u64::from(disp) < FIRST_PAGE
        {
            let base = Gpr(r.hw());

            self.cmp_const(Size::X, base, FIRST_PAGE - u64::from(disp));
            self.check(
                Cond::Lo,
                CheckReason::NullPointer,
                Opnd::Imm(kind),
                Opnd::RegPlus(base, disp),
            );

            return;
        }

        // `S1` is the stub's second operand, moved after its first, and nothing else needs it
        // until the access.
        self.add_const(S1, Gpr(r.hw()), i64::from(a.disp));

        if let Some((index, shift)) = a.index {
            self.e
                .add_sub_rr_lsl(AddSubOp::Add, Size::X, S1, S1, Gpr(index.hw()), shift);
        }

        self.cmp_const(Size::X, S1, FIRST_PAGE);
        self.check(
            Cond::Lo,
            CheckReason::NullPointer,
            Opnd::Imm(kind),
            Opnd::Reg(S1),
        );
    }

    /// Calls the reporter with `a` in `S0` and `b` in `S1` already, and the other arguments as
    /// given; every caller-saved register may be destroyed. Nothing without a reporter.
    pub(super) fn report(&mut self, reason: u64, fatal: bool, line: u32, file: u32) {
        let Some(rep) = self.checks.reporter.take() else {
            return;
        };
        let file_sym = self.env().symbols.file(file);

        self.note_outgoing(rep.stack_bytes);

        // `a` and `b` first: they are in the scratch registers, which nothing else here uses.
        for (k, loc) in rep.args.iter().enumerate().rev() {
            let r = match loc {
                ArgLoc::Reg(r) => Gpr(r.hw()),
                ArgLoc::Stack {
                    ..
                } => Gpr(9),
            };

            match k {
                1 => self.e.mov_rr(Size::X, r, S0),
                2 => self.e.mov_rr(Size::X, r, S1),
                5 => match file_sym {
                    Some(s) => self.e.adrp_add_sym(r, s, 0),
                    None => self.e.mov_imm(Size::X, r, 0),
                },
                _ => {
                    let value = match k {
                        0 => reason,
                        3 => u64::from(fatal),
                        _ => u64::from(line),
                    };

                    self.e.mov_imm(Size::X, r, value);
                }
            }

            if let ArgLoc::Stack {
                offset,
            } = loc
            {
                self.e.store(
                    jaic_asm::a64::Width::B8,
                    r,
                    &Mem::offset(Gpr::SP, *offset as i32),
                );
            }
        }

        self.e.bl_sym(rep.sym);
        self.checks.reporter = Some(rep);
    }

    /// The tail of the check stubs of `file`: calls the reporter, fatally, with `a` in `S0`, `b`
    /// in `S1` and the reason and line packed in x10 (`reason << 32 | line`).
    fn report_packed(&mut self, file: u32) {
        let Some(rep) = self.checks.reporter.take() else {
            return;
        };
        let file_sym = self.env().symbols.file(file);

        self.note_outgoing(rep.stack_bytes);

        // The sources (S0, S1, x10) are no argument registers, and x9 carries what goes to the
        // stack: any order works.
        for (k, loc) in rep.args.iter().enumerate() {
            let r = match loc {
                ArgLoc::Reg(r) => Gpr(r.hw()),
                ArgLoc::Stack {
                    ..
                } => Gpr(9),
            };

            match k {
                1 => self.e.mov_rr(Size::X, r, S0),
                2 => self.e.mov_rr(Size::X, r, S1),
                0 => self.e.shift_ri(ShiftOp::Lsr, Size::X, r, PACKED, 32),
                // A 32-bit move clears the upper half.
                4 => self.e.mov_rr(Size::W, r, PACKED),
                5 => match file_sym {
                    Some(s) => self.e.adrp_add_sym(r, s, 0),
                    None => self.e.mov_imm(Size::X, r, 0),
                },
                _ => self.e.mov_imm(Size::X, r, 1),
            }

            if let ArgLoc::Stack {
                offset,
            } = loc
            {
                self.e.store(
                    jaic_asm::a64::Width::B8,
                    r,
                    &Mem::offset(Gpr::SP, *offset as i32),
                );
            }
        }

        self.e.b_sym(rep.sym);
        self.checks.reporter = Some(rep);
    }

    /// The stubs, after the body.
    pub(super) fn emit_stubs(&mut self, cx: &mut FuncCx<'_>) {
        let mut stubs = std::mem::take(&mut self.checks.stubs);
        // One reporting tail per source file of the function's checks (nearly always one).
        let mut tails: Vec<(u32, Label)> = Vec::new();

        // The latest check first: the scopes that are still open where the body ends are those of
        // the latest checks, and each then stays one range of code.
        for stub in stubs.iter().rev() {
            self.e.bind(stub.label);

            if let Some(n) = stub.mark {
                cx.mark_line_again(self.e.pos(), n);
            }

            if self.checks.reporter.is_none() {
                self.e.brk(1);
                continue;
            }

            for (o, to) in [(stub.a, S0), (stub.b, S1)] {
                match o {
                    Opnd::Reg(r) => self.e.mov_rr(Size::X, to, r),
                    Opnd::Imm(v) => self.e.mov_imm(Size::X, to, v),
                    Opnd::RegPlus(r, disp) => {
                        self.e
                            .add_sub_ri(AddSubOp::Add, Size::X, to, r, disp, false);
                    }
                }
            }

            // The reason and the line, for the tail to unpack.
            self.e
                .mov_imm(Size::X, PACKED, (stub.reason << 32) | u64::from(stub.line));

            let tail = if let Some(&(_, l)) = tails.iter().find(|t| t.0 == stub.file) {
                l
            } else {
                let l = self.e.label();

                tails.push((stub.file, l));
                l
            };

            // A call, so that the reporter returns into this stub: a debugger stopped under
            // it reads the check's line. The tail leaves the link register as it is.
            self.e.bl(tail);
        }

        for (file, label) in tails {
            self.e.bind(label);
            self.report_packed(file);
        }

        stubs.clear();
        self.checks.stubs = stubs;
    }

    /// A report of division by zero when `divisor` (64 bits) is 0: `cbz`, over a `b` when
    /// the function may be larger than `cbz` reaches.
    pub(super) fn check_divisor(&mut self, divisor: Gpr) {
        let label = self.stub(CheckReason::DivideByZero as u64, Opnd::Imm(0), Opnd::Imm(0));

        if self.far {
            let skip = self.e.label();

            self.e.cbnz(Size::X, divisor, skip);
            self.e.b(label);
            self.e.bind(skip);
        } else {
            self.e.cbz(Size::X, divisor, label);
        }
    }
}
