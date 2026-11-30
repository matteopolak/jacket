//! The function builder.
use super::func::{Block, Func, FuncOrigin, InlineHint, Linkage, Slot};
use super::insts::{CallInst, Callee, Inst, Intrinsic, IntrinsicInst, Sig, Term};
use super::program::Storage;
use super::{BinOp, BlockId, CmpOp, ConvOp, ForeignId, FuncId, GlobalId, SlotId, Ty, UnOp, Val};

// Builder

/// Builds one function's IR: appends instructions to the current block and tracks which blocks are terminated.
///
/// Start with [`Builder::new`], emit code, and take the result with [`Builder::finish`].
/// Block 0 is the entry block. An instruction pushed after a terminator goes into a fresh block no
/// edge reaches, so lowering code after `return` or `break` needs no special case.
pub struct Builder {
    /// The function under construction. Its entry block lacks the instructions of
    /// [`Builder::entry_zeroed_slot`] until [`Builder::finish`]; read the instructions through
    /// [`Builder::insts`].
    pub func: Func,
    /// The block `push` appends to.
    pub current: BlockId,
    /// Whether each block, by id, has its terminator.
    terminated: Vec<bool>,
    /// The instructions of [`Builder::entry_zeroed_slot`], three per slot, in the order made.
    /// They run first in the entry block, the latest slot's before the earlier ones'.
    entry_slots: Vec<Inst>,
    /// The last `loc` marker, for `repeat_loc`.
    last_loc: Option<(u32, u32, u32, u32)>,
    /// Bytes remaining in a known live stack allocation. Loads, casts and raw
    /// arithmetic deliberately do not propagate this proof.
    object_bytes: Extents,
    /// Entry copies of aggregate parameters, made by `param_copy`.
    param_copies: Vec<ParamCopy>,
}

/// The bytes known to remain in the allocation each value addresses, by value. Dense, since a
/// function makes a value per instruction and most addresses of a body are recorded.
#[derive(Default)]
struct Extents(Vec<u64>);

impl Extents {
    /// No bytes are known: the value is not a known allocation. No real one is this long.
    const UNKNOWN: u64 = u64::MAX;

    fn get(&self, val: Val) -> Option<u64> {
        self.0
            .get(val.0 as usize)
            .copied()
            .filter(|&bytes| bytes != Self::UNKNOWN)
    }

    fn insert(&mut self, val: Val, bytes: u64) {
        let at = val.0 as usize;

        if at >= self.0.len() {
            self.0.resize(at + 1, Self::UNKNOWN);
        }

        self.0[at] = bytes;
    }
}

/// The procedure's own copy of an aggregate parameter, kept only if the body takes the
/// parameter's address.
struct ParamCopy {
    addr: Val,
    incoming: Val,
    address_taken: bool,
}

impl Builder {
    /// Starts a function whose entry block is empty and whose parameters are the first `sig.params.len()` values.
    pub fn new(name: String, sig: Sig) -> Self {
        let vals = sig.params.clone();
        let func = Func {
            name,
            origin: FuncOrigin::Procedure,
            sig,
            linkage: Linkage::Internal,
            slots: Vec::new(),
            blocks: vec![Block {
                insts: Vec::new(),
                term: Term::Unreachable,
            }],
            vals,
            source_file: 0,
            trace: None,
            debug_hidden: false,
            null_checks: false,
            check_failures: Vec::new(),
            trusted: Vec::new(),
            inline: InlineHint::Default,
            cold: false,
            section: None,
            target_features: None,
            debug: None,
        };

        Self {
            func,
            current: BlockId(0),
            terminated: vec![false],
            entry_slots: Vec::new(),
            last_loc: None,
            object_bytes: Extents::default(),
            param_copies: Vec::new(),
        }
    }

    /// The place of an aggregate parameter that arrives as the address `incoming` of the
    /// caller's value. The procedure reads the caller's value in place, so a pointer to a
    /// member (`*p.field`, `p.items.data`) points into it, unless the body takes the address of
    /// the parameter itself (`*p`, see `note_address_taken`). Then it works on its own copy, so
    /// `advance(*s, 1)` does not move the caller's string. Which one is settled in `finish`.
    pub fn param_copy(&mut self, incoming: Val, size: u64, align: u64) -> Val {
        let addr = self.alloca(size.max(1), align);

        self.copy(addr, incoming, size);
        self.param_copies.push(ParamCopy {
            addr,
            incoming,
            address_taken: false,
        });
        addr
    }

    /// The program takes `addr`, the address of a whole variable, as a pointer value: if it is
    /// a parameter's place, that parameter needs its own copy.
    pub fn note_address_taken(&mut self, addr: Val) {
        if let Some(copy) = self.param_copies.iter_mut().find(|copy| copy.addr == addr) {
            copy.address_taken = true;
        }
    }

    /// Drop the copy of each parameter whose address the body never took: its place becomes
    /// the caller's value.
    fn elide_param_copies(&mut self) {
        let elided: crate::fxhash::HashMap<Val, Val> = std::mem::take(&mut self.param_copies)
            .into_iter()
            .filter(|copy| !copy.address_taken)
            .map(|copy| (copy.addr, copy.incoming))
            .collect();

        if elided.is_empty() {
            return;
        }

        let zeros: Vec<Val> = (0..elided.len()).map(|_| self.new_val(Ty::I64)).collect();
        let mut zeros = zeros.into_iter();
        let old = std::mem::take(&mut self.func.blocks[0].insts);
        let insts = &mut self.func.blocks[0].insts;

        insts.reserve(old.len() + elided.len());

        for inst in old {
            match inst {
                Inst::Copy {
                    dst,
                    src,
                    ..
                } if elided.get(&dst) == Some(&src) => {}
                Inst::SlotAddr {
                    dst, ..
                } if elided.contains_key(&dst) => {
                    let zero = zeros.next().expect("one zero per elided copy");

                    insts.push(Inst::IConst {
                        dst: zero,
                        ty: Ty::I64,
                        value: 0,
                    });
                    insts.push(Inst::PtrAdd {
                        dst,
                        base: elided[&dst],
                        offset: zero,
                        inbounds: true,
                    });
                }
                inst => insts.push(inst),
            }
        }
    }

    /// Returns parameter `i`, which is value `i`; no instruction defines it. Does not check `i` against the signature.
    pub fn param(&self, i: usize) -> Val {
        Val(i as u32)
    }

    /// Allocates a value of class `ty` that no instruction defines yet.
    pub fn new_val(&mut self, ty: Ty) -> Val {
        self.func.vals.push(ty);
        Val(self.func.vals.len() as u32 - 1)
    }

    /// Returns the class of `v`. Panics if this builder did not allocate `v`.
    pub fn val_ty(&self, v: Val) -> Ty {
        self.func.vals[v.0 as usize]
    }

    /// Appends an empty block and returns its id. The block ends in `Term::Unreachable` until it is terminated, and the current block does not change.
    pub fn new_block(&mut self) -> BlockId {
        self.func.blocks.push(Block {
            insts: Vec::new(),
            term: Term::Unreachable,
        });
        self.terminated.push(false);
        BlockId(self.func.blocks.len() as u32 - 1)
    }

    /// Makes `block` the block that instructions are appended to.
    pub fn switch_to(&mut self, block: BlockId) {
        self.current = block;
    }

    /// True once the current block has been terminated by `terminate`.
    pub fn is_terminated(&self) -> bool {
        self.terminated[self.current.0 as usize]
    }

    /// Adds a stack slot of `size` bytes. An `align` of 0 becomes 1. Emits nothing; [`Builder::slot_addr`] takes its address.
    pub fn slot(&mut self, size: u64, align: u64) -> SlotId {
        self.func.slots.push(Slot {
            size,
            align: align.max(1),
        });
        SlotId(self.func.slots.len() as u32 - 1)
    }

    /// A zero-initialized scalar slot whose address dominates every block.
    /// Used for state that can be registered conditionally and consumed after
    /// the control-flow paths join (including caller-owned macro cleanups).
    pub fn entry_zeroed_slot(&mut self, ty: Ty, size: u64, align: u64) -> Val {
        let slot = self.slot(size, align);
        let addr = self.new_val(Ty::Ptr);
        let zero = self.new_val(ty);

        self.object_bytes.insert(addr, size);
        self.entry_slots.extend([
            Inst::SlotAddr {
                dst: addr,
                slot,
            },
            Inst::IConst {
                dst: zero,
                ty,
                value: 0,
            },
            Inst::Store {
                ty,
                addr,
                value: zero,
            },
        ]);
        addr
    }

    /// Appends `inst` to the current block. If that block is already terminated, makes a new block current and appends there.
    pub fn push(&mut self, inst: Inst) {
        if self.is_terminated() {
            // Code after return/break is unreachable; emit into a fresh dead block.
            let dead = self.new_block();

            self.current = dead;
        }

        self.func.blocks[self.current.0 as usize].insts.push(inst);
    }

    /// Ends the current block with `term`. Does nothing if the block is already terminated, so the first terminator wins.
    pub fn terminate(&mut self, term: Term) {
        if self.is_terminated() {
            return;
        }

        self.func.blocks[self.current.0 as usize].term = term;
        self.terminated[self.current.0 as usize] = true;
    }

    /// Defines an integer constant of class `ty` from the raw bits `value`.
    pub fn iconst(&mut self, ty: Ty, value: u64) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::IConst {
            dst,
            ty,
            value,
        });
        dst
    }

    /// Defines a floating-point constant of class `ty`.
    pub fn fconst(&mut self, ty: Ty, value: f64) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::FConst {
            dst,
            ty,
            value,
        });
        dst
    }

    /// Defines `a op b` in class `ty`.
    pub fn bin(&mut self, op: BinOp, ty: Ty, a: Val, b: Val) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::Bin {
            dst,
            op,
            ty,
            a,
            b,
        });
        dst
    }

    /// Defines `op a` in class `ty`.
    pub fn un(&mut self, op: UnOp, ty: Ty, a: Val) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::Un {
            dst,
            op,
            ty,
            a,
        });
        dst
    }

    /// Defines the comparison `a op b` on operands of class `ty` as an `I8` holding 0 or 1.
    pub fn cmp(&mut self, op: CmpOp, ty: Ty, a: Val, b: Val) -> Val {
        let dst = self.new_val(Ty::I8);

        self.push(Inst::Cmp {
            dst,
            op,
            ty,
            a,
            b,
        });
        dst
    }

    /// Defines the conversion of `src` from class `from` to class `to`. A bitcast between identical classes returns `src` and emits nothing.
    pub fn conv(&mut self, op: ConvOp, from: Ty, to: Ty, src: Val) -> Val {
        if from == to && matches!(op, ConvOp::Bitcast) {
            return src;
        }

        let dst = self.new_val(to);

        self.push(Inst::Conv {
            dst,
            op,
            from,
            to,
            src,
        });
        dst
    }

    /// Defines the address of `slot`. The slot's size is remembered, so a later [`Builder::ptr_offset`] inside it is marked in bounds.
    pub fn slot_addr(&mut self, slot: SlotId) -> Val {
        let dst = self.new_val(Ty::Ptr);

        self.push(Inst::SlotAddr {
            dst,
            slot,
        });
        self.object_bytes
            .insert(dst, self.func.slots[slot.0 as usize].size);
        dst
    }

    /// Allocate a fresh stack slot and return its address.
    pub fn alloca(&mut self, size: u64, align: u64) -> Val {
        let slot = self.slot(size, align);
        self.slot_addr(slot)
    }

    /// Address of a variable's storage: program data or a foreign symbol.
    pub fn storage_addr(&mut self, storage: Storage) -> Val {
        match storage {
            Storage::Data(global) => self.global_addr(global),
            Storage::Foreign(foreign) => self.foreign_addr(foreign),
        }
    }

    /// Defines the address of `global`.
    pub fn global_addr(&mut self, global: GlobalId) -> Val {
        let dst = self.new_val(Ty::Ptr);

        self.push(Inst::GlobalAddr {
            dst,
            global,
        });
        dst
    }

    /// Defines the address of function `func`.
    pub fn func_addr(&mut self, func: FuncId) -> Val {
        let dst = self.new_val(Ty::Ptr);

        self.push(Inst::FuncAddr {
            dst,
            func,
        });
        dst
    }

    /// Defines the address of the foreign symbol `foreign`.
    pub fn foreign_addr(&mut self, foreign: ForeignId) -> Val {
        let dst = self.new_val(Ty::Ptr);

        self.push(Inst::ForeignAddr {
            dst,
            foreign,
        });
        dst
    }

    /// Defines the `ty` value stored at `addr`.
    pub fn load(&mut self, ty: Ty, addr: Val) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::Load {
            dst,
            ty,
            addr,
        });
        dst
    }

    /// Stores `value`, of class `ty`, at `addr`.
    pub fn store(&mut self, ty: Ty, addr: Val, value: Val) {
        self.push(Inst::Store {
            ty,
            addr,
            value,
        });
    }

    /// Defines `base + offset` with `offset` in bytes, without claiming the result is in bounds. [`Builder::ptr_offset`] takes a constant offset and can make that claim.
    pub fn ptr_add(&mut self, base: Val, offset: Val) -> Val {
        self.ptr_add_with_proof(base, offset, None)
    }

    fn ptr_add_with_proof(&mut self, base: Val, offset: Val, remaining: Option<u64>) -> Val {
        let dst = self.new_val(Ty::Ptr);

        self.push(Inst::PtrAdd {
            dst,
            base,
            offset,
            inbounds: remaining.is_some(),
        });

        if let Some(bytes) = remaining {
            self.object_bytes.insert(dst, bytes);
        }

        dst
    }

    /// Defines `base` advanced by `offset` bytes, or returns `base` unchanged for an offset of 0.
    ///
    /// The addition is marked in bounds only when `base` is a known stack allocation, or a pointer derived from one by this method, with at least `offset` bytes left. A load, a cast or a raw [`Builder::ptr_add`] loses that knowledge.
    pub fn ptr_offset(&mut self, base: Val, offset: u64) -> Val {
        if offset == 0 {
            return base;
        }

        let off = self.iconst(Ty::I64, offset);
        let remaining = self
            .object_bytes
            .get(base)
            .and_then(|n| n.checked_sub(offset));

        self.ptr_add_with_proof(base, off, remaining)
    }

    /// Called only after a fixed-array bounds check. The allocation must also
    /// cover the entire declared array, so a forged/nullable array place is plain.
    pub fn checked_array_addr(
        &mut self,
        base: Val,
        offset: Val,
        bytes: u64,
        elem_size: u64,
    ) -> Val {
        let remaining = self
            .object_bytes
            .get(base)
            .filter(|&n| n >= bytes)
            .map(|_| elem_size);
        self.ptr_add_with_proof(base, offset, remaining)
    }

    /// Copies `size` bytes from `src` to `dst`; the ranges must not overlap. Emits nothing when `size` is 0.
    pub fn copy(&mut self, dst: Val, src: Val, size: u64) {
        if size > 0 {
            self.push(Inst::Copy {
                dst,
                src,
                size,
            });
        }
    }

    /// Zeroes `size` bytes at `dst`. Emits nothing when `size` is 0.
    pub fn zero(&mut self, dst: Val, size: u64) {
        if size > 0 {
            self.push(Inst::Zero {
                dst,
                size,
            });
        }
    }

    /// Emits a call and returns one new value per class in `returns`, in order.
    pub fn call(&mut self, callee: Callee, args: Vec<Val>, returns: &[Ty]) -> Vec<Val> {
        let results: Vec<Val> = returns.iter().map(|&t| self.new_val(t)).collect();

        self.push(Inst::Call(Box::new(CallInst {
            results: results.clone(),
            callee,
            args,
        })));
        results
    }

    /// Emits an intrinsic and returns one new value per class in `returns`, in order.
    pub fn intrinsic(&mut self, op: Intrinsic, args: Vec<Val>, returns: &[Ty]) -> Vec<Val> {
        let results: Vec<Val> = returns.iter().map(|&t| self.new_val(t)).collect();

        self.push(Inst::Intrinsic(Box::new(IntrinsicInst {
            results: results.clone(),
            op,
            args,
        })));
        results
    }

    /// Ends the current block with a jump to `target`.
    pub fn jump(&mut self, target: BlockId) {
        self.terminate(Term::Jump(target));
    }

    /// Ends the current block with a branch to `then_block` when `cond` is true, otherwise to `else_block`.
    pub fn branch(&mut self, cond: Val, then_block: BlockId, else_block: BlockId) {
        self.terminate(Term::Branch {
            cond,
            then_block,
            else_block,
        });
    }

    /// [`Builder::branch`] to `fail` when the runtime check `kind` failed (`cond` is true), else
    /// to `cont`. `fail` is recorded so the check can be turned off after lowering.
    pub fn check_branch(
        &mut self,
        cond: Val,
        fail: BlockId,
        cont: BlockId,
        kind: super::CheckKind,
    ) {
        self.func.check_failures.push((fail, kind));
        self.branch(cond, fail, cont);
    }

    /// Ends the current block by returning `values`.
    pub fn ret(&mut self, values: Vec<Val>) {
        self.terminate(Term::Ret(values));
    }

    /// Records a source position. Emits an `Inst::Loc` marker unless the current block is terminated; [`Builder::repeat_loc`] reuses the position either way.
    pub fn loc(&mut self, file: u32, line: u32, col: u32, scope: u32) {
        self.last_loc = Some((file, line, col, scope));

        if !self.is_terminated() {
            self.push(Inst::Loc {
                line,
                col,
                file,
                scope,
            });
        }
    }

    /// Repeat the last `loc` marker in the current block: a block placed out of line (a failed
    /// check's) still reports the statement that branched to it.
    pub fn repeat_loc(&mut self) {
        if let Some((file, line, col, scope)) = self.last_loc {
            self.loc(file, line, col, scope);
        }
    }

    /// Returns the finished function.
    ///
    /// Drops the copy of each aggregate parameter whose address the body never took. A block that was never terminated gets a void return if the signature has no results, and otherwise keeps `Term::Unreachable`.
    pub fn finish(mut self) -> Func {
        self.elide_param_copies();

        // Blocks that were never terminated fall off the end: void return.
        for (i, block) in self.func.blocks.iter_mut().enumerate() {
            if !self.terminated[i] && self.func.sig.returns.is_empty() {
                block.term = Term::Ret(Vec::new());
            }
        }

        // The entry slots go first, the latest one's before the earlier ones'.
        let entry = std::mem::take(&mut self.entry_slots);
        let mut entry = entry.into_iter().rev();
        let mut prelude = Vec::with_capacity(entry.len());

        while let (Some(store), Some(zero), Some(addr)) = (entry.next(), entry.next(), entry.next())
        {
            prelude.extend([addr, zero, store]);
        }

        if !prelude.is_empty() {
            let entry = &mut self.func.blocks[0].insts;

            entry.splice(0..0, prelude);
        }

        self.func
    }

    /// The instructions emitted so far, in no particular order: those of every block and the
    /// entry slots, which [`Builder::finish`] places at the start of the entry block.
    pub fn insts(&self) -> impl Iterator<Item = &Inst> {
        self.func
            .blocks
            .iter()
            .flat_map(|block| &block.insts)
            .chain(&self.entry_slots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_proofs_require_allocation_extent_and_do_not_cross_raw_operations() {
        let mut b = Builder::new(
            "provenance".into(),
            Sig {
                params: vec![Ty::Ptr],
                returns: vec![],
                conv: super::super::Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
        );
        let base = b.alloca(24, 8);
        let field = b.ptr_offset(base, 8);

        b.ptr_offset(field, 8);
        b.ptr_offset(base, 25);
        let null = b.iconst(Ty::Ptr, 0);

        b.ptr_offset(null, 8);
        b.ptr_offset(b.param(0), 8);
        let off = b.iconst(Ty::I64, 8);
        let raw = b.ptr_add(base, off);

        b.ptr_offset(raw, 8);
        let int = b.conv(ConvOp::Bitcast, Ty::Ptr, Ty::I64, base);
        let cast = b.conv(ConvOp::Bitcast, Ty::I64, Ty::Ptr, int);

        b.ptr_offset(cast, 8);
        b.checked_array_addr(base, off, 24, 8);
        b.checked_array_addr(base, off, 32, 8);
        b.checked_array_addr(null, off, 24, 8);
        let hints: Vec<_> = b
            .finish()
            .blocks
            .iter()
            .flat_map(|block| &block.insts)
            .filter_map(|inst| match inst {
                Inst::PtrAdd {
                    inbounds, ..
                } => Some(*inbounds),
                _ => None,
            })
            .collect();

        assert_eq!(
            hints,
            [
                true, true, false, false, false, false, false, false, true, false, false
            ]
        );
    }

    fn void_builder() -> Builder {
        Builder::new(
            "entry".into(),
            Sig {
                params: vec![Ty::Ptr],
                returns: vec![],
                conv: super::super::Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
        )
    }

    #[test]
    fn entry_slots_come_first_latest_first() {
        let mut b = void_builder();
        let first = b.entry_zeroed_slot(Ty::I8, 1, 1);

        b.iconst(Ty::I64, 7);

        let second = b.entry_zeroed_slot(Ty::Ptr, 8, 8);

        b.iconst(Ty::I64, 9);
        assert_eq!(b.insts().count(), 8);

        let func = b.finish();
        let entry = &func.blocks[0].insts;

        assert!(
            matches!(entry[0], Inst::SlotAddr { dst, slot } if dst == second && slot == SlotId(1))
        );
        assert!(matches!(entry[2], Inst::Store { ty: Ty::Ptr, addr, .. } if addr == second));
        assert!(
            matches!(entry[3], Inst::SlotAddr { dst, slot } if dst == first && slot == SlotId(0))
        );
        assert!(matches!(entry[5], Inst::Store { ty: Ty::I8, addr, .. } if addr == first));
        assert!(matches!(
            entry[6],
            Inst::IConst {
                value: 7,
                ..
            }
        ));
        assert!(matches!(
            entry[7],
            Inst::IConst {
                value: 9,
                ..
            }
        ));
        assert_eq!(entry.len(), 8);
    }
}
