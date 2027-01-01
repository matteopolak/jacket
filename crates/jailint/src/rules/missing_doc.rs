//! `missing_doc`: an exported top-level procedure, struct, enum or union with no doc comment.
//!
//! ```jai
//! parse :: (text: string) -> Tree { ... }
//! ```
//!
//! Doc comments are what hover and the generated docs show, so an exported name without one
//! is a gap in the module's interface. Looks at the top level of each file, both branches of an
//! `#if` there included, where a name is exported unless a `#scope_file` or `#scope_module`
//! before it narrows it (inside a branch, to the end of the branch). A doc is the
//! `//` or `/* */` comment directly above the declaration.
//! `main` and declarations that bind several names are skipped. No fix: the
//! text is the author's to write.
use jaic::ast::{Decl, DeclKind, ExprKind as E, ScopeKind, Stmt, StmtKind as S};
use jaic::docs;

use super::finding;
use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "missing_doc",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    top_level(cx, cx.stmts, ScopeKind::Export, out);
}

/// The declarations of `stmts`, which is the file or a branch of an `#if` in it, starting in
/// `scope`. A scope directive in a branch ends with the branch.
fn top_level(cx: &Cx, stmts: &[Stmt], mut scope: ScopeKind, out: &mut Vec<Finding>) {
    for stmt in stmts {
        match &stmt.kind {
            S::Scope(kind) => scope = *kind,
            S::Decl(decl) if scope == ScopeKind::Export => declaration(cx, decl, out),
            S::StaticIf(branches) => {
                top_level(cx, &branches.then_branch, scope, out);
                top_level(cx, &branches.else_branch, scope, out);
            }
            S::StaticSwitch(switch) => {
                for case in &switch.cases {
                    top_level(cx, &case.body, scope, out);
                }
            }
            _ => {}
        }
    }
}

fn declaration(cx: &Cx, decl: &Decl, out: &mut Vec<Finding>) {
    if decl.kind != DeclKind::Const {
        return;
    }

    let ([name], Some(value)) = (decl.names.as_slice(), decl.value.get()) else {
        return;
    };
    let kind = match &value.kind {
        E::Proc(_) => "procedure",
        E::Struct(_) => "struct",
        E::Enum(_) => "enum",
        _ => return,
    };
    let text = name.name.as_str();

    if text == "main" || docs::declaration(cx.text, name.span.start as usize).is_some() {
        return;
    }

    out.push(finding(
        name.span,
        format!("the exported {kind} `{text}` has no doc comment"),
        Some("describe it in a `//` comment on the lines above".into()),
    ));
}
