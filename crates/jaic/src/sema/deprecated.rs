//! The note `@deprecated`: a use of a declaration, struct member or parameter that carries it
//! warns (`deprecated-use`). The note takes no arguments, so it is an ordinary `@word` in the
//! source and the code stays valid Jai elsewhere.
//!
//! A declaration warns where its name is used, a member where it is read or written through `.`,
//! and a parameter where a call passes an argument for it, by name or by position.
use super::scope::{EntityId, EntityKind};
use super::{Compiler, Span, Sym, TypeId, ast};
use crate::ast::{ExprKind as E, Note};
use crate::diagnostics::{Code, Diagnostic};

/// Whether `notes` include `@deprecated`. A note runs to the next whitespace, so a `;` or `{`
/// written right after it is part of its text.
pub fn is_deprecated(notes: &[Note]) -> bool {
    notes
        .iter()
        .any(|n| n.text.trim_end_matches([';', '{']) == "deprecated")
}

/// Whether the declaration, or the procedure, struct or enum it binds, carries `@deprecated`.
pub fn decl_is_deprecated(decl: &ast::Decl) -> bool {
    if is_deprecated(&decl.notes) {
        return true;
    }

    match decl.value.as_ref().map(|v| &v.kind) {
        Some(E::Proc(lit)) => is_deprecated(&lit.header.notes),
        Some(E::Struct(lit)) => is_deprecated(&lit.notes),
        Some(E::Enum(lit)) => is_deprecated(&lit.notes),
        _ => false,
    }
}

impl Compiler {
    /// Warns that `name`, used at `span`, is deprecated.
    pub(in crate::sema) fn warn_deprecated(&mut self, span: Span, name: Sym, what: &str) {
        self.warn(
            Diagnostic::new(Code::DeprecatedUse, span, format!("`{name}` is deprecated"))
                .with_label(format!("this {what} carries `@deprecated`"))
                .with_help("its doc comment says what to use instead"),
        );
    }

    /// Warns when every declaration `name` resolves to (one, or a set of overloads) is deprecated.
    pub(in crate::sema) fn warn_deprecated_names(
        &mut self,
        ids: &[EntityId],
        name: Sym,
        span: Span,
    ) {
        let all = !ids.is_empty()
            && ids.iter().all(|&id| match &self.entity(id).kind {
                EntityKind::Decl {
                    decl, ..
                } => decl_is_deprecated(decl),
                _ => false,
            });

        if all {
            self.warn_deprecated(span, name, "declaration");
        }
    }

    /// Warns when the member `name` of `ty` is deprecated.
    pub(in crate::sema) fn warn_deprecated_member(&mut self, span: Span, ty: TypeId, name: Sym) {
        let Some(notes) = self.ide_member_notes(ty, name) else {
            return;
        };

        if is_deprecated(&notes) {
            self.warn_deprecated(span, name, "member");
        }
    }

    /// Warns for each deprecated parameter of `header` that the call gave an argument.
    pub(in crate::sema) fn warn_deprecated_params(
        &mut self,
        header: &ast::ProcHeader,
        slots: &[super::calls::Slot],
        args: &[super::calls::CallArg],
    ) {
        use super::calls::Slot;

        for (param, slot) in header.params.iter().zip(slots) {
            let (Some(name), true) = (param.name, is_deprecated(&param.notes)) else {
                continue;
            };
            let at = match slot {
                Slot::Arg(a) | Slot::Spread(a) => Some(*a),
                Slot::Variadic(list) => list.first().copied(),
                Slot::Default => None,
            };

            if let Some(a) = at {
                // A named argument is marked at its name, a positional one at its value.
                let at = args[a].name.map_or(args[a].span, |written| written.span);

                self.warn_deprecated(at, name.name, "parameter");
            }
        }
    }
}
