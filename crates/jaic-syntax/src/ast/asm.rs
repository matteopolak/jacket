//! Inline assembly nodes.
use structeq::StructEq;

use super::{Expr, Ident};
use crate::source::Span;

/// `#asm FEATURE, FEATURE { item; item; ... }`
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmBlock {
    /// Feature-set modifiers written between `#asm` and `{` (`AVX, AVX2`).
    pub features: Vec<Ident>,
    pub items: Vec<AsmItem>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum AsmItem {
    Inst(AsmInst),
    /// `x: gpr;`, `t: gpr === a;` or `x === a;`
    Decl(AsmDecl),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmInst {
    /// Mnemonic as written, including a `lock_` / `rep_` prefix.
    pub mnemonic: Ident,
    /// `.q`, `.64` or `?T` operand size.
    pub size: Option<AsmSize>,
    pub operands: Vec<AsmOperand>,
    /// EVEX decorations: `{k}` masking (`v: &* mask`) and SAE / rounding (`v !z`).
    pub evex: AsmEvex,
    pub span: Span,
}

#[derive(Clone, Debug, StructEq, Default)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmEvex {
    /// `&` (merging) or `&*` (zeroing, `true`) with the mask register operand.
    pub mask: Option<(Box<AsmOperand>, bool)>,
    /// `!` / `!n` / `!d` / `!u` / `!z`: the mode letter, or `None` for plain SAE.
    pub round: Option<Option<char>>,
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum AsmSize {
    /// `.b` `.w` `.d` `.q` `.8` `.16` `.32` `.64` `.x` `.y` `.z`
    Suffix(Ident),
    /// `?T` or `?BITS`: a type, or a constant number of bits.
    Dynamic(Box<Expr>),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum AsmOperand {
    /// A variable or constant expression (`count`, `17`, `-127`, `*x`).
    Value(Expr),
    /// `[base + index*scale + disp]`
    Mem(AsmMem),
    /// `name:` / `name: gpr` / `name: gpr === a` declared at its first use.
    Decl(AsmDecl),
    /// `lsl 3`, the shift an arm64 instruction applies to the operand before it.
    Shift(Ident, Expr),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmDecl {
    pub name: Ident,
    /// False for a pin of an existing variable (`x === a`).
    pub colon: bool,
    /// Register class (`gpr`, `vec`, ...); `gpr` when omitted.
    pub class: Option<Ident>,
    /// `=== a` / `=== 15`: register pinning (ignored: registers are not modeled).
    pub pin: Option<AsmPin>,
}

#[derive(Clone, Copy, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub enum AsmPin {
    /// A named register: `=== a`.
    Name(Ident),
    /// A register number: `=== 15`.
    Index(u128),
}

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmMem {
    pub terms: Vec<AsmMemTerm>,
    /// `[mem]!`: EVEX broadcast of a single element.
    pub broadcast: bool,
    pub span: Span,
}

/// One `+ value` / `- value` / `+ value*scale` term of a memory operand.
#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AsmMemTerm {
    pub negate: bool,
    pub value: Expr,
    pub scale: Option<Expr>,
}
