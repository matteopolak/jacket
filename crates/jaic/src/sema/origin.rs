//! Where a constant operand came from, which decides how it converts where it meets another type.
use crate::ast;

/// Where a numeric constant came from: what is known about how it was written. Reading the
/// source text for this would break on macro output and on constants with no text, so the
/// fact travels with the value, and folding two values yields `Computed`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// Folded or synthesised: nothing is known about its spelling.
    #[default]
    Computed,
    /// A literal, with the spelling it was parsed from.
    Literal(ast::Spelling),
    /// The complement of a constant (`~0`): all the bits of the type it meets, wherever only
    /// the repeated sign is dropped (`complement_in`).
    Complement,
    /// The same, read by name.
    NamedComplement,
    /// A `#char` literal.
    Char,
    /// A declared constant, read by name.
    Named,
    /// An untyped integer with a type of its own, computed by compile-time code or written on
    /// the parameter it was given to: a literal takes that type where the two meet
    /// (`join_untyped`).
    Run,
    /// The same, read by name.
    NamedRun,
}

impl Origin {
    /// The constant may stand for a bit pattern of the type it meets: a hex or binary literal, a
    /// complement or a named constant, which are all written to say which bits are wanted.
    pub fn bit_pattern(self) -> bool {
        match self {
            Origin::Literal(spelling) => spelling == ast::Spelling::Radix,
            Origin::Complement
            | Origin::NamedComplement
            | Origin::Char
            | Origin::Named
            | Origin::NamedRun => true,
            Origin::Computed | Origin::Run => false,
        }
    }

    pub fn is_complement(self) -> bool {
        matches!(self, Origin::Complement | Origin::NamedComplement)
    }

    /// A decimal literal with a point (`16777217.0`): the digits written are the digits meant.
    pub fn decimal_fraction(self) -> bool {
        self == Origin::Literal(ast::Spelling::Fractional)
    }
}
