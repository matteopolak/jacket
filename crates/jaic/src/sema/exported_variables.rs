//! `#program_export` on a variable: what may have it, and the name it gives.
use super::scope::EntityKind;
use super::{Compiler, Result, ast, err, err_help};
use crate::ast::DeclKind;
use crate::diagnostics::Code;
use crate::fxhash::HashSet;

/// The name the `index`th name of `decl` is exported as, if `decl` is an exported variable.
pub(super) fn exported_variable(decl: &ast::Decl, index: usize) -> Option<String> {
    (decl.kind == DeclKind::Var && decl.is_exported()).then(|| match decl.export_name() {
        Some(name) => String::from_utf8_lossy(name).into_owned(),
        None => decl.names[index].name.to_string(),
    })
}

/// Whether `decl` is a constant whose value is a procedure `#program_export` marks. Such a value
/// is never one the parser left for later.
pub(super) fn is_exported_procedure(decl: &ast::Decl) -> bool {
    matches!(
        decl.value.get_parsed(),
        Some(ast::Expr {
            kind: ast::ExprKind::Proc(lit),
            ..
        }) if lit.header.flags.program_export.is_some()
    )
}

/// An error when `#program_export` marks `decl`, a `what` with no symbol to export.
pub(super) fn reject_export(decl: &ast::Decl, what: &str) -> Result<()> {
    let Some(flag) = decl
        .flags()
        .iter()
        .find(|f| f.name.as_str() == crate::lexicon::directive::PROGRAM_EXPORT)
    else {
        return Ok(());
    };

    err(
        Code::MisplacedProgramExport,
        flag.span,
        format!("`#program_export` marks a procedure or a global variable, not {what}"),
    )
}

/// The checks of a declaration at the top of a file or module.
pub(super) fn check_export(decl: &ast::Decl) -> Result<()> {
    if decl.kind == DeclKind::Const {
        return if is_exported_procedure(decl) {
            Ok(())
        } else {
            reject_export(decl, "a constant")
        };
    }

    if !decl.is_exported() {
        return Ok(());
    }

    if decl.foreign().is_some() {
        return err(
            Code::MisplacedProgramExport,
            decl.span,
            format!(
                "`#program_export` cannot mark `{}`, which is declared `#elsewhere`",
                decl.names[0].name
            ),
        );
    }

    if let (Some(name), count @ 2..) = (decl.export_name(), decl.names.len()) {
        return err_help(
            Code::MisplacedProgramExport,
            decl.span,
            format!(
                "`#program_export \"{}\"` names one variable, not {count}",
                String::from_utf8_lossy(name)
            ),
            "declare each variable on its own, with the name to export it as",
        );
    }

    Ok(())
}

impl Compiler {
    /// Whether the program exports a variable.
    pub(super) fn exports_a_variable(&self) -> bool {
        self.out.program.globals.iter().any(|g| g.export.is_some())
    }

    /// An error when an exported variable has the name of another export.
    pub(super) fn check_exported_names(&self) -> Result<()> {
        let mut names: HashSet<String> = self
            .pr
            .exports
            .iter()
            .filter_map(|&p| self.proc(p).export.clone())
            .collect();

        for &id in &self.ns.export_entities {
            let entity = self.entity(id);
            let EntityKind::Decl {
                decl,
                index,
            } = &entity.kind
            else {
                continue;
            };

            if let Some(name) = exported_variable(decl, *index)
                && let Some(name) = names.replace(name)
            {
                return err_help(
                    Code::DuplicateProgramExport,
                    entity.span,
                    format!("`{name}` is exported twice"),
                    "give one of them another name: `#program_export \"name\"`",
                );
            }
        }

        Ok(())
    }
}
