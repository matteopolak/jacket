//! Lane operations run as one step or one vector instruction.
//!
//! The SIMD module (`stdlib/Extensions/SIMD`) writes each vector operation as a loop over the
//! lanes. Sema reads from the body of such a procedure which operation it is, a [`LaneSpec`]
//! (`sema/procs/lanes.rs`). The interpreter runs a call of it as that operation, over the vectors
//! in memory, without entering the procedure. For a backend that has the operation
//! ([`VectorOps`]) the procedure's body becomes one [`Inst::Vector`]; every other backend
//! compiles the loop. With debug information a program's own procedure keeps its loop.
//!
//! ```
//! use jaic::ir::{LaneKind, LaneOp, LaneSpec};
//!
//! let spec = LaneSpec::new(LaneOp::Eq, LaneKind::Unsigned, 1, 16, false).unwrap();
//!
//! assert_eq!(spec.bytes(), 16);
//! assert!(LaneSpec::new(LaneOp::Eq, LaneKind::Float, 2, 8, false).is_none());
//! assert!(LaneSpec::new(LaneOp::ToBits, LaneKind::Unsigned, 1, 16, false).is_none());
//! ```

use super::{Block, Func, Inst, Term, Val};

/// What one lane holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub enum LaneKind {
    Unsigned,
    Signed,
    Float,
}

/// What an operation does to its lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub enum LaneOp {
    /// Every lane of the result is the scalar argument.
    Splat,
    /// Wrapping `+`, `-` and `*` of integers, IEEE ones of floats.
    Add,
    Sub,
    Mul,
    /// The lane of `a` where `a < b` (`min`) or `a > b` (`max`), else the lane of `b`.
    Min,
    Max,
    /// Bitwise operations of integer lanes; masks use them too.
    And,
    Or,
    Xor,
    /// Every bit of every lane flipped.
    Not,
    /// Comparisons, giving a mask: lanes of all ones where the comparison held, else zeros.
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Bit `i` of the result is the low bit of mask lane `i` (not for bytes in sixteens or more).
    ToBits,
    /// The bitwise or (`ReduceOr`) or and (`ReduceAnd`) of all the 64-bit words of a mask,
    /// which `any`, `all` and `none` test.
    ReduceOr,
    ReduceAnd,
}

impl LaneOp {
    /// Every operation, in declaration order: the index `LaneSpec::pack` stores.
    const ALL: [LaneOp; 19] = [
        LaneOp::Splat,
        LaneOp::Add,
        LaneOp::Sub,
        LaneOp::Mul,
        LaneOp::Min,
        LaneOp::Max,
        LaneOp::And,
        LaneOp::Or,
        LaneOp::Xor,
        LaneOp::Not,
        LaneOp::Eq,
        LaneOp::Ne,
        LaneOp::Lt,
        LaneOp::Le,
        LaneOp::Gt,
        LaneOp::Ge,
        LaneOp::ToBits,
        LaneOp::ReduceOr,
        LaneOp::ReduceAnd,
    ];
}

/// Which operation a procedure is, and on what lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub struct LaneSpec {
    pub op: LaneOp,
    pub kind: LaneKind,
    /// Bytes per lane: 1, 2, 4 or 8 (4 or 8 for floats).
    pub size: u8,
    /// Lanes per vector.
    pub count: u8,
    /// The second operand is one scalar value, not a vector.
    pub scalar: bool,
}

impl LaneSpec {
    /// The spec for lanes of `size` bytes, or `None` when that is not a lane the operations know.
    pub fn new(op: LaneOp, kind: LaneKind, size: u8, count: u8, scalar: bool) -> Option<Self> {
        let size_ok = match kind {
            LaneKind::Float => matches!(size, 4 | 8),
            _ => matches!(size, 1 | 2 | 4 | 8),
        };
        let count_ok = count.is_power_of_two() && u32::from(count) * u32::from(size) <= 64;
        // Only a binary operation takes a scalar. `min` and `max` have no scalar form.
        let scalar_ok = !scalar
            || matches!(
                op,
                LaneOp::Add
                    | LaneOp::Sub
                    | LaneOp::Mul
                    | LaneOp::And
                    | LaneOp::Or
                    | LaneOp::Xor
                    | LaneOp::Eq
                    | LaneOp::Ne
                    | LaneOp::Lt
                    | LaneOp::Le
                    | LaneOp::Gt
                    | LaneOp::Ge
            );
        let kind_ok = match op {
            LaneOp::And | LaneOp::Or | LaneOp::Xor | LaneOp::Not => kind != LaneKind::Float,
            // Bytes in sixteens and more pack their top bits (the `sign_mask` intrinsic's job).
            LaneOp::ToBits => !(size == 1 && count >= 16),
            _ => true,
        };

        (size_ok && count_ok && scalar_ok && kind_ok).then_some(Self {
            op,
            kind,
            size,
            count,
            scalar,
        })
    }

    /// The spec in a `u32`, for the interpreter's table of host-answered procedures.
    ///
    /// ```
    /// use jaic::ir::{LaneKind, LaneOp, LaneSpec};
    ///
    /// let spec = LaneSpec::new(LaneOp::Lt, LaneKind::Signed, 4, 8, true).unwrap();
    ///
    /// assert_eq!(LaneSpec::unpack(spec.pack()), spec);
    /// ```
    pub fn pack(self) -> u32 {
        let op = LaneOp::ALL
            .iter()
            .position(|&o| o == self.op)
            .expect("every operation is listed");
        let kind = match self.kind {
            LaneKind::Unsigned => 0,
            LaneKind::Signed => 1,
            LaneKind::Float => 2,
        };

        op as u32
            | kind << 8
            | u32::from(self.scalar) << 10
            | u32::from(self.size) << 16
            | u32::from(self.count) << 24
    }

    /// The spec `pack` made.
    pub fn unpack(bits: u32) -> Self {
        let kind = match (bits >> 8) & 3 {
            0 => LaneKind::Unsigned,
            1 => LaneKind::Signed,
            _ => LaneKind::Float,
        };

        Self {
            op: LaneOp::ALL[(bits & 0xff) as usize],
            kind,
            size: (bits >> 16) as u8,
            count: (bits >> 24) as u8,
            scalar: bits & (1 << 10) != 0,
        }
    }

    /// The bytes of one vector.
    pub fn bytes(&self) -> usize {
        usize::from(self.size) * usize::from(self.count)
    }

    /// How many of the call's arguments are addresses of vectors read, then whether a scalar
    /// follows, then whether the result is written through an address (every operation but
    /// the ones that return an integer).
    pub fn operands(&self) -> (usize, bool, bool) {
        let vectors = match self.op {
            LaneOp::Splat => 0,
            LaneOp::Not | LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => 1,
            _ if self.scalar => 1,
            _ => 2,
        };
        let scalar = self.scalar || self.op == LaneOp::Splat;
        let to_memory = !matches!(
            self.op,
            LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd
        );

        (vectors, scalar, to_memory)
    }
}

/// A procedure that is one loop over lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaneProc {
    pub func: super::FuncId,
    pub spec: LaneSpec,
    /// The procedure is the standard library's.
    pub library: bool,
}

/// Which vector operations a backend lowers itself (`Inst::Vector`). A procedure whose
/// operation is not among them is compiled as the loop it is written as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VectorOps {
    #[default]
    None,
    /// Every element-wise operation on vectors of four bytes or more, in pieces of 16.
    Pieces,
    /// Every element-wise operation.
    All,
}

impl VectorOps {
    /// Whether the backend has an instruction for `spec`. Reductions (`to_bits`, the or and
    /// the and of a mask) are loops everywhere.
    pub fn has(self, spec: LaneSpec) -> bool {
        let (_, _, to_memory) = spec.operands();

        match self {
            VectorOps::None => false,
            VectorOps::Pieces => to_memory && spec.bytes() >= 4,
            VectorOps::All => to_memory,
        }
    }
}

/// Makes the body of `func`, the loop over lanes `spec` describes, the one `Inst::Vector` that
/// does the same. The operands are the last parameters, as the interpreter takes them: the
/// vectors read, or the scalar of a splat, then where the result goes.
pub(crate) fn use_vector_op(func: &mut Func, spec: LaneSpec) {
    let (vectors, scalar, to_memory) = spec.operands();
    let operands = vectors + usize::from(scalar) + usize::from(to_memory);
    let params = func.sig.params.len();

    if !to_memory || params < operands {
        return;
    }

    let first = params - operands;
    let param = |i: usize| Val(u32::try_from(first + i).unwrap_or(u32::MAX));
    let a = param(0);
    let b = if vectors + usize::from(scalar) > 1 {
        param(1)
    } else {
        a
    };
    // The line the loop is on, for a debugger and a stack trace.
    let line = func
        .blocks
        .iter()
        .flat_map(|block| &block.insts)
        .find(|inst| matches!(inst, Inst::Loc { .. }))
        .cloned();
    let mut insts: Vec<Inst> = line.into_iter().collect();

    insts.push(Inst::Vector {
        spec,
        dst: param(operands - 1),
        a,
        b,
    });
    func.blocks = vec![Block::new(insts, Term::Ret(Vec::new()))];
    func.vals.truncate(params);
    func.slots.clear();
    func.check_failures.clear();

    if let Some(debug) = &mut func.debug {
        debug.vars.retain(|v| (v.addr.0 as usize) < params);
    }
}
