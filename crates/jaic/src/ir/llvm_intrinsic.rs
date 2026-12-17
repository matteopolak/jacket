//! The `#intrinsic "llvm.*"` procedures the native backends lower themselves.
//!
//! A backend that hands the symbol to LLVM needs none of this. The others resolve the name once,
//! with [`LlvmIntrinsic::parse`], and `match` the result: a name that does not resolve is not
//! supported, and a new variant is a compile error in every backend that does not handle it.

/// An `llvm.<op>.<type>` intrinsic with a lowering of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LlvmIntrinsic {
    /// `llvm.trap`.
    Trap,
    /// `llvm.debugtrap`.
    DebugTrap,
    /// `llvm.sqrt.f32` and `.f64`.
    Sqrt,
    Floor,
    Ceil,
    Trunc,
    FAbs,
    /// `llvm.nearbyint`, `llvm.rint` and `llvm.roundeven`: round to nearest, ties to even, in
    /// the default rounding mode.
    Nearest,
    /// `llvm.ctpop.i<N>`.
    CtPop,
    /// `llvm.bitreverse.i<N>`.
    BitReverse,
    /// `llvm.bswap.i<N>`.
    ByteSwap,
}

impl LlvmIntrinsic {
    /// The operation `symbol` (`llvm.sqrt.f64`) names, or `None` when no backend lowers it
    /// itself.
    pub fn parse(symbol: &str) -> Option<LlvmIntrinsic> {
        let name = symbol.strip_prefix("llvm.")?;
        let (op, ty) = name.rsplit_once('.').unwrap_or((name, ""));
        let float = matches!(ty, "f32" | "f64");

        Some(match op {
            "trap" if ty.is_empty() => LlvmIntrinsic::Trap,
            "debugtrap" if ty.is_empty() => LlvmIntrinsic::DebugTrap,
            "ctpop" if ty.starts_with('i') => LlvmIntrinsic::CtPop,
            "bitreverse" if ty.starts_with('i') => LlvmIntrinsic::BitReverse,
            "bswap" if ty.starts_with('i') => LlvmIntrinsic::ByteSwap,
            "sqrt" if float => LlvmIntrinsic::Sqrt,
            "floor" if float => LlvmIntrinsic::Floor,
            "ceil" if float => LlvmIntrinsic::Ceil,
            "trunc" if float => LlvmIntrinsic::Trunc,
            "fabs" if float => LlvmIntrinsic::FAbs,
            "nearbyint" | "rint" | "roundeven" if float => LlvmIntrinsic::Nearest,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::LlvmIntrinsic::{self, *};

    #[test]
    fn names_resolve_to_their_operation() {
        let cases = [
            ("llvm.trap", Trap),
            ("llvm.debugtrap", DebugTrap),
            ("llvm.sqrt.f64", Sqrt),
            ("llvm.sqrt.f32", Sqrt),
            ("llvm.floor.f64", Floor),
            ("llvm.ceil.f32", Ceil),
            ("llvm.trunc.f64", Trunc),
            ("llvm.fabs.f64", FAbs),
            ("llvm.nearbyint.f64", Nearest),
            ("llvm.rint.f32", Nearest),
            ("llvm.roundeven.f64", Nearest),
            ("llvm.ctpop.i32", CtPop),
            ("llvm.ctpop.i64", CtPop),
            ("llvm.bitreverse.i64", BitReverse),
            ("llvm.bswap.i32", ByteSwap),
        ];

        for (name, op) in cases {
            assert_eq!(LlvmIntrinsic::parse(name), Some(op), "{name}");
        }
    }

    #[test]
    fn other_names_do_not_resolve() {
        for name in [
            "llvm.sqrt.i32",
            "llvm.sqrt",
            "llvm.bswap.f32",
            "llvm.ctlz.i32", // its flag is an `i1`, which no Jai type declares
            "llvm.trap.x",
            "llvm.ctpop.f32",
            "sqrt.f64",
            "memcpy",
        ] {
            assert_eq!(LlvmIntrinsic::parse(name), None, "{name}");
        }
    }
}
