//! Where a constant operand came from, which decides how it converts where it meets another type.
use super::{Arc, Compiler, EntityId, Result, ScopeId, Sym, Value};
use crate::ast;
use crate::ast::ExprKind as E;
use crate::sema::scope::EntityKind;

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
    /// The same, declared as a decimal number: its bits are wanted only by an explicit cast.
    /// Holds the name, which a range error gives.
    NamedDecimal(Sym),
    /// An untyped integer with a type of its own, computed by compile-time code or written on
    /// the parameter it was given to: a literal takes that type where the two meet
    /// (`join_untyped`).
    Run,
    /// The same, read by name.
    NamedRun,
    /// An untyped `s64` computed from a constant with the high bit set, whose arithmetic on the
    /// numbers written gives this instead (see `binary::high_bit`).
    Unsigned(Written),
}

/// A second number, by its place in `TypeState::written`: an `i128` here would grow every operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written(pub u32);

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
            | Origin::NamedRun
            | Origin::Unsigned(_) => true,
            Origin::Computed | Origin::Run | Origin::NamedDecimal(_) => false,
        }
    }

    /// As `bit_pattern`, for an explicit `cast`, which asks for the bits of any named constant.
    pub fn cast_bit_pattern(self) -> bool {
        matches!(self, Origin::NamedDecimal(_)) || self.bit_pattern()
    }

    pub fn is_complement(self) -> bool {
        matches!(self, Origin::Complement | Origin::NamedComplement)
    }

    /// A decimal literal with a point (`16777217.0`): the digits written are the digits meant.
    pub fn decimal_fraction(self) -> bool {
        self == Origin::Literal(ast::Spelling::Fractional)
    }
}

impl Compiler {
    /// What a name of the constant `id` says about how its `value` was written.
    pub(super) fn constant_origin(&mut self, id: EntityId, value: &Value) -> Result<Origin> {
        let entity = self.entity(id);

        Ok(if entity.own_type {
            Origin::Run
        } else if let Some(n) = entity.written {
            Origin::Unsigned(self.ty.written.add(n))
        } else if entity.complement {
            Origin::NamedComplement
        } else if entity.untyped_const
            && matches!(value, Value::Int(0..))
            && self.written_in_decimal(id)?
        {
            Origin::NamedDecimal(self.entity(id).name)
        } else {
            Origin::Computed
        })
    }

    /// Whether the declared constant `id` is a number: decimal literals, arithmetic on them and
    /// names of such constants. Anything else (hex, binary, shifts, bit operators, `#char`) says
    /// which bits it holds.
    fn written_in_decimal(&mut self, id: EntityId) -> Result<bool> {
        // Remembered: a constant that names another twice would otherwise double the walk at
        // every level.
        if let Some(&known) = self.caches.decimal_constants.get(&id) {
            return Ok(known);
        }

        let known = self.declared_in_decimal(id)?;

        self.caches.decimal_constants.insert(id, known);
        Ok(known)
    }

    fn declared_in_decimal(&mut self, id: EntityId) -> Result<bool> {
        let entity = self.entity(id);
        let EntityKind::Decl {
            decl,
            index,
        } = &entity.kind
        else {
            return Ok(false);
        };
        let (decl, index, home) = (Arc::clone(decl), *index, entity.home);
        let value = match index {
            0 => decl.value.get(),
            _ => decl.extra_values().get(index - 1),
        };

        match value {
            Some(value) => self.decimal_expr(home, value),
            None => Ok(false),
        }
    }

    fn decimal_expr(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<bool> {
        Ok(match &expr.kind {
            E::Int(_, spelling) => *spelling == ast::Spelling::Decimal,
            E::Unary(ast::UnOp::Neg, inner) => self.decimal_expr(scope, inner)?,
            E::Binary(
                ast::BinOp::Add
                | ast::BinOp::Sub
                | ast::BinOp::Mul
                | ast::BinOp::Div
                | ast::BinOp::Rem,
                lhs,
                rhs,
            ) => self.decimal_expr(scope, lhs)? && self.decimal_expr(scope, rhs)?,
            E::Ident(name) => match self.lookup(scope, *name)?.first() {
                Some(&named) => self.written_in_decimal(named)?,
                None => false,
            },
            _ => false,
        })
    }
}
