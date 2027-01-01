//! Suggestions that wrap an expression in what converts it: `cast(T)`, `.*`, `*` or `!= 0`.
//! One helper builds the edit, so every conversion error (an assignment, an argument, an
//! operand, an explicit cast) rewrites the code the same way. See `crates/jaic-syntax/src/diagnostics.rs`.
use super::super::TypeState;
use crate::ast::{AstId, Expr};
use crate::sema::calls::Wanted;
use crate::sema::{Compiler, Diagnostic, Span, TypeId};
use crate::source::{Applicability, Edit, SourceMap, Suggestion};
use crate::types::TypeKind;

/// What to put around an expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sema) enum Wrap {
    /// `cast(T) expr`.
    Cast(String),
    /// `expr.*`: the value a pointer points to.
    Deref,
    /// `*expr`: the address of a value.
    AddressOf,
    /// `expr != 0`: a number as a condition.
    NotZero,
}

impl Wrap {
    /// `cast(T)`.
    pub(in crate::sema) fn cast(ty: impl Into<String>) -> Self {
        Self::Cast(ty.into())
    }
}

/// Where a conversion applies. `span` is what the diagnostic points at; the written expression,
/// parentheses included, is what any edit replaces (for `(p).x` the span starts inside the
/// parentheses, and an edit over it would leave them around the wrap). A suggestion asks whether
/// the written text reads as one unit, so a prefix or postfix wrap goes around it without
/// parentheses. Both come from the expression, so the parser's reading of the tree decides, not
/// the text, and only a conversion that fails measures the tree.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Site<'a> {
    pub span: Span,
    /// The expression whose own type a conversion here becomes.
    pub converted: Option<AstId>,
    written: Written<'a>,
    /// An edit can stand for the value. False for one of several values from a single
    /// expression (`a, b = f();`): wrapping the call would not convert that value alone.
    wrappable: bool,
}

/// What a [`Site`] stands for in the source.
#[derive(Clone, Copy, Debug)]
enum Written<'a> {
    /// An expression: its extent and whether it reads as one unit come from the tree.
    Expr(&'a Expr),
    /// Text with no expression of its own; it reads as one unit when `atomic`.
    Text {
        atomic: bool,
    },
}

impl Site<'_> {
    /// A place with no expression of its own (a statement, a name): any wrap puts parentheses
    /// around what it covers.
    pub(in crate::sema) fn opaque(span: Span) -> Self {
        Self {
            span,
            converted: None,
            written: Written::Text {
                atomic: false,
            },
            wrappable: true,
        }
    }

    /// A plain name: it reads as one unit.
    pub(in crate::sema) fn name(span: Span) -> Self {
        Self {
            span,
            converted: None,
            written: Written::Text {
                atomic: true,
            },
            wrappable: true,
        }
    }

    /// The whole written expression, parentheses included.
    fn extent(&self) -> Span {
        match self.written {
            Written::Expr(e) => e.extent(),
            Written::Text {
                ..
            } => self.span,
        }
    }

    /// Whether the written text reads as one unit.
    fn atomic(&self) -> bool {
        match self.written {
            Written::Expr(e) => e.is_atomic_written(),
            Written::Text {
                atomic,
            } => atomic,
        }
    }
}

impl<'a> Site<'a> {
    /// One of the several values `e` gives (a call returning more than one): errors point at
    /// the call, and no edit is offered.
    pub(in crate::sema) fn one_of(e: &'a Expr) -> Self {
        Self {
            wrappable: false,
            converted: None,
            ..Self::from(e)
        }
    }
}

impl<'a> From<&'a Expr> for Site<'a> {
    fn from(e: &'a Expr) -> Self {
        Self {
            span: e.span,
            converted: Some(e.id),
            written: Written::Expr(e),
            wrappable: true,
        }
    }
}

impl<'a> From<&'a Box<Expr>> for Site<'a> {
    fn from(e: &'a Box<Expr>) -> Self {
        Self::from(&**e)
    }
}

/// The span of `span` without surrounding whitespace, and its text.
fn trimmed(sources: &SourceMap, span: Span) -> Option<(Span, &str)> {
    let text = sources.snippet(span);
    let body = text.trim();

    if body.is_empty() {
        return None;
    }

    let lead = text.len() - text.trim_start().len();
    let start = span.start as usize + lead;

    Some((Span::new(span.file, start, start + body.len()), body))
}

/// The expression at `span` written inside `wrap`.
pub(in crate::sema) fn wrapped_text(
    sources: &SourceMap,
    at: Site<'_>,
    wrap: &Wrap,
) -> Option<String> {
    if !at.wrappable {
        return None;
    }

    let (_, body) = trimmed(sources, at.extent())?;
    let primary = at.atomic();

    Some(match wrap {
        Wrap::Cast(ty) if primary => format!("cast({ty}) {body}"),
        Wrap::Cast(ty) => format!("cast({ty}) ({body})"),
        Wrap::Deref if primary => format!("{body}.*"),
        Wrap::Deref => format!("({body}).*"),
        Wrap::AddressOf if primary => format!("*{body}"),
        Wrap::AddressOf => format!("*({body})"),
        Wrap::NotZero if primary => format!("{body} != 0"),
        Wrap::NotZero => format!("({body}) != 0"),
    })
}

/// A suggestion that rewrites the expression at `span` into `wrap` of it, titled for the
/// `help:` line. Every wrap is a guess about what the author meant (a cast can drop bits, a
/// dereference can read a null pointer, an address needs a variable), so it is
/// [`Applicability::MaybeIncorrect`]. `None` when the expression has no source text (code
/// from a macro).
pub(in crate::sema) fn wrap_suggestion(
    sources: &SourceMap,
    title: impl Into<String>,
    site: Site<'_>,
    wrap: &Wrap,
) -> Option<Suggestion> {
    let (at, _) = trimmed(sources, site.extent())?;
    let text = wrapped_text(sources, site, wrap)?;
    let action = match wrap {
        Wrap::Cast(ty) => format!("Convert with `cast({ty})`"),
        Wrap::Deref => "Dereference with `.*`".into(),
        Wrap::AddressOf => "Take the address with `*`".into(),
        Wrap::NotZero => "Compare with `!= 0`".into(),
    };

    Some(
        Suggestion::with_edits(
            title,
            vec![Edit::Replace {
                span: at,
                text,
            }],
            Applicability::MaybeIncorrect,
        )
        .with_action(action),
    )
}

impl Compiler {
    /// `d` with the advice for converting a `from` into a `to` (see
    /// [`TypeState::conversion_hint`]), as a rewrite of the expression at `span` when it is one.
    pub(in crate::sema) fn with_conversion_hint(
        &self,
        d: Diagnostic,
        from: TypeId,
        to: TypeId,
        at: Site<'_>,
    ) -> Diagnostic {
        if let Some(suggestion) = self.as_member_suggestion(from, Wanted::Type(to)) {
            return d.with_suggestion(suggestion);
        }

        let Some((help, wrap)) = self.ty.conversion_hint(from, to) else {
            return d;
        };

        match wrap.and_then(|w| wrap_suggestion(&self.src.sources, help.clone(), at, &w)) {
            Some(suggestion) => d.with_suggestion(suggestion),
            None => d.with_help(help),
        }
    }
}

impl TypeState {
    /// How to get a `to` from a `from`, for the common mismatches with an obvious fix: the
    /// advice, and the wrap that carries it out when it is a rewrite of the expression.
    pub(in crate::sema) fn conversion_hint(
        &self,
        from: TypeId,
        to: TypeId,
    ) -> Option<(String, Option<Wrap>)> {
        let to_name = self.types.name(to);
        let kind = |t| self.types.kind(t).clone();
        let cast = || Some(Wrap::cast(to_name.clone()));

        Some(match (kind(from), kind(to)) {
            (TypeKind::Float { .. }, TypeKind::Int { .. }) => (
                format!("convert with `cast({to_name})`, which drops the fraction"),
                cast(),
            ),
            (TypeKind::Int { .. }, TypeKind::Int { .. }) => (
                format!("convert with `cast({to_name})` if every value fits"),
                cast(),
            ),
            (TypeKind::Int { .. }, TypeKind::Float { .. }) => {
                (format!("convert with `cast({to_name})`"), cast())
            }
            (TypeKind::Float { .. }, TypeKind::Float { .. }) => (
                format!("convert with `cast({to_name})`, which rounds to the nearest `{to_name}`"),
                cast(),
            ),
            (TypeKind::Int { .. } | TypeKind::Float { .. }, TypeKind::String) => (
                "to turn a number into text, format it: `tprint(\"%\", value)` (from Basic)".into(),
                None,
            ),
            (TypeKind::String, TypeKind::Pointer(p)) if self.types.is_integer(p) => (
                "pass `value.data` for the bytes, or `to_c_string(value)` (from Basic) for a zero-terminated copy".into(),
                None,
            ),
            (TypeKind::Int { .. }, TypeKind::Bool) => (
                "compare instead: `value != 0`".into(),
                Some(Wrap::NotZero),
            ),
            (TypeKind::Enum(e), TypeKind::Bool) if self.types.enums[e.0 as usize].is_flags => (
                "compare to ask whether any flag is set: `value != 0`".into(),
                Some(Wrap::NotZero),
            ),
            (TypeKind::Int { .. }, TypeKind::Enum(_))
            | (TypeKind::Enum(_), TypeKind::Int { .. }) => {
                (format!("convert with `cast({to_name})`"), cast())
            }
            (TypeKind::Pointer(p), _) if p == to => (
                "this is a pointer to the value: dereference it with `value.*`".into(),
                Some(Wrap::Deref),
            ),
            (_, TypeKind::Pointer(p)) if p == from => (
                "this is the value itself: take its address with `*value`".into(),
                Some(Wrap::AddressOf),
            ),
            _ => return None,
        })
    }
}
