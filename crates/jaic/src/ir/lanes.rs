//! Lane operations the interpreter runs as one step.
//!
//! The SIMD module (`stdlib/Extensions/SIMD`) writes each vector operation as a loop over the
//! lanes, which compiled code turns into vector instructions. A procedure with a `@Lanes("op")`
//! note also carries a [`LaneSpec`] saying which operation its loop is (the lanes come from its
//! parameter types), and the interpreter runs a call of it as that operation, over the vectors
//! in memory, without entering the procedure. Compiled code never looks at the spec: it
//! compiles the loop.
//!
//! ```
//! use jaic::ir::{LaneKind, LaneOp, LaneSpec};
//!
//! let spec = LaneSpec::new(LaneOp::Eq, LaneKind::Unsigned, 1, 16, false).unwrap();
//!
//! assert_eq!(spec.bytes(), 16);
//! assert!(LaneSpec::new(LaneOp::Eq, LaneKind::Float, 2, 8, false).is_none());
//! ```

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
    /// Bit `i` of the result is the low bit of mask lane `i`.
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

    /// The operation a `@Lanes("name")` note names.
    ///
    /// ```
    /// use jaic::ir::LaneOp;
    ///
    /// assert_eq!(LaneOp::named("reduce_or"), Some(LaneOp::ReduceOr));
    /// assert_eq!(LaneOp::named("divide"), None);
    /// ```
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "splat" => Self::Splat,
            "add" => Self::Add,
            "sub" => Self::Sub,
            "mul" => Self::Mul,
            "min" => Self::Min,
            "max" => Self::Max,
            "and" => Self::And,
            "or" => Self::Or,
            "xor" => Self::Xor,
            "not" => Self::Not,
            "eq" => Self::Eq,
            "ne" => Self::Ne,
            "lt" => Self::Lt,
            "le" => Self::Le,
            "gt" => Self::Gt,
            "ge" => Self::Ge,
            "to_bits" => Self::ToBits,
            "reduce_or" => Self::ReduceOr,
            "reduce_and" => Self::ReduceAnd,
            _ => return None,
        })
    }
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
