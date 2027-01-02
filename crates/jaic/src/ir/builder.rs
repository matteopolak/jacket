//! The function builder.
use super::func::{Block, Func, FuncOrigin, InlineHint, Linkage, Slot};
use super::insts::{CallInst, Callee, Inst, Intrinsic, IntrinsicInst, Sig, Term};
use super::program::Storage;
use super::{BinOp, BlockId, CmpOp, ConvOp, ForeignId, FuncId, GlobalId, SlotId, Ty, UnOp, Val};

// Builder

/// Room a block gets with its first instruction. Blocks that get an instruction mostly get a
/// handful, and growing from the standard first step of four reallocated most of them once or
/// twice; larger starts saved few more allocations and cost memory in every small block.
const FIRST_BLOCK_INSTS: usize = 8;

/// Builds one function's IR: appends instructions to the current block and tracks which blocks are terminated.
///
/// Start with [`Builder::new`], emit code, and take the result with [`Builder::finish`].
/// Block 0 is the entry block. An instruction pushed after a terminator goes into a fresh block no
/// edge reaches, so lowering code after `return` or `break` needs no special case.
pub struct Builder {
    /// The function under construction.
    pub func: Func,
    /// The block `push` appends to.
    pub current: BlockId,
    /// The last `loc` marker, for `repeat_loc`.
    last_loc: Option<(u32, u32, u32, u32)>,
    /// Bytes remaining in a known live stack allocation. Loads, casts and raw
    /// arithmetic deliberately do not propagate this proof.
    object_bytes: crate::fxhash::HashMap<Val, u64>,
    /// Entry copies of aggregate parameters, made by `param_copy`.
    param_copies: Vec<ParamCopy>,
    /// The integer constants defined so far in `const_block`, which `iconst` hands out again
    /// instead of defining the same one twice.
    consts: [(Ty, u64, Val); BLOCK_CONSTS],
    const_len: usize,
    const_block: BlockId,
    /// The last store, if nothing that could change memory has run since: the block, the
    /// address, the class stored and the value.
    last_store: Option<(BlockId, Val, Ty, Val)>,
    /// Whether a load may be answered with the last stored value.
    forward_loads: bool,
    /// Addresses the layout places below the alignment of what is stored there, and those derived
    /// from them: loads and stores through one copy its bytes.
    under_aligned: crate::fxhash::HashSet<Val>,
    /// Values read early from a variable, with the variable's address (see [`Self::mark_read`]).
    read_from: crate::fxhash::HashMap<Val, Val>,
    /// The target's pointer size, which such a copy needs. Set with the first such address.
    ptr_bytes: u64,
}

/// Constants remembered per block: a lookup scans them, so a block that defines more forgets
/// the oldest.
const BLOCK_CONSTS: usize = 8;

/// The results of a call or intrinsic: values allocated one after another.
#[derive(Clone, Debug)]
pub struct Vals(std::ops::Range<u32>);

impl Vals {
    /// The `i`th result. Panics if there are not that many.
    pub fn get(&self, i: usize) -> Val {
        assert!(i < self.0.len(), "result {i} of {}", self.0.len());
        Val(self.0.start + i as u32)
    }
}

impl Iterator for Vals {
    type Item = Val;

    fn next(&mut self) -> Option<Val> {
        self.0.next().map(Val)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for Vals {
}

/// A point in a function under construction, from [`Builder::mark`].
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    block: BlockId,
    len: usize,
    blocks: usize,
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

        Self::from_parts(
            name,
            sig,
            vals,
            vec![Block::new(Vec::new(), Term::Unreachable)],
            Vec::new(),
            crate::fxhash::HashMap::default(),
            Vec::new(),
        )
    }

    /// A builder for a new function that reuses the lists of `old`, which is finished with: the
    /// small constant expressions the compiler checks by the thousand then ask the allocator
    /// for nothing. The function starts as empty as one from [`Builder::new`].
    pub fn recycled(old: Builder, name: String, sig: Sig) -> Self {
        let Func {
            mut vals,
            mut blocks,
            mut slots,
            ..
        } = old.func;
        let mut object_bytes = old.object_bytes;
        let mut param_copies = old.param_copies;

        vals.clear();
        vals.extend_from_slice(&sig.params);
        slots.clear();
        object_bytes.clear();
        param_copies.clear();
        blocks.truncate(1);

        let mut insts = blocks.pop().map_or_default(|b| b.insts);

        insts.clear();
        blocks.push(Block::new(insts, Term::Unreachable));
        Self::from_parts(name, sig, vals, blocks, slots, object_bytes, param_copies)
    }

    fn from_parts(
        name: String,
        sig: Sig,
        vals: Vec<Ty>,
        blocks: Vec<Block>,
        slots: Vec<Slot>,
        object_bytes: crate::fxhash::HashMap<Val, u64>,
        param_copies: Vec<ParamCopy>,
    ) -> Self {
        let func = Func {
            name,
            origin: FuncOrigin::Procedure,
            sig,
            linkage: Linkage::Internal,
            slots,
            blocks,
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
            last_loc: None,
            object_bytes,
            param_copies,
            consts: [(Ty::I8, 0, Val(0)); BLOCK_CONSTS],
            const_len: 0,
            const_block: BlockId(0),
            last_store: None,
            forward_loads: true,
            under_aligned: crate::fxhash::HashSet::default(),
            read_from: crate::fxhash::HashMap::default(),
            ptr_bytes: 0,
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

    /// The places of the aggregate parameters that are read in place: `finish` drops their copies.
    pub(crate) fn params_in_place(&self) -> impl Iterator<Item = Val> {
        self.param_copies
            .iter()
            .filter(|copy| !copy.address_taken)
            .map(|copy| copy.addr)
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
        self.func
            .blocks
            .push(Block::new(Vec::new(), Term::Unreachable));
        BlockId(self.func.blocks.len() as u32 - 1)
    }

    /// Makes `block` the block that instructions are appended to.
    pub fn switch_to(&mut self, block: BlockId) {
        self.current = block;
    }

    /// True once the current block has been terminated by `terminate`.
    pub fn is_terminated(&self) -> bool {
        self.func.blocks[self.current.0 as usize].terminated
    }

    /// Adds a stack slot of `size` bytes. An `align` of 0 becomes 1. Emits nothing; [`Builder::slot_addr`] takes its address.
    pub fn slot(&mut self, size: u64, align: u64) -> SlotId {
        self.func.slots.push(Slot {
            size,
            align: align.max(1),
        });
        SlotId(self.func.slots.len() as u32 - 1)
    }

    /// A scalar slot whose address dominates every block, holding `init` (zero when `None`) from
    /// the function's entry on. Used for state that can be registered conditionally and
    /// consumed after the control-flow paths join (including caller-owned macro cleanups).
    /// `init` must be defined on entry (a parameter).
    pub fn entry_slot(&mut self, ty: Ty, size: u64, align: u64, init: Option<Val>) -> Val {
        let slot = self.slot(size, align);
        let addr = self.new_val(Ty::Ptr);
        let address = Inst::SlotAddr {
            dst: addr,
            slot,
        };

        self.object_bytes.insert(addr, size);

        let (value, zero) = if let Some(value) = init {
            (value, None)
        } else {
            let zero = self.new_val(ty);

            (
                zero,
                Some(Inst::IConst {
                    dst: zero,
                    ty,
                    value: 0,
                }),
            )
        };
        let store = Inst::Store {
            ty,
            addr,
            value,
        };

        self.func.blocks[0]
            .insts
            .splice(0..0, std::iter::once(address).chain(zero).chain([store]));
        addr
    }

    /// Makes `addr`, already used by instructions `block` dominates, the address of a new byte
    /// slot, and has `block` clear it before anything else runs. For a flag that is found to be
    /// needed only after the code that reads it has been emitted.
    pub fn clear_flag_on_entry(&mut self, block: BlockId, addr: Val) {
        let slot = self.slot(1, 1);
        let zero = self.new_val(Ty::I8);
        let insts = [
            Inst::SlotAddr {
                dst: addr,
                slot,
            },
            Inst::IConst {
                dst: zero,
                ty: Ty::I8,
                value: 0,
            },
            Inst::Store {
                ty: Ty::I8,
                addr,
                value: zero,
            },
        ];

        self.func.blocks[block.0 as usize].insts.splice(0..0, insts);
    }

    /// Where the next instruction goes, for [`Builder::insts_since`].
    pub fn mark(&self) -> Mark {
        Mark {
            block: self.current,
            len: self.func.blocks[self.current.0 as usize].insts.len(),
            blocks: self.func.blocks.len(),
        }
    }

    /// The instructions pushed since `mark`: those after it in the block that was current then,
    /// and those in every block created since.
    pub fn insts_since(&self, mark: Mark) -> impl Iterator<Item = &Inst> {
        let at_mark = &self.func.blocks[mark.block.0 as usize].insts;

        at_mark[mark.len.min(at_mark.len())..].iter().chain(
            self.func.blocks[mark.blocks..]
                .iter()
                .flat_map(|b| &b.insts),
        )
    }

    /// Appends `inst` to the current block. If that block is already terminated, makes a new block current and appends there.
    pub fn push(&mut self, inst: Inst) {
        if self.is_terminated() {
            // Code after return/break is unreachable; emit into a fresh dead block.
            let dead = self.new_block();

            self.current = dead;
        }

        match &inst {
            Inst::Store {
                ty,
                addr,
                value,
            } => self.last_store = Some((self.current, *addr, *ty, *value)),
            // These leave memory as it is.
            Inst::IConst {
                ..
            }
            | Inst::FConst {
                ..
            }
            | Inst::Bin {
                ..
            }
            | Inst::Un {
                ..
            }
            | Inst::Cmp {
                ..
            }
            | Inst::Conv {
                ..
            }
            | Inst::SlotAddr {
                ..
            }
            | Inst::GlobalAddr {
                ..
            }
            | Inst::FuncAddr {
                ..
            }
            | Inst::ForeignAddr {
                ..
            }
            | Inst::Load {
                ..
            }
            | Inst::PtrAdd {
                ..
            }
            | Inst::Loc {
                ..
            } => {}
            Inst::Copy {
                ..
            }
            | Inst::Zero {
                ..
            }
            | Inst::Vector {
                ..
            }
            | Inst::Call(_)
            | Inst::Intrinsic(_)
            | Inst::Asm(_) => self.last_store = None,
        }

        let insts = &mut self.func.blocks[self.current.0 as usize].insts;

        if insts.capacity() == 0 {
            insts.reserve_exact(FIRST_BLOCK_INSTS);
        }

        insts.push(inst);
    }

    /// Ends the current block with `term`. Does nothing if the block is already terminated, so the first terminator wins.
    pub fn terminate(&mut self, term: Term) {
        if self.is_terminated() {
            return;
        }

        let block = &mut self.func.blocks[self.current.0 as usize];

        block.term = term;
        block.terminated = true;
    }

    /// Defines an integer constant of class `ty` from the raw bits `value`, or returns the one
    /// the current block already defined: a block is straight-line code, so that value is
    /// available wherever this one would be.
    pub fn iconst(&mut self, ty: Ty, value: u64) -> Val {
        let cache = !self.is_terminated();

        if cache {
            if self.const_block != self.current {
                self.const_len = 0;
                self.const_block = self.current;
            } else if let Some(&(.., known)) = self.consts[..self.const_len]
                .iter()
                .find(|&&(t, v, _)| t == ty && v == value)
            {
                return known;
            }
        }

        let dst = self.new_val(ty);

        self.push(Inst::IConst {
            dst,
            ty,
            value,
        });

        if cache {
            if self.const_len == BLOCK_CONSTS {
                self.consts.copy_within(1.., 0);
                self.const_len -= 1;
            }

            self.consts[self.const_len] = (ty, value, dst);
            self.const_len += 1;
        }

        dst
    }

    /// Defines a floating-point constant of class `ty`.
    pub fn fconst(&mut self, ty: Ty, value: f64) -> Val {
        let dst = self.new_val(ty);

        self.push(Inst::FConst {
            dst,
            ty,
            value: super::FloatBits(value),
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

    /// Makes every later [`Builder::load`] define a value of its own. Code that records each load
    /// as the definition of its result needs that: a forwarded load would define a value
    /// that the store already defined.
    pub fn keep_loads(&mut self) {
        self.forward_loads = false;
    }

    /// Defines the `ty` value stored at `addr`: the value just stored there, when the store is
    /// the last thing in the block that wrote memory.
    pub fn load(&mut self, ty: Ty, addr: Val) -> Val {
        if self.needs_byte_copy(ty, addr) {
            let (copy, size) = self.aligned_scratch(ty);

            self.copy(copy, addr, size);

            return self.load(ty, copy);
        }

        if self.forward_loads
            && let Some((block, at, stored, value)) = self.last_store
            && block == self.current
            && at == addr
            && stored == ty
            && self.val_ty(value) == ty
            && !self.is_terminated()
        {
            return value;
        }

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
        if self.needs_byte_copy(ty, addr) {
            let (copy, size) = self.aligned_scratch(ty);

            self.store(ty, copy, value);
            self.copy(addr, copy, size);

            return;
        }

        self.push(Inst::Store {
            ty,
            addr,
            value,
        });
    }

    /// Records that `value` is what the variable at `addr` held when it was read, so that
    /// whatever asks for the variable itself (an `Any` of it) can still have it.
    pub fn mark_read(&mut self, value: Val, addr: Val) {
        self.read_from.insert(value, addr);
    }

    /// The variable [`Builder::mark_read`] says `value` was read from.
    pub fn read_from(&self, value: Val) -> Option<Val> {
        self.read_from.get(&value).copied()
    }

    /// Records that `addr` may not be aligned for what is stored there, on a target whose
    /// pointers are `ptr_bytes` long.
    pub fn mark_under_aligned(&mut self, addr: Val, ptr_bytes: u64) {
        self.under_aligned.insert(addr);
        self.ptr_bytes = ptr_bytes;
    }

    /// Whether `addr` was marked by [`Builder::mark_under_aligned`] or derived from such an address.
    pub fn is_under_aligned(&self, addr: Val) -> bool {
        !self.under_aligned.is_empty() && self.under_aligned.contains(&addr)
    }

    fn needs_byte_copy(&self, ty: Ty, addr: Val) -> bool {
        ty != Ty::I8 && self.is_under_aligned(addr)
    }

    /// The address and size of a new, aligned slot for one `ty` value.
    fn aligned_scratch(&mut self, ty: Ty) -> (Val, u64) {
        let size = match ty {
            Ty::Ptr => self.ptr_bytes,
            other => other.numeric_size(),
        };
        let slot = self.slot(size, size);

        (self.slot_addr(slot), size)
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

        if !self.under_aligned.is_empty() && self.under_aligned.contains(&base) {
            self.under_aligned.insert(dst);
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
            .get(&base)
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
            .get(&base)
            .filter(|&&n| n >= bytes)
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
    pub fn call(&mut self, callee: Callee, args: Vec<Val>, returns: &[Ty]) -> Vals {
        self.call_hinted(callee, args, returns, InlineHint::Default)
    }

    /// [`Self::call`] with what the call site says about inlining.
    pub fn call_hinted(
        &mut self,
        callee: Callee,
        args: Vec<Val>,
        returns: &[Ty],
        hint: InlineHint,
    ) -> Vals {
        let first = self.func.vals.len() as u32;
        let results = returns.iter().map(|&t| self.new_val(t)).collect();

        self.push(Inst::Call(Box::new(CallInst {
            results,
            callee,
            args,
            hint,
        })));
        Vals(first..first + returns.len() as u32)
    }

    /// Emits an intrinsic and returns one new value per class in `returns`, in order.
    pub fn intrinsic(&mut self, op: Intrinsic, args: Vec<Val>, returns: &[Ty]) -> Vals {
        let first = self.func.vals.len() as u32;
        let results = returns.iter().map(|&t| self.new_val(t)).collect();

        self.push(Inst::Intrinsic(Box::new(IntrinsicInst {
            results,
            op,
            args,
        })));
        Vals(first..first + returns.len() as u32)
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

    /// The file, line, column and scope of the last `loc` marker.
    pub fn last_loc(&self) -> Option<(u32, u32, u32, u32)> {
        self.last_loc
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
        if self.func.sig.returns.is_empty() {
            for block in self.func.blocks.iter_mut().filter(|b| !b.terminated) {
                block.term = Term::Ret(Vec::new());
            }
        }

        fit(&mut self.func.blocks);
        self.func
    }
}

/// Reallocates `list` to the room it needs when it holds more than a quarter spare, as a list
/// that grew by doubling does. A finished function lives to the end of the compile, so the spare
/// room is held that long; within a quarter, the allocator rounds sizes up as much anyway.
pub(crate) fn fit<T>(list: &mut Vec<T>) {
    if list.capacity() - list.len() > list.len() / 4 {
        let mut exact = Vec::with_capacity(list.len());

        exact.append(list);
        *list = exact;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(name: &str) -> Builder {
        Builder::new(
            name.into(),
            Sig {
                params: vec![],
                returns: vec![],
                conv: super::super::Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
        )
    }

    #[test]
    fn a_finished_function_holds_no_spare_blocks() {
        let mut b = empty("blocks");

        for _ in 0..40 {
            let next = b.new_block();

            b.jump(next);
            b.switch_to(next);
        }

        b.ret(Vec::new());
        let func = b.finish();

        assert!(
            func.blocks.capacity() <= func.blocks.len() + func.blocks.len() / 4,
            "{} blocks in room for {}",
            func.blocks.len(),
            func.blocks.capacity()
        );
    }

    #[test]
    fn call_results_are_the_values_the_instruction_defines() {
        let mut b = empty("call");
        let results = b.call(Callee::Func(FuncId(0)), vec![], &[Ty::I64, Ty::F64]);

        assert_eq!(results.len(), 2);
        assert_eq!(b.val_ty(results.get(1)), Ty::F64);
        let returned: Vec<Val> = results.collect();
        let Some(Inst::Call(call)) = b.func.blocks[0].insts.last() else {
            panic!("no call");
        };

        assert_eq!(call.results, returned);
    }

    #[test]
    fn a_block_records_that_it_was_terminated() {
        let mut b = empty("flags");
        let (closed, open, unreachable) = (b.new_block(), b.new_block(), b.new_block());

        b.jump(closed);
        b.switch_to(closed);
        b.terminate(Term::Ret(Vec::new()));
        // The first terminator wins.
        b.terminate(Term::Unreachable);
        b.switch_to(unreachable);
        b.terminate(Term::Unreachable);
        b.switch_to(open);
        b.iconst(Ty::I64, 1);

        assert!(!b.is_terminated());
        b.switch_to(closed);
        assert!(b.is_terminated());

        let func = b.finish();
        let flags: Vec<bool> = func
            .blocks
            .iter()
            .map(super::super::func::Block::terminated)
            .collect();

        assert_eq!(flags, [true, true, false, true]);
        // An open block of a function with no results returns; a terminated one is left as it was.
        assert!(matches!(func.blocks[open.0 as usize].term, Term::Ret(_)));
        assert!(matches!(
            func.blocks[unreachable.0 as usize].term,
            Term::Unreachable
        ));
    }

    #[test]
    fn a_block_gets_room_for_its_first_instructions_at_once() {
        let mut b = empty("room");
        let untouched = b.new_block();

        for n in 0..FIRST_BLOCK_INSTS as u64 {
            b.iconst(Ty::I64, n);
            assert_eq!(b.func.blocks[0].insts.capacity(), FIRST_BLOCK_INSTS);
        }

        b.iconst(Ty::I64, 9);

        assert!(b.func.blocks[0].insts.capacity() > FIRST_BLOCK_INSTS);
        // A block nothing was pushed to takes no memory.
        assert_eq!(b.func.blocks[untouched.0 as usize].insts.capacity(), 0);
    }

    #[test]
    fn a_block_defines_each_integer_constant_once() {
        let mut b = empty("constants");
        let eight = b.iconst(Ty::I64, 8);

        assert_eq!(b.iconst(Ty::I64, 8), eight);
        assert_ne!(b.iconst(Ty::I32, 8), eight);
        assert_ne!(b.iconst(Ty::I64, 9), eight);

        let next = b.new_block();

        b.jump(next);
        b.switch_to(next);

        // Another block may not be entered through the first, so it defines its own.
        let again = b.iconst(Ty::I64, 8);

        assert_ne!(again, eight);
        assert_eq!(b.iconst(Ty::I64, 8), again);

        // Code after a terminator goes to a fresh dead block, which defines its own too.
        b.ret(Vec::new());
        let dead = b.iconst(Ty::I64, 8);

        assert_ne!(dead, again);

        let defined = b
            .finish()
            .blocks
            .iter()
            .map(|block| block.insts.len())
            .collect::<Vec<_>>();

        assert_eq!(defined, [3, 1, 1]);
    }

    fn loads(b: Builder) -> usize {
        b.finish()
            .blocks
            .iter()
            .flat_map(|block| &block.insts)
            .filter(|inst| matches!(inst, Inst::Load { .. }))
            .count()
    }

    #[test]
    fn a_load_right_after_a_store_to_the_same_address_is_the_stored_value() {
        let mut b = empty("forward");
        let slot = b.slot(8, 8);
        let addr = b.slot_addr(slot);
        let value = b.iconst(Ty::I64, 5);

        b.store(Ty::I64, addr, value);
        assert_eq!(b.load(Ty::I64, addr), value);
        // Still there for the next load, until something else is written.
        assert_eq!(b.load(Ty::I64, addr), value);
        assert_eq!(loads(b), 0);
    }

    #[test]
    fn kept_loads_each_define_their_own_value() {
        let mut b = empty("kept loads");
        let slot = b.slot(8, 8);
        let addr = b.slot_addr(slot);
        let value = b.iconst(Ty::I64, 5);

        b.keep_loads();
        b.store(Ty::I64, addr, value);

        let first = b.load(Ty::I64, addr);

        assert_ne!(first, value);
        assert_ne!(b.load(Ty::I64, addr), first);
        assert_eq!(loads(b), 2);
    }

    #[test]
    fn a_load_is_kept_when_anything_may_have_changed_the_memory() {
        let mut b = empty("kept");
        let (slot, other) = (b.slot(8, 8), b.slot(8, 8));
        let (addr, elsewhere) = (b.slot_addr(slot), b.slot_addr(other));
        let value = b.iconst(Ty::I64, 5);

        // Another address may be the same memory.
        b.store(Ty::I64, addr, value);
        b.store(Ty::I64, elsewhere, value);
        assert_ne!(b.load(Ty::I64, addr), value);

        // A different class reads other bytes.
        b.store(Ty::I64, addr, value);
        assert_ne!(b.load(Ty::I32, addr), value);

        // A copy writes memory, and so does whatever a call runs.
        b.store(Ty::I64, addr, value);
        b.copy(addr, elsewhere, 8);
        assert_ne!(b.load(Ty::I64, addr), value);
        b.store(Ty::I64, addr, value);
        b.zero(addr, 8);
        assert_ne!(b.load(Ty::I64, addr), value);

        // Another block may be entered from elsewhere.
        b.store(Ty::I64, addr, value);

        let next = b.new_block();

        b.jump(next);
        b.switch_to(next);
        assert_ne!(b.load(Ty::I64, addr), value);
        assert_eq!(loads(b), 5);
    }

    #[test]
    fn insts_since_a_mark_are_only_the_ones_pushed_after_it() {
        let mut b = empty("mark");
        let before = b.iconst(Ty::I64, 1);
        let mark = b.mark();
        let here = b.iconst(Ty::I64, 2);
        let next = b.new_block();

        b.jump(next);
        b.switch_to(next);
        let later = b.iconst(Ty::I64, 3);
        let defined: Vec<Val> = b
            .insts_since(mark)
            .filter_map(|inst| match inst {
                Inst::IConst {
                    dst, ..
                } => Some(*dst),
                _ => None,
            })
            .collect();

        assert_eq!(defined, [here, later]);
        assert!(!defined.contains(&before));
    }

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
}
