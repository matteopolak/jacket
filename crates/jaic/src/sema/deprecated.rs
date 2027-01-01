//! Deprecation: a use of a declaration that is marked deprecated warns (`deprecated_use`).
//!
//! A declaration is marked by the directive `#deprecated ["message"]`, on a procedure's header
//! (`f :: () #deprecated "use g" { .. }`) or after any other declaration (`Old :: New
//! #deprecated;`). It warns where its name is used, and where a call picks one overload of a
//! set. A parameter is marked the same way after its default (`stale := 2 #deprecated "use
//! fresh"`) and warns where a call passes an argument for it, by name or by position.
use super::scope::{EntityId, EntityKind};
use super::{Compiler, ProcId, Span, Sym, ast};
use crate::ast::ExprKind as E;
use crate::diagnostics::{Code, Diagnostic};
use crate::source::Applicability;

/// How a declaration is marked deprecated.
pub struct Deprecation {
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
    let directive = directive?;

    Some(Deprecation {
        message: directive.map(|m| String::from_utf8_lossy(m).into_owned()),
        target: value.filter(|v| is_name_path(v)).map(|v| v.span),
    })
}

/// Whether `expr` is a name or a chain of names joined by `.` (`swap`, `Build_Options.Output_Type`).
fn is_name_path(expr: &ast::Expr) -> bool {
    match &expr.kind {
        E::Ident(..) => true,
        E::Member(base, ..) => is_name_path(base),
        _ => false,
    }
}

impl Compiler {
    /// Warns that the declaration `name`, used at `span`, is deprecated as `how` says: with the
    /// directive's message, or the name an alias stands for, or else its doc comment.
    fn warn_deprecated_decl(&mut self, span: Span, name: Sym, how: &Deprecation) {
        let message = match &how.message {
            Some(m) => format!("`{name}` is deprecated: {m}"),
            None => format!("`{name}` is deprecated"),
        };
        let d = Diagnostic::new(Code::DeprecatedUse, span, message)
            .with_label("this declaration carries `#deprecated`");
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

            header.flags.deprecated.is_some()
        };

        if !marked(self, chosen) || procs.iter().all(|&p| marked(self, p)) {
            return;
        }

        let info = self.proc(chosen);
        let name = info.name;
        let how = Deprecation {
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

    /// Warns for each deprecated parameter of `header` that the call gave an argument.
    pub(in crate::sema) fn warn_deprecated_params(
        &mut self,
        header: &ast::ProcHeader,
        slots: &[super::calls::Slot],
        args: &[super::calls::CallArg],
    ) {
        use super::calls::Slot;

        for (param, slot) in header.params.iter().zip(slots) {
            let (Some(name), Some(message)) = (param.name, &param.deprecated) else {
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
                let how = Deprecation {
                    message: message
                        .as_deref()
                        .map(|m| String::from_utf8_lossy(m).into_owned()),
                    target: None,
                };

                self.warn_deprecated_param(at, name.name, &how);
            }
        }
    }

    /// Warns that the parameter `name`, given an argument at `span`, is deprecated as `how` says.
    fn warn_deprecated_param(&mut self, span: Span, name: Sym, how: &Deprecation) {
        let message = match &how.message {
            Some(m) => format!("`{name}` is deprecated: {m}"),
            None => format!("`{name}` is deprecated"),
        };
        let d = Diagnostic::new(Code::DeprecatedUse, span, message)
            .with_label("this parameter carries `#deprecated`");

        self.warn(if how.message.is_some() {
            d
        } else {
            d.with_help("its doc comment says what to use instead")
        });
    }
}
