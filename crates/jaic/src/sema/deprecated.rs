//! Deprecation: a use of a declaration, struct member or parameter that is marked deprecated
//! warns (`deprecated-use`).
//!
//! A declaration is marked by the directive `#deprecated ["message"]`, on a procedure's header
//! (`f :: () #deprecated "use g" { .. }`) or after any other declaration (`Old :: New
//! #deprecated;`), or by the note `@deprecated`, which members and parameters use. A note takes
//! no arguments, so it is an ordinary `@word` in the source and the code stays valid Jai
//! elsewhere.
//!
//! A declaration warns where its name is used, a member where it is read or written through `.`,
//! and a parameter where a call passes an argument for it, by name or by position.
use super::scope::{EntityId, EntityKind};
use super::{Compiler, ProcId, Span, Sym, TypeId, ast};
use crate::ast::{ExprKind as E, Note};
use crate::diagnostics::{Code, Diagnostic};
use crate::source::Applicability;

/// Whether `notes` include `@deprecated`. A note runs to the next whitespace, so a `;` or `{`
/// written right after it is part of its text.
pub fn is_deprecated(notes: &[Note]) -> bool {
    notes
        .iter()
        .any(|n| n.text.trim_end_matches([';', '{']) == "deprecated")
}

/// How a declaration is marked deprecated.
pub struct Deprecation {
    /// Marked by `#deprecated` rather than `@deprecated`.
    pub directive: bool,
    /// The directive's message, when it has one.
    pub message: Option<String>,
    /// Where the name an alias stands for is written (`Old :: New #deprecated;`): what to use
    /// instead.
    pub target: Option<Span>,
}

/// Whether the declaration, or the procedure, struct or enum it binds, is deprecated.
pub fn decl_is_deprecated(decl: &ast::Decl) -> bool {
    deprecation(decl).is_some()
}

/// How the declaration, or the procedure, struct or enum it binds, is marked deprecated.
pub fn deprecation(decl: &ast::Decl) -> Option<Deprecation> {
    let value = decl.value.get();
    let directive = decl
        .deprecated_flag()
        .or_else(|| match value.map(|v| &v.kind) {
            Some(E::Proc(lit)) => lit.header.flags.deprecated.as_ref().map(|m| m.as_deref()),
            _ => None,
        });
    let noted = is_deprecated(&decl.notes)
        || match value.map(|v| &v.kind) {
            Some(E::Proc(lit)) => is_deprecated(&lit.header.notes),
            Some(E::Struct(lit)) => is_deprecated(&lit.notes),
            Some(E::Enum(lit)) => is_deprecated(&lit.notes),
            _ => false,
        };

    if directive.is_none() && !noted {
        return None;
    }

    Some(Deprecation {
        directive: directive.is_some(),
        message: directive
            .flatten()
            .map(|m| String::from_utf8_lossy(m).into_owned()),
        target: value.filter(|v| is_name_path(v)).map(|v| v.span),
    })
}

/// Whether `expr` is a name or a chain of names joined by `.` (`swap`, `Build_Options.Output_Type`).
fn is_name_path(expr: &ast::Expr) -> bool {
    match &expr.kind {
        E::Ident(_) => true,
        E::Member(base, _) => is_name_path(base),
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

    /// Warns that the declaration `name`, used at `span`, is deprecated as `how` says: with the
    /// directive's message, or the name an alias stands for, or else its doc comment.
    fn warn_deprecated_decl(&mut self, span: Span, name: Sym, how: &Deprecation) {
        let message = match &how.message {
            Some(m) => format!("`{name}` is deprecated: {m}"),
            None => format!("`{name}` is deprecated"),
        };
        let mark = if how.directive {
            "#deprecated"
        } else {
            "@deprecated"
        };
        let d = Diagnostic::new(Code::DeprecatedUse, span, message)
            .with_label(format!("this declaration carries `{mark}`"));
        let d = match (&how.message, how.target) {
            (Some(_), _) => d,
            (None, Some(target)) => {
                let target = self.src.sources.snippet(target).to_string();

                d.with_suggestion(crate::source::Suggestion::replace(
                    format!("use `{target}`"),
                    span,
                    target,
                    Applicability::MaybeIncorrect,
                ))
            }
            (None, None) => d.with_help("its doc comment says what to use instead"),
        };

        self.warn(d);
    }

    /// Warns when every declaration `name` resolves to (one, or a set of overloads) is deprecated.
    pub(in crate::sema) fn warn_deprecated_names(
        &mut self,
        ids: &[EntityId],
        name: Sym,
        span: Span,
    ) {
        let mut first = None;

        for &id in ids {
            let EntityKind::Decl {
                decl, ..
            } = &self.entity(id).kind
            else {
                return;
            };

            if !decl_is_deprecated(decl) {
                return;
            }

            first.get_or_insert(decl.clone());
        }

        if let Some(decl) = first
            && let Some(how) = deprecation(&decl)
        {
            self.warn_deprecated_decl(span, name, &how);
        }
    }

    /// Warns when a call at `span` picks `chosen`, an overload marked deprecated, from `procs`.
    /// A set whose overloads are all deprecated warned where its name was used.
    pub(in crate::sema) fn warn_deprecated_overload(
        &mut self,
        procs: &[ProcId],
        chosen: ProcId,
        span: Span,
    ) {
        let marked = |c: &Self, p: ProcId| {
            let header = &c.proc(p).lit.header;

            header.flags.deprecated.is_some() || is_deprecated(&header.notes)
        };

        if !marked(self, chosen) || procs.iter().all(|&p| marked(self, p)) {
            return;
        }

        let info = self.proc(chosen);
        let name = info.name;
        let how = Deprecation {
            directive: info.lit.header.flags.deprecated.is_some(),
            message: info
                .lit
                .header
                .flags
                .deprecated
                .clone()
                .flatten()
                .map(|m| String::from_utf8_lossy(&m).into_owned()),
            target: None,
        };

        self.warn_deprecated_decl(span, name, &how);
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
