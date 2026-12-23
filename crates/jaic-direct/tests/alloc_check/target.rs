//! Ours: the made-up target: drives `FuncCx` and records what it asks for.
use super::*;

/// The symbol a `GlobalAddr` or `FuncAddr` resolves to in these tests.
pub fn sym_of(inst: &Inst) -> Option<SymId> {
    match inst {
        Inst::GlobalAddr {
            global, ..
        } => Some(SymId(100 + global.0)),
        Inst::FuncAddr {
            func, ..
        } => Some(SymId(200 + func.0)),
        _ => None,
    }
}

/// How the made-up target lowers.
#[derive(Clone, Copy)]
pub struct Style {
    pub k: usize,
    /// Displacements beyond 255 do not fit (needs `k >= 4`).
    pub tight: bool,
    /// The target ignores `is_lazy` and emits every definition.
    pub careless: bool,
}

pub(crate) fn op(
    rec: &mut Record,
    uses: Vec<(Val, Operand)>,
    kills: RegSet,
    defs: Vec<(Val, PReg)>,
) {
    rec.evs.push(Ev::Op {
        uses,
        kills,
        defs,
    });
}

pub(crate) fn src(s: Src) -> Operand {
    match s {
        Src::Reg(r) => Operand::Reg(r),
        Src::Imm(i) => Operand::Imm(i),
    }
}

pub(crate) fn lower_inst<'f, A: Allocator<'f>>(
    cx: &mut FuncCx<'f, A>,
    rec: &mut Record,
    inst: &Inst,
    style: Style,
) {
    let fits = MockFits {
        tight: style.tight,
    };
    let mut defined = None;

    inst_def(inst, &mut |v| defined = Some(v));

    if let Some(d) = defined
        && cx.is_lazy(d)
        && !style.careless
    {
        rec.evs.push(Ev::Lazy(d));
        return;
    }

    match inst {
        Inst::IConst {
            dst, ..
        }
        | Inst::SlotAddr {
            dst, ..
        }
        | Inst::GlobalAddr {
            dst, ..
        }
        | Inst::FuncAddr {
            dst, ..
        } => {
            let d = cx.def_reg(rec, *dst);

            op(rec, vec![], RegSet::EMPTY, vec![(*dst, d)]);
        }
        Inst::Bin {
            dst,
            op: BinOp::Or,
            a,
            b,
            ..
        } => staged(cx, rec, *dst, *a, *b),
        Inst::Bin {
            dst,
            op: BinOp::SDiv,
            a,
            b,
            ..
        } => {
            cx.use_reg_in(rec, *a, R0);

            let rb = cx.use_reg(rec, *b);

            cx.clobber(rec, RegSet::of(&[R0, R1]));
            op(
                rec,
                vec![(*a, Operand::Reg(R0)), (*b, Operand::Reg(rb))],
                RegSet::of(&[R0, R1]),
                vec![],
            );
            cx.def_in(rec, *dst, R0);
            rec.evs.push(Ev::Def(*dst, R0));
        }
        Inst::Bin {
            dst,
            ty,
            a,
            b,
            ..
        }
        | Inst::Cmp {
            dst,
            ty,
            a,
            b,
            ..
        } => {
            let sb = if ty.is_float() {
                Src::Reg(cx.use_reg(rec, *b))
            } else {
                cx.use_src(rec, *b, &fits)
            };
            let d = cx.def_reuse(rec, *dst, *a);

            op(
                rec,
                vec![(*a, Operand::Reg(d)), (*b, src(sb))],
                RegSet::EMPTY,
                vec![(*dst, d)],
            );
        }
        Inst::Un {
            dst,
            op: UnOp::Not,
            a,
            ..
        } if style.k >= 3 => {
            // As x86-64's wide shifts: the fixed registers are destroyed first, then filled.
            cx.clobber(rec, RegSet::of(&[R0, R1]));
            cx.use_reg_in(rec, *a, R2);
            cx.copy_to(rec, *a, SCRATCH);
            op(
                rec,
                vec![(*a, Operand::Reg(R2)), (*a, Operand::Reg(SCRATCH))],
                RegSet::of(&[R0, R1, SCRATCH]),
                vec![],
            );
            cx.def_in(rec, *dst, R0);
            rec.evs.push(Ev::Def(*dst, R0));
        }
        Inst::Conv {
            dst,
            op: ConvOp::ZExt,
            src: s,
            ..
        } if style.k >= 3 => {
            // As an aggregate's piece register: taken with no IR value, written, read back.
            cx.take_reg(rec, R1);

            let rs = cx.use_reg(rec, *s);
            let d = cx.def_reg(rec, *dst);

            op(
                rec,
                vec![(*s, Operand::Reg(rs))],
                RegSet::of(&[R1]),
                vec![(*dst, d)],
            );
        }
        Inst::Un {
            dst,
            a,
            ..
        } => {
            let d = cx.def_reuse(rec, *dst, *a);
            let kills = if style.k >= 3 {
                RegSet::of(&[cx.temp(rec, RegClass::Int)])
            } else {
                RegSet::EMPTY
            };

            op(rec, vec![(*a, Operand::Reg(d))], kills, vec![(*dst, d)]);
        }
        Inst::Conv {
            dst,
            src: s,
            ..
        } => {
            let rs = cx.use_reg(rec, *s);
            let d = cx.def_reg(rec, *dst);

            op(
                rec,
                vec![(*s, Operand::Reg(rs))],
                RegSet::EMPTY,
                vec![(*dst, d)],
            );
        }
        Inst::Load {
            dst,
            addr,
            ..
        } => {
            let a = cx.use_addr(rec, *addr, &fits);
            let d = cx.def_reg(rec, *dst);

            op(
                rec,
                vec![(*addr, Operand::Addr(a))],
                RegSet::EMPTY,
                vec![(*dst, d)],
            );
        }
        Inst::Store {
            ty,
            addr,
            value,
        } => {
            let a = cx.use_addr(rec, *addr, &fits);
            let s = if ty.is_float() {
                Src::Reg(cx.use_reg(rec, *value))
            } else {
                cx.use_src(rec, *value, &fits)
            };

            op(
                rec,
                vec![(*addr, Operand::Addr(a)), (*value, src(s))],
                RegSet::EMPTY,
                vec![],
            );
        }
        Inst::PtrAdd {
            dst,
            base,
            offset,
            ..
        } => {
            let so = cx.use_src(rec, *offset, &fits);
            let d = cx.def_reuse(rec, *dst, *base);

            op(
                rec,
                vec![(*base, Operand::Reg(d)), (*offset, src(so))],
                RegSet::EMPTY,
                vec![(*dst, d)],
            );
        }
        Inst::Copy {
            dst,
            src: s,
            ..
        } => {
            let a = cx.use_addr(rec, *dst, &fits);
            let b = cx.use_addr(rec, *s, &fits);

            op(
                rec,
                vec![(*dst, Operand::Addr(a)), (*s, Operand::Addr(b))],
                RegSet::EMPTY,
                vec![],
            );
        }
        Inst::Call(call) => {
            let (mut ints, mut floats) = ([R0, R1].into_iter(), [F0, F1].into_iter());
            let mut uses = Vec::new();

            for &a in &call.args {
                let r = if cx.ty(a).is_float() {
                    floats.next()
                } else {
                    ints.next()
                }
                .expect("at most two arguments per class");

                cx.use_reg_in(rec, a, r);
                uses.push((a, Operand::Reg(r)));
            }

            let all = all_regs(style.k);

            cx.clobber(rec, all);
            op(rec, uses, all, vec![]);

            for &res in &call.results {
                let r = if cx.ty(res).is_float() {
                    F0
                } else {
                    R0
                };

                cx.def_in(rec, res, r);
                rec.evs.push(Ev::Def(res, r));
            }
        }
        Inst::Loc {
            ..
        } => {}
        other => panic!("the generator does not make {other:?}"),
    }
}

pub(crate) fn inst_def(inst: &Inst, f: &mut impl FnMut(Val)) {
    if !matches!(inst, Inst::Call(_)) {
        jaic::ir::inst_vals(inst, f, &mut |_| {});
    }
}

pub(crate) fn all_regs(k: usize) -> RegSet {
    RegSet::of(&INTS[..k]).union(RegSet::of(&FLOATS[..k]))
}

pub(crate) fn lower_term<'f, A: Allocator<'f>>(
    cx: &mut FuncCx<'f, A>,
    rec: &mut Record,
    term: &Term,
    style: Style,
) {
    let fits = MockFits {
        tight: style.tight,
    };

    match term {
        Term::Branch {
            cond, ..
        } => {
            if let Some(Inst::Cmp {
                a,
                b,
                ..
            }) = cx.lazy_def(*cond)
            {
                let ra = cx.use_reg(rec, *a);
                let sb = cx.use_src(rec, *b, &fits);

                op(
                    rec,
                    vec![(*a, Operand::Reg(ra)), (*b, src(sb))],
                    RegSet::EMPTY,
                    vec![],
                );
            } else {
                let r = cx.use_reg(rec, *cond);

                op(rec, vec![(*cond, Operand::Reg(r))], RegSet::EMPTY, vec![]);
            }
        }
        Term::Ret(values) => {
            let mut uses = Vec::new();

            for &v in values {
                let r = if cx.ty(v).is_float() {
                    F0
                } else {
                    R0
                };

                cx.use_reg_in(rec, v, r);
                uses.push((v, Operand::Reg(r)));
            }

            op(rec, uses, RegSet::EMPTY, vec![]);
        }
        _ => {}
    }
}

/// Lowers `func` with the allocator `A` and returns the record.
pub fn lower<'f, A: Allocator<'f>>(
    func: &'f Func,
    analysis: &'f mut Analysis,
    style: Style,
) -> Record {
    analysis.run_with(func, &sym_of);

    let order = analysis.order().to_vec();
    let mut cx: FuncCx<'f, A> = FuncCx::new(func, analysis, regs(style.k), SymId(0), Vec::new());
    let mut rec = Record::default();
    let (mut ints, mut floats) = ([R0, R1].into_iter(), [F0, F1].into_iter());

    rec.evs.push(Ev::Block(0));

    for (i, &ty) in func.sig.params.iter().enumerate() {
        let v = Val(i as u32);
        let r = if ty.is_float() {
            floats.next()
        } else {
            ints.next()
        }
        .expect("at most two parameters per class");

        cx.def_in(&mut rec, v, r);
        rec.evs.push(Ev::Def(v, r));
    }

    cx.end_inst(&mut rec);

    for (at, &b) in order.iter().enumerate() {
        let block = &func.blocks[b as usize];

        if at > 0 {
            rec.evs.push(Ev::Block(b));
        }

        for inst in &block.insts {
            lower_inst(&mut cx, &mut rec, inst, style);
            cx.end_inst(&mut rec);
        }

        lower_term(&mut cx, &mut rec, &block.term, style);
        cx.end_inst(&mut rec);
    }

    rec
}

/// As x86-64's 128-bit sequences: R0 and R1 are saved, both operands read through the scratch
/// register onto the stack before either register is written, the result left in the scratch
/// register, and R0 and R1 restored.
fn staged<'f, A: Allocator<'f>>(
    cx: &mut FuncCx<'f, A>,
    rec: &mut Record,
    dst: Val,
    a: Val,
    b: Val,
) {
    rec.evs.push(Ev::Push(R0));
    rec.evs.push(Ev::Push(R1));

    for v in [a, b] {
        cx.copy_to(rec, v, SCRATCH);
        rec.evs.push(Ev::Push(SCRATCH));
    }

    rec.evs.push(Ev::Pop(R1));
    rec.evs.push(Ev::Pop(R0));
    op(
        rec,
        vec![(a, Operand::Reg(R0)), (b, Operand::Reg(R1))],
        RegSet::EMPTY,
        vec![(dst, SCRATCH)],
    );
    rec.evs.push(Ev::Pop(R1));
    rec.evs.push(Ev::Pop(R0));

    let d = cx.def_reg(rec, dst);

    rec.evs.push(Ev::Mov(d, SCRATCH));
}
