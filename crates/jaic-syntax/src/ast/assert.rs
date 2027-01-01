//! An `#assert` and its condition, which the parser may leave to be parsed on first use.
use structeq::StructEq;

use super::{BinOp, Expr, ExprKind, Span};
use crate::intern::Sym;
use crate::parser::DeferredValue;

#[derive(Clone, Debug, StructEq)]
#[struct_eq(crate::parser::Compare)]
pub struct AssertStmt {
    pub cond: AssertCond,
    pub message: Option<Expr>,
    /// The values for the `%` slots of `message`.
    pub args: Vec<Expr>,
}

/// The condition of an [`AssertStmt`]. It reads as the expression it is. A
/// library file's parse leaves a check of a type's layout (`#assert(size_of(T) == 8);`) to be
/// parsed the first time the condition is read.
///
/// ```
/// use jaic_syntax::ast::StmtKind;
/// use jaic_syntax::parser::{PlatformTarget, parse_file_for_target};
/// use jaic_syntax::source::FileId;
///
/// let target = PlatformTarget {
///     os: "LINUX",
///     cpu: "X64",
///     architecture: "X64",
/// };
/// let text = "#assert(size_of(Point) == 8);".into();
/// let file = parse_file_for_target(FileId(0), &text, target).unwrap();
/// let StmtKind::Assert(assert) = &file.stmts[0].kind else {
///     unreachable!()
/// };
///
/// assert_eq!(assert.cond.measured_type().unwrap().as_str(), "Point");
/// assert!(assert.cond.is_pending());
/// assert!(assert.cond.parens.is_some());
/// assert!(!assert.cond.is_pending());
/// ```
#[derive(Clone)]
pub struct AssertCond(Cond);

#[derive(Clone)]
enum Cond {
    Parsed(Expr),
    /// Text `lexer::skip::layout_check` accepts, which parses.
    Deferred(DeferredValue),
}

impl From<Expr> for AssertCond {
    fn from(cond: Expr) -> Self {
        Self(Cond::Parsed(cond))
    }
}

impl std::ops::Deref for AssertCond {
    type Target = Expr;

    fn deref(&self) -> &Expr {
        match &self.0 {
            Cond::Parsed(cond) => cond,
            Cond::Deferred(deferred) => match &deferred.parsed().value {
                Some(cond) => cond,
                None => unreachable!("a layout check is left for later only when it parses"),
            },
        }
    }
}

impl std::fmt::Debug for AssertCond {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

/// Two conditions are equal when they read the same. Compared by [`crate::parser::same_ranges`],
/// two still waiting are equal when they are in the same place and state, and neither is parsed.
impl StructEq<crate::parser::Compare> for AssertCond {
    fn struct_eq(&self, other: &Self, cx: &crate::parser::Compare) -> bool {
        if let (Cond::Deferred(a), Cond::Deferred(b)) = (&self.0, &other.0) {
            if a.reads_as(b) {
                return true;
            }

            if !cx.read_deferred {
                return a.parts() == b.parts();
            }
        }

        (**self).struct_eq(&**other, cx)
    }
}

impl AssertCond {
    pub(crate) fn deferred(cond: DeferredValue) -> Self {
        Self(Cond::Deferred(cond))
    }

    /// The condition for editing, parsed now if the parser deferred it.
    pub fn get_mut(&mut self) -> &mut Expr {
        if let Cond::Deferred(_) = &self.0 {
            self.0 = Cond::Parsed((**self).clone());
        }

        match &mut self.0 {
            Cond::Parsed(cond) => cond,
            Cond::Deferred(_) => unreachable!("made parsed above"),
        }
    }

    /// Whether the condition is still waiting to be parsed.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.pending().is_some()
    }

    /// The deferred condition still waiting to be parsed, if that is what this is.
    pub(crate) fn pending(&self) -> Option<&DeferredValue> {
        match &self.0 {
            Cond::Deferred(deferred) if !deferred.is_parsed() => Some(deferred),
            _ => None,
        }
    }

    /// Where the condition is written. Never parses a deferred one.
    #[must_use]
    pub fn written_at(&self) -> Span {
        match &self.0 {
            Cond::Parsed(cond) => cond.span,
            Cond::Deferred(deferred) => deferred.span(),
        }
    }

    /// The type the condition measures, when it is a check of a type's layout: `size_of(T) == 8`,
    /// `align_of(T) == 8`, `offset_of(T, "a") == 0` or `offset_of(T.a) == 0`. Never parses a
    /// deferred condition.
    #[must_use]
    pub fn measured_type(&self) -> Option<Sym> {
        if let Some(pending) = self.pending() {
            return Some(Sym::intern(crate::lexer::skip::measured_type(
                pending.text(),
            )));
        }

        let ExprKind::Binary(BinOp::Eq, lhs, rhs) = &self.kind else {
            return None;
        };
        let (
            ExprKind::Call {
                callee,
                args,
                ..
            },
            ExprKind::Int(..),
        ) = (&lhs.kind, &rhs.kind)
        else {
            return None;
        };
        let ExprKind::Ident(function, _) = &callee.kind else {
            return None;
        };

        if !matches!(function.as_str(), "size_of" | "align_of" | "offset_of") {
            return None;
        }

        match &args.first()?.value.kind {
            ExprKind::Ident(name, _) => Some(*name),
            ExprKind::Member(base, ..) => match &base.kind {
                ExprKind::Ident(name, _) => Some(*name),
                _ => None,
            },
            _ => None,
        }
    }
}
