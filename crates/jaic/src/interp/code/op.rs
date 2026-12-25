//! The compact op set the interpreter runs and the code built from it for one procedure.
use crate::ir::{self, BinOp, CmpOp, ConvOp, ForeignId, FuncId, GlobalId, Inst, Ty, UnOp};

/// The location of an op that has none (`Op::Call::at`, `Op::Ir::loc`).
pub(in crate::interp) const NO_LOC: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
pub(in crate::interp) enum Op {
    Const {
        dst: u32,
        value: u64,
    },
    /// `dst = src`
    Mov {
        dst: u32,
        src: u32,
    },
    /// `dst = src & mask`: a store of fewer than 8 bytes to a local kept in a register.
    Ext {
        dst: u32,
        src: u32,
        mask: u32,
    },
    /// `dst = stack_base + off`
    FrameAddr {
        dst: u32,
        off: u64,
    },
    /// `dst = a + b * scale`: an element's address from its index.
    AddScaled {
        dst: u32,
        a: u32,
        b: u32,
        scale: u16,
    },
    /// 64-bit arithmetic that needs no masking.
    Add {
        dst: u32,
        a: u32,
        b: u32,
    },
    AddImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    Sub {
        dst: u32,
        a: u32,
        b: u32,
    },
    Mul {
        dst: u32,
        a: u32,
        b: u32,
    },
    MulImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    Bin {
        op: BinOp,
        ty: Ty,
        dst: u32,
        a: u32,
        b: u32,
    },
    /// `imm` is sign-extended, then masked to `ty`.
    BinImm {
        op: BinOp,
        ty: Ty,
        dst: u32,
        a: u32,
        imm: i32,
    },
    Un {
        op: UnOp,
        ty: Ty,
        dst: u32,
        a: u32,
    },
    /// Division and remainder, which can fail.
    Div {
        op: BinOp,
        ty: Ty,
        dst: u32,
        a: u32,
        b: u32,
    },
    /// 64-bit division and remainder by a constant that is not zero, which cannot fail: no
    /// type or operation to look at when it runs.
    SDivImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    SRemImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    UDivImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    URemImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    DivImm {
        op: BinOp,
        ty: Ty,
        dst: u32,
        a: u32,
        imm: i32,
    },
    /// `shift`: see `shift_of`.
    Cmp {
        op: CmpOp,
        shift: u8,
        dst: u32,
        a: u32,
        b: u32,
    },
    CmpImm {
        op: CmpOp,
        shift: u8,
        dst: u32,
        a: u32,
        imm: i32,
    },
    Conv {
        op: ConvOp,
        from: Ty,
        to: Ty,
        dst: u32,
        src: u32,
    },
    /// `dst = address of global + off`
    GlobalAddr {
        dst: u32,
        global: GlobalId,
        off: i32,
    },
    ForeignAddr {
        dst: u32,
        foreign: ForeignId,
    },
    /// `dst =` the value of procedure `func`, a native address made when first taken
    /// (`Interp::proc_value`).
    ProcAddr {
        dst: u32,
        func: FuncId,
    },
    /// `dst = *(base + off)`
    Load {
        ty: Ty,
        dst: u32,
        base: u32,
        off: i32,
    },
    /// `dst = *(stack_base + off)`: always a valid address.
    LoadFrame {
        ty: Ty,
        dst: u32,
        off: u32,
    },
    Store {
        ty: Ty,
        base: u32,
        off: i32,
        value: u32,
    },
    StoreFrame {
        ty: Ty,
        off: u32,
        value: u32,
    },
    // The loads and stores of the common widths, which the code above is turned into when
    // `build` is done (`specialize`): no second dispatch on the type.
    Load8 {
        dst: u32,
        base: u32,
        off: i32,
    },
    Load32 {
        dst: u32,
        base: u32,
        off: i32,
    },
    Load64 {
        dst: u32,
        base: u32,
        off: i32,
    },
    LoadFrame8 {
        dst: u32,
        off: u32,
    },
    LoadFrame32 {
        dst: u32,
        off: u32,
    },
    LoadFrame64 {
        dst: u32,
        off: u32,
    },
    Store8 {
        base: u32,
        off: i32,
        value: u32,
    },
    Store32 {
        base: u32,
        off: i32,
        value: u32,
    },
    Store64 {
        base: u32,
        off: i32,
        value: u32,
    },
    StoreFrame8 {
        off: u32,
        value: u32,
    },
    StoreFrame32 {
        off: u32,
        value: u32,
    },
    StoreFrame64 {
        off: u32,
        value: u32,
    },
    /// Stores of a constant (`imm` sign-extended; the store keeps the low bytes).
    StoreImm {
        ty: Ty,
        base: u32,
        off: i32,
        imm: i32,
    },
    StoreFrameImm {
        ty: Ty,
        off: u32,
        imm: i32,
    },
    Copy {
        dst: u32,
        src: u32,
        size: u32,
    },
    Zero {
        dst: u32,
        size: u32,
    },
    /// The `Memcpy` intrinsic: `len` bytes from `src` to `dst` (they may overlap).
    MemCopy {
        dst: u32,
        src: u32,
        len: u32,
    },
    /// The `Memset` intrinsic: `len` bytes of `value`'s low byte at `dst`.
    MemSet {
        dst: u32,
        value: u32,
        len: u32,
    },
    Loc {
        file: u32,
        line: u32,
        col: u32,
    },
    /// Call of a procedure by name. `at` indexes `Code::pool`: the call's location (an index
    /// into `Code::locs`, or `NO_LOC`), the `nargs` argument registers, then the `nrets`
    /// registers that take the results.
    Call {
        callee: u32,
        at: u32,
        nargs: u16,
        nrets: u16,
    },
    /// Call through the procedure value in `target`. `at` is as for `Call`, followed by the
    /// block and index of the IR call, which has the signature, and the halves of its
    /// `packed_widths`.
    CallPointer {
        target: u32,
        at: u32,
        nargs: u16,
        nrets: u16,
    },
    /// An `s128` or `u128` operation that works on the numbers in memory without a call to the
    /// intrinsic: its operands are `nargs` registers at `at` of the pool, then the result's when
    /// `has_result`.
    WideInt {
        op: ir::WideIntOp,
        signed: bool,
        has_result: bool,
        nargs: u8,
        at: u32,
    },
    /// `Intrinsic::BoundsCheck` of `index` against `count`.
    BoundsCheck {
        index: u32,
        count: u32,
    },
    // Two ops run in one dispatch (`fuse`): the op's own work, then that of the op after it,
    // which stays in place for jumps that land on it. Named after the pair.
    BoundsThenAddScaled {
        index: u32,
        count: u32,
    },
    LoadFrame64ThenAddScaled {
        dst: u32,
        off: u32,
    },
    Load64ThenLoad64 {
        dst: u32,
        base: u32,
        off: i32,
    },
    AddScaledThenLoad8 {
        dst: u32,
        a: u32,
        b: u32,
        scale: u16,
    },
    BoundsThenLoadFrame64 {
        index: u32,
        count: u32,
    },
    LoadFrame64ThenBounds {
        dst: u32,
        off: u32,
    },
    AddImmThenAddImm {
        dst: u32,
        a: u32,
        imm: i32,
    },
    /// Run IR instruction `inst` of block `block` (other calls and intrinsics, oversized
    /// operands).
    Ir {
        block: u32,
        inst: u32,
        /// Where it runs, as for `Call`.
        loc: u32,
    },
    // Block endings. Targets are op indices; a block that ends by running into the next one
    // has no ending op for it.
    Jump {
        target: u32,
    },
    /// Go to `target` when the condition is `sense`, else on to the next op.
    Branch {
        cond: u32,
        sense: bool,
        target: u32,
    },
    /// `Branch` on a comparison. `shift`: see `shift_of`.
    BranchCmp {
        op: CmpOp,
        shift: u8,
        sense: bool,
        a: u32,
        b: u32,
        target: u32,
    },
    BranchCmpImm {
        op: CmpOp,
        shift: u8,
        sense: bool,
        a: u32,
        imm: i32,
        target: u32,
    },
    /// Branch when `a & mask` is nonzero (`sense` true) or zero (false). `mask` is sign-extended.
    BranchTest {
        sense: bool,
        a: u32,
        mask: i32,
        target: u32,
    },
    Ret0,
    Ret1 {
        src: u32,
    },
    /// Return the `n` registers at `Code::pool[at..]`.
    RetN {
        at: u32,
        n: u32,
    },
    /// The start of a statement, in the debug form only (`Interp::debug_line`): where a
    /// breakpoint or a step may stop. Reads and writes nothing else. `first`: no statement
    /// before this one in its block started on the same line, so a line breakpoint or a step by
    /// line stops here.
    Line {
        file: u32,
        line: u32,
        col: u32,
        first: bool,
    },
    /// The ending of IR block `block` that has no op of its own (a switch, or unreachable).
    Term {
        block: u32,
    },
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Op>() == 16);

#[derive(Debug)]
pub(in crate::interp) struct CodeBlock {
    /// The first op, and one past the last (the ending included).
    pub start: u32,
    pub end: u32,
    /// The location in effect at the first op (`Code::loc_at`), found once when the code is
    /// made: a run that watches blocks reads it on every entry.
    pub loc: Option<(u32, u32, u32)>,
}

/// A procedure ready to run, plus what identifies the IR it was made from.
#[derive(Debug)]
pub(in crate::interp) struct Code {
    pub ops: Vec<Op>,
    pub blocks: Vec<CodeBlock>,
    /// For each op, its block's index plus one if it starts that block, else 0: how a run that
    /// watches blocks (`Interp::watches_blocks`) notices entering one.
    pub block_at: Vec<u32>,
    /// Register lists of calls and returns (`Op::Call`, `Op::RetN`).
    pub pool: Vec<u32>,
    /// The source locations the code runs at (file, line, column).
    pub locs: Vec<(u32, u32, u32)>,
    /// Where each starts to apply: `(op, index into locs)`, in op order. A location holds until
    /// the next one, also across blocks (`loc_at`).
    pub loc_marks: Vec<(u32, u32)>,
    /// Registers a frame needs: the IR's values, and room for the most results returned.
    pub regs: usize,
    /// The register of each IR value, for the ops that name them (`Op::Ir`, `Op::Term`); empty
    /// when every value has the register of its number.
    pub value_regs: Vec<u32>,
    /// Whether values that are never needed together may have one register.
    pub shares_registers: bool,
    /// `(blocks pointer, block count, value count, slot count)` of the source `Func`: a
    /// procedure replaced or rewritten since gets new code (see `Interp::frame`).
    pub source: (usize, usize, usize, usize),
}

/// The registers of a running procedure by the number of the IR value each holds, for what runs
/// an instruction of the IR.
pub(in crate::interp) struct Values<'a> {
    pub regs: &'a mut [u64],
    pub code: &'a Code,
}

impl std::ops::Index<usize> for Values<'_> {
    type Output = u64;

    fn index(&self, value: usize) -> &u64 {
        &self.regs[self.code.value_reg(value as u32) as usize]
    }
}

impl std::ops::IndexMut<usize> for Values<'_> {
    fn index_mut(&mut self, value: usize) -> &mut u64 {
        &mut self.regs[self.code.value_reg(value as u32) as usize]
    }
}

/// The dispatch loop's place in a procedure's ops, kept as a pointer so fetching an op neither
/// indexes nor reloads the array. It is the one pointer a running op needs, so the compiler has
/// a register for it across the calls ops make. The loop never runs past the end: `build` ends
/// every block with an op that leaves it (a jump, a return...), so running on from one op to the
/// next stays inside `ops`, and every jump target is an op index.
#[derive(Clone, Copy)]
pub(in crate::interp) struct Cursor<'a> {
    first: *const Op,
    /// The op that runs, or the one before the target of a jump that has just run.
    op: *const Op,
    ops: std::marker::PhantomData<&'a [Op]>,
}

#[allow(
    unsafe_code,
    reason = "the dispatch loop's per-op bounds check, which `build` makes redundant"
)]
impl<'a> Cursor<'a> {
    #[inline(always)]
    pub(in crate::interp) fn new(ops: &'a [Op], at: usize) -> Self {
        let first = ops.as_ptr();

        Self {
            first,
            // A start past the end would be a bug in whoever saved it, so it is checked.
            op: ops[at..].as_ptr(),
            ops: std::marker::PhantomData,
        }
    }

    /// The op at the cursor.
    #[inline(always)]
    pub(in crate::interp) fn op(&self) -> &'a Op {
        // SAFETY: see the type.
        unsafe { &*self.op }
    }

    /// Steps to the next op and returns it: the second of a pair (`fuse`).
    #[inline(always)]
    pub(in crate::interp) fn second(&mut self) -> &'a Op {
        self.advance();
        self.op()
    }

    #[inline(always)]
    pub(in crate::interp) fn advance(&mut self) {
        // Wrapping, as the op before a jump to op 0 is not in the array.
        self.op = self.op.wrapping_add(1);
    }

    /// Makes op `target`, a jump's, the one the next `advance` steps to: whether that is
    /// backwards from `from` (`place`).
    #[inline(always)]
    pub(in crate::interp) fn jump(&mut self, target: usize, from: *const Op) -> bool {
        let to = self.first.wrapping_add(target);

        self.op = to.wrapping_sub(1);
        to <= from
    }

    /// Where the op at the cursor is, for `index_of` and `jump`.
    #[inline(always)]
    pub(in crate::interp) fn place(&self) -> *const Op {
        self.op
    }

    /// The index of the op at `place`.
    #[inline(always)]
    pub(in crate::interp) fn index_of(&self, place: *const Op) -> usize {
        (place.addr() - self.first.addr()) / size_of::<Op>()
    }

    /// The index of the op at the cursor.
    #[inline(always)]
    pub(in crate::interp) fn index(&self) -> usize {
        self.index_of(self.op)
    }

    /// The index of the op the next `advance` steps to.
    #[inline(always)]
    pub(in crate::interp) fn next_index(&self) -> usize {
        self.index_of(self.op.wrapping_add(1))
    }
}

impl Code {
    /// The location in effect at `op`: the last one set at or before it, if any.
    pub(in crate::interp) fn loc_at(&self, op: usize) -> Option<(u32, u32, u32)> {
        let n = self.loc_marks.partition_point(|&(at, _)| at as usize <= op);
        let (_, loc) = *self.loc_marks.get(n.checked_sub(1)?)?;

        Some(self.locs[loc as usize])
    }

    /// The register of the IR value numbered `value`.
    pub(in crate::interp) fn value_reg(&self, value: u32) -> u32 {
        self.value_regs
            .get(value as usize)
            .copied()
            .unwrap_or(value)
    }

    /// The op at the host address `address`, when one starts there.
    pub(in crate::interp) fn op_at(&self, address: u64) -> Option<usize> {
        let from = address.checked_sub(self.ops.as_ptr().addr() as u64)?;
        let size = size_of::<Op>() as u64;
        let op = (from / size) as usize;

        (from % size == 0 && op < self.ops.len()).then_some(op)
    }

    /// The registers that take the results of the call at `op` (an `Op::Call` or
    /// `Op::CallPointer`, or an `Op::Ir` running a call instruction of `func`).
    pub(in crate::interp) fn call_results(&self, func: &ir::Func, op: usize) -> Vec<u32> {
        match self.ops[op] {
            Op::Call {
                at,
                nargs,
                nrets,
                ..
            }
            | Op::CallPointer {
                at,
                nargs,
                nrets,
                ..
            } => {
                let from = (at + 1 + nargs as u32) as usize;
                self.pool[from..from + nrets as usize].to_vec()
            }
            Op::Ir {
                block,
                inst,
                ..
            } => match &func.blocks[block as usize].insts[inst as usize] {
                Inst::Call(call) => call.results.iter().map(|r| self.value_reg(r.0)).collect(),
                _ => unreachable!("a frame suspends in a call"),
            },
            _ => unreachable!("a frame suspends in a call"),
        }
    }
}
