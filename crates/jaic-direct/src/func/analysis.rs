//! One walk over a function: how often each value is used, where it is used last, whether a use
//! is in another block than its definition, and which definitions their uses absorb (lazy kinds).
//!
//! Positions: 0 is the binding of the parameters; then every instruction and every terminator, in
//! the order the blocks are written (`layout.rs`), from 1. The lowering walks them in that order
//! and calls `end_inst` once for the parameters and once per instruction, so `last_use` can be
//! compared with the position of the instruction being lowered.
//!
//! A use of a lazy `PtrAdd` or `Cmp` also counts as a use of its operands, since that is where
//! the operands are read. A `Ret` of a function with a C aggregate result reads the out-pointer.
use jaic::ir::{Callee, Func, Inst, Term, Ty, Val, term_uses};
use jaic_object::SymId;

use super::alloc::State;
use crate::func::layout::Layout;

/// What the analysis knows about one value: 8 bytes.
#[derive(Clone, Copy, Debug)]
pub struct ValInfo {
    /// Position of the last use (0 when there is none).
    pub last_use: u32,
    /// How many uses, saturating.
    pub uses: u16,
    /// A use is in another block than the definition, or the definition is not seen before a
    /// use: the value needs a home in memory (lazy values excepted).
    pub crosses: bool,
    /// How the definition is absorbed by its uses.
    pub lazy: Lazy,
}

/// How a definition is absorbed by its uses, so the target emits nothing for it. A use that cannot
/// take the absorbed form gets the value made in a register where it is needed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lazy {
    /// The definition is emitted where it is.
    None,
    /// `IConst`: an immediate, or made in the register that needs it.
    Const,
    /// `SlotAddr` of a slot aligned to at most 16 bytes: a frame-pointer address.
    Frame,
    /// `GlobalAddr` or `FuncAddr`: a symbol address.
    Sym,
    /// `PtrAdd` of a base and a constant that fits 32 bits, used only as an address in its own
    /// block: a displacement.
    Offset,
    /// `Cmp` whose only use is its block's `Branch`: a compare-and-branch.
    Cmp,
}

impl Default for ValInfo {
    fn default() -> Self {
        ValInfo {
            last_use: 0,
            uses: 0,
            crosses: false,
            lazy: Lazy::None,
        }
    }
}

// The lazy kinds a use position absorbs, as a mask.
const CONST: u8 = 1;
const FRAME: u8 = 2;
const SYM: u8 = 4;
const OFFSET: u8 = 8;
const CMP: u8 = 16;
const ALL: u8 = CONST | FRAME | SYM | OFFSET | CMP;
/// Positions that take an immediate, or a value made in the register they need for no more than
/// the definition costs (two-address operands, fixed argument and result registers).
const REMAT: u8 = CONST | FRAME | SYM;
/// Address positions.
const MEM: u8 = REMAT | OFFSET;

/// The longest chain of lazy offsets.
const MAX_CHAIN: u32 = 4;

/// What the analysis keeps per value besides [`ValInfo`].
#[derive(Clone, Copy)]
struct Aux {
    /// The block of the definition (`NO_BLOCK`: none; parameters: 0).
    def_block: u32,
    /// The index of the defining instruction in its block (`u32::MAX`: a parameter).
    def_index: u32,
    /// The symbol of a `Lazy::Sym` value; for a `Lazy::Offset` value, its place in its chain of
    /// lazy offsets (1 when its base is not one).
    sym: u32,
    /// The lazy kinds every use absorbs.
    absorb: u8,
}

const NO_AUX: Aux = Aux {
    def_block: NO_BLOCK,
    def_index: u32::MAX,
    sym: 0,
    absorb: ALL,
};

const NO_BLOCK: u32 = u32::MAX;

/// Reusable memory for [`Analysis::run`]; it also holds the allocator's reusable state, so
/// nothing is allocated per function once a task's first functions have grown it.
#[derive(Default)]
pub struct Analysis {
    /// Per value, filled by [`Analysis::run`].
    pub info: Vec<ValInfo>,
    /// Per value: where it is defined and what its uses are.
    aux: Vec<Aux>,
    /// The position of each block's terminator, in the order the blocks are written.
    block_ends: Vec<u32>,
    /// The definitions that may be lazy: (block, index).
    candidates: Vec<(u32, u32)>,
    /// What a `FuncCx` lends and gives back, so its lists keep their room.
    pub(crate) bufs: Buffers,
    /// The allocator's state, kept here to be reused.
    pub(crate) alloc: State,
    /// The order the blocks are written in.
    pub(crate) layout: Layout,
}

/// The analysis of one function as the allocator reads it.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub info: &'a [ValInfo],
    aux: &'a [Aux],
    /// The position of each block's terminator, in the order the blocks are written.
    pub block_ends: &'a [u32],
}

impl Facts<'_> {
    /// The instruction that defines `v` (`None` for a parameter).
    pub fn def<'f>(&self, func: &'f Func, v: Val) -> Option<&'f Inst> {
        let a = self.aux.get(v.0 as usize)?;
        let (b, i) = (a.def_block, a.def_index);

        if b == NO_BLOCK || i == u32::MAX {
            return None;
        }

        func.blocks[b as usize].insts.get(i as usize)
    }

    /// The symbol of a `Lazy::Sym` value.
    pub fn sym(&self, v: Val) -> SymId {
        SymId(self.aux[v.0 as usize].sym)
    }
}

/// The value of `IConst` bits of type `ty`, sign-extended from the type's width.
pub fn sext(ty: Ty, bits: u64) -> i64 {
    match ty {
        Ty::I8 => bits as u8 as i8 as i64,
        Ty::I16 => bits as u16 as i16 as i64,
        Ty::I32 => bits as u32 as i32 as i64,
        _ => bits as i64,
    }
}

/// Calls `f` with each value `inst` reads and the lazy kinds that position absorbs, then with each
/// value it defines (`true`).
fn inst_positions(inst: &Inst, f: &mut impl FnMut(Val, u8, bool)) {
    match inst {
        Inst::IConst {
            dst, ..
        }
        | Inst::FConst {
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
        }
        | Inst::ForeignAddr {
            dst, ..
        } => f(*dst, 0, true),
        Inst::Bin {
            dst,
            a,
            b,
            ..
        }
        | Inst::Cmp {
            dst,
            a,
            b,
            ..
        } => {
            f(*a, REMAT, false);
            f(*b, REMAT, false);
            f(*dst, 0, true);
        }
        Inst::Un {
            dst,
            a,
            ..
        } => {
            f(*a, REMAT, false);
            f(*dst, 0, true);
        }
        Inst::Load {
            dst,
            addr,
            ..
        } => {
            f(*addr, MEM, false);
            f(*dst, 0, true);
        }
        Inst::Store {
            addr,
            value,
            ..
        } => {
            f(*addr, MEM, false);
            f(*value, REMAT, false);
        }
        Inst::PtrAdd {
            dst,
            base,
            offset,
            ..
        } => {
            f(*base, MEM, false);
            f(*offset, REMAT, false);
            f(*dst, 0, true);
        }
        Inst::Copy {
            dst,
            src,
            ..
        } => {
            f(*dst, MEM, false);
            f(*src, MEM, false);
        }
        Inst::Vector {
            spec,
            dst,
            a,
            b,
        } => {
            let (vectors, scalar, _) = spec.operands();

            f(*dst, MEM, false);
            // A scalar (a splat's `a` and `b`, a scalar operation's `b`) is a value, not an
            // address.
            f(
                *a,
                if vectors > 0 {
                    MEM
                } else {
                    REMAT
                },
                false,
            );
            f(
                *b,
                if scalar {
                    REMAT
                } else {
                    MEM
                },
                false,
            );
        }
        Inst::Zero {
            dst, ..
        } => f(*dst, MEM, false),
        Inst::Call(call) => {
            if let Callee::Indirect(target, _) = &call.callee {
                f(*target, 0, false);
            }

            for &a in &call.args {
                f(a, REMAT, false);
            }

            for &r in &call.results {
                f(r, 0, true);
            }
        }
        Inst::Conv {
            dst,
            src,
            ..
        } => {
            f(*src, 0, false);
            f(*dst, 0, true);
        }
        Inst::Asm(asm) => {
            for &a in &asm.args {
                f(a, 0, false);
            }
        }
        Inst::Intrinsic(call) => {
            for &a in &call.args {
                f(a, 0, false);
            }

            for &r in &call.results {
                f(r, 0, true);
            }
        }
        Inst::Loc {
            ..
        } => {}
    }
}

/// A use of `v` in block `b` at `pos`, in a position that absorbs the lazy kinds `mask`.
fn note_position(info: &mut [ValInfo], aux: &mut [Aux], v: Val, b: u32, mask: u8, pos: u32) {
    let i = v.0 as usize;
    let (info, a) = (&mut info[i], &mut aux[i]);

    info.uses = info.uses.saturating_add(1);
    info.last_use = pos;
    info.crosses |= a.def_block != b;
    a.absorb &= mask;
}

fn term_positions(term: &Term, f: &mut impl FnMut(Val, u8)) {
    match term {
        Term::Branch {
            cond, ..
        } => f(*cond, CMP),
        Term::Ret(values) => values.iter().for_each(|&v| f(v, REMAT)),
        other => term_uses(other, &mut |v| f(v, 0)),
    }
}

impl Analysis {
    /// The blocks of the function last run, in the order to write them: the order positions
    /// count in, so a lowering walks them in it.
    pub fn order(&self) -> &[u32] {
        &self.layout.order
    }

    /// Fills [`Analysis::info`] for `func`, with no symbol address lazy (see
    /// [`Analysis::run_with`]).
    ///
    /// ```
    /// use jaic::ir::{BinOp, Builder, Conv, Sig, Ty};
    /// use jaic_direct::func::analysis::{Analysis, Lazy};
    ///
    /// let sig = Sig {
    ///     params: vec![Ty::I64],
    ///     returns: vec![Ty::I64],
    ///     conv: Conv::Jai,
    ///     c_varargs: false,
    ///     c_fixed: 0,
    ///     c_abi: None,
    /// };
    /// let mut b = Builder::new("f".into(), sig);
    /// let p = b.func.param(0);
    /// let one = b.iconst(Ty::I64, 1);
    /// let sum = b.bin(BinOp::Add, Ty::I64, p, one);
    /// b.ret(vec![sum]);
    /// let func = b.finish();
    /// let mut a = Analysis::default();
    /// a.run(&func);
    /// assert_eq!(a.info[sum.0 as usize].uses, 1);
    /// // Position 1 is the constant, 2 the add.
    /// assert_eq!(a.info[p.0 as usize].last_use, 2);
    /// assert_eq!(a.info[one.0 as usize].lazy, Lazy::Const);
    /// ```
    pub fn run(&mut self, func: &Func) {
        self.run_with(func, &|_| None);
    }

    /// Fills [`Analysis::info`] for `func`. `sym` gives the symbol of a `GlobalAddr` or `FuncAddr`
    /// that code reaches pc-relative; only those are `Lazy::Sym`.
    pub fn run_with(&mut self, func: &Func, sym: &dyn Fn(&Inst) -> Option<SymId>) {
        let n = func.vals.len();

        self.info.clear();
        self.info.resize(n, ValInfo::default());
        self.aux.clear();
        self.aux.resize(n, NO_AUX);
        self.block_ends.clear();

        // Parameters are defined on entry.
        let params = func.sig.params.len().min(n);
        // A C aggregate result is returned from the memory the out-pointer parameter names: each
        // `Ret` reads it though the IR does not say so.
        let out = func
            .sig
            .c_abi
            .as_ref()
            .and_then(|abi| abi.ret.as_ref())
            .map(|_| Val(func.sig.out_index() as u32))
            .filter(|v| (v.0 as usize) < params);

        for a in &mut self.aux[..params] {
            a.def_block = 0;
        }

        // The walk: definitions, uses (count, last position, crossings, what each absorbs), and
        // the definitions that may be lazy.
        let mut pos = 1u32;
        let mut candidates = std::mem::take(&mut self.candidates);

        candidates.clear();

        self.layout.run(func);

        for &b in &self.layout.order {
            let block = &func.blocks[b as usize];

            for (i, inst) in block.insts.iter().enumerate() {
                let (info, aux) = (&mut self.info, &mut self.aux);

                inst_positions(inst, &mut |v, mask, def| {
                    if def {
                        let a = &mut aux[v.0 as usize];

                        a.def_block = b;
                        a.def_index = i as u32;
                    } else {
                        note_position(info, aux, v, b, mask, pos);
                    }
                });

                if matches!(
                    inst,
                    Inst::IConst { .. }
                        | Inst::SlotAddr { .. }
                        | Inst::GlobalAddr { .. }
                        | Inst::FuncAddr { .. }
                        | Inst::PtrAdd { .. }
                        | Inst::Cmp { .. }
                ) {
                    candidates.push((b, i as u32));
                }

                pos += 1;
            }

            let (info, aux) = (&mut self.info, &mut self.aux);

            term_positions(&block.term, &mut |v, mask| {
                note_position(info, aux, v, b, mask, pos);
            });

            if let (Term::Ret(_), Some(out)) = (&block.term, out) {
                note_position(info, aux, out, b, 0, pos);
            }

            self.block_ends.push(pos);
            pos += 1;
        }

        // The lazy kinds, in definition order (a chain's base comes first).
        for &(b, i) in &candidates {
            let inst = &func.blocks[b as usize].insts[i as usize];
            let (dst, kind) = match inst {
                Inst::IConst {
                    dst, ..
                } => (*dst, Lazy::Const),
                // A slot aligned past the frame's 16 bytes has its address rounded when the code
                // runs, so it is no fixed frame offset.
                Inst::SlotAddr {
                    dst,
                    slot,
                } if func.slots[slot.0 as usize].align <= 16 => (*dst, Lazy::Frame),
                Inst::GlobalAddr {
                    dst, ..
                }
                | Inst::FuncAddr {
                    dst, ..
                } => match sym(inst) {
                    Some(s) => {
                        self.aux[dst.0 as usize].sym = s.0;
                        (*dst, Lazy::Sym)
                    }
                    None => continue,
                },
                Inst::PtrAdd {
                    dst,
                    offset,
                    ..
                } if self.const_offset(func, *offset).is_some() && self.local(*dst) => {
                    (*dst, Lazy::Offset)
                }
                Inst::Cmp {
                    dst, ..
                } if self.info[dst.0 as usize].uses == 1 && self.local(*dst) => (*dst, Lazy::Cmp),
                _ => continue,
            };
            let bit = match kind {
                Lazy::Const => CONST,
                Lazy::Frame => FRAME,
                Lazy::Sym => SYM,
                Lazy::Offset => OFFSET,
                _ => CMP,
            };

            if self.aux[dst.0 as usize].absorb & bit == 0 {
                continue;
            }

            // A chain of lazy offsets is at most `MAX_CHAIN` long, so a use's work is bounded;
            // `sym` holds an offset's place in its chain.
            if let Inst::PtrAdd {
                base, ..
            } = inst
            {
                let depth = match self.info[base.0 as usize].lazy {
                    Lazy::Offset => self.aux[base.0 as usize].sym + 1,
                    _ => 1,
                };

                if depth > MAX_CHAIN {
                    continue;
                }

                self.aux[dst.0 as usize].sym = depth;
            }

            self.info[dst.0 as usize].lazy = kind;
        }

        // A debug variable's address that is not a slot must be in memory.
        if let Some(debug) = &func.debug {
            for var in &debug.vars {
                if let Some(i) = self.info.get_mut(var.addr.0 as usize)
                    && i.lazy != Lazy::Frame
                {
                    i.lazy = Lazy::None;
                    i.crosses = true;
                }
            }
        }

        // A lazy offset or compare is read where it is used, so its operands live as long as it
        // does. Latest definitions first: an outer offset extends its base before the base
        // extends its own.
        for &(b, i) in candidates.iter().rev() {
            let (dst, operands) = match &func.blocks[b as usize].insts[i as usize] {
                Inst::PtrAdd {
                    dst,
                    base,
                    ..
                } => (*dst, [Some(*base), None]),
                Inst::Cmp {
                    dst,
                    a,
                    b,
                    ..
                } => (*dst, [Some(*a), Some(*b)]),
                _ => continue,
            };
            let info = self.info[dst.0 as usize];

            if !matches!(info.lazy, Lazy::Offset | Lazy::Cmp) {
                continue;
            }

            for v in operands.into_iter().flatten() {
                let last = &mut self.info[v.0 as usize].last_use;

                *last = (*last).max(info.last_use);
            }
        }

        self.candidates = candidates;
    }

    /// Every use of `v` is in the block that defines it, after the definition.
    fn local(&self, v: Val) -> bool {
        !self.info[v.0 as usize].crosses
    }

    /// The offset `v` is when it is a constant that fits a displacement.
    fn const_offset(&self, func: &Func, v: Val) -> Option<i32> {
        match self.facts().def(func, v)? {
            Inst::IConst {
                ty,
                value,
                ..
            } => i32::try_from(sext(*ty, *value)).ok(),
            _ => None,
        }
    }

    /// Makes the functions lowered with this scratch use `choice`'s allocator.
    pub fn use_allocator(&mut self, choice: super::alloc::Choice) {
        self.alloc.choice = choice;
    }

    /// The results as the allocator reads them.
    pub fn facts(&self) -> Facts<'_> {
        Facts {
            info: &self.info,
            aux: &self.aux,
            block_ends: &self.block_ends,
        }
    }

    /// The results and the allocator's state, borrowed together.
    pub(crate) fn split(&mut self) -> (Facts<'_>, &mut State, &mut Buffers) {
        (
            Facts {
                info: &self.info,
                aux: &self.aux,
                block_ends: &self.block_ends,
            },
            &mut self.alloc,
            &mut self.bufs,
        )
    }

    /// An empty list for a function's block labels, with the room the last one had.
    pub fn take_labels(&mut self) -> Vec<jaic_asm::Label> {
        let mut labels = std::mem::take(&mut self.bufs.labels);

        labels.clear();
        labels
    }
}

/// The lists of one function's lowering, kept from function to function.
#[derive(Default)]
pub(crate) struct Buffers {
    pub(crate) labels: Vec<jaic_asm::Label>,
    pub(crate) slots: Vec<i32>,
    pub(crate) lines: Vec<(u32, u32)>,
    /// The call plans this unit used last, newest first: a unit calls few signatures, and a
    /// match here skips the program's shared table.
    pub(crate) plans: Vec<(jaic::ir::Sig, std::sync::Arc<crate::abi::CallPlan>)>,
}
