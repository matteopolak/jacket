//! `redundant_alias`: a local that exists only to be copied into another local, or returned.
//!
//! ```jai
//! total := a + b;      // fix: result := a + b;
//! result := total;
//!
//! x := compute();      // fix: return compute();
//! return x;
//! ```
//!
//! A style rule: the first name may have been chosen to describe the value. The conditions are
//! deliberately narrow so that applying the fix never changes behaviour or types:
//!
//! - The two statements are adjacent in one statement list, so the initializer is not
//!   evaluated any earlier or later relative to other code, and nothing sits between them
//!   (not even a comment).
//! - The first declares one plain local with an initializer (not `---`, no `#align`, notes
//!   or flags), outside `#run` / `#code` / `#insert` operands and macro bodies. Its name is
//!   written exactly twice in the procedure (declaration and the one use), which rules out
//!   address-taking, mutation, captures by nested procedures, `defer`, backticks and
//!   `#insert` in one go. The use must resolve to that local.
//! - Copy: `b := a;` with no explicit type, one name, and `b` not named in `a`'s
//!   initializer. The fix keeps the name `b` on the declaration of `a`.
//! - Return: `return x;` as the only returned value of a procedure with one unnamed return
//!   whose type is exactly `x`'s type (no implicit conversion), `x` declared without an
//!   explicit type, and an initializer that is not a call of something returning several
//!   values or of an unresolved callee.
//!
//! Macros and bodies that did not check are skipped.
use jaic::ast::{Decl, DeclKind, Expr, ExprKind as E, Stmt, StmtKind as S};
use jaic::intern::Sym;
use jaic::sema::EntityId;
use jaic::sema::scope::EntityKind;
use jaic::source::Span;
use jaic::types::TypeId;

use super::callee_procs;
use crate::syntax::{Cx, ProcSite};
use crate::walk::{At, Checked, Kind, Rule};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "redundant_alias",
    check: super::Check::nodes::<RedundantAlias>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct RedundantAlias {
    /// [`return_types`] of the procedure whose lists are being read.
    return_tys: Option<Vec<TypeId>>,
}

impl Rule for RedundantAlias {
    type Code = Checked;

    const ON: &'static [Kind] = &[Kind::Procedure, Kind::List];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, _out: &mut Vec<Finding>) {
        self.return_tys = return_types(cx, p.header.span);
    }

    fn list<'a>(&mut self, at: &At<'_, 'a>, list: &'a [Stmt], out: &mut Vec<Finding>) {
        let cx = at.cx;
        let Some(p) = at.procedure else {
            return;
        };
        let body = p.body.span;

        for pair in list.windows(2) {
            let (first, next) = (&pair[0], &pair[1]);

            if !at.checked(next.span)
                || cx.in_code_operand(first.span)
                || cx.in_code_operand(next.span)
            {
                continue;
            }

            let S::Decl(a) = &first.kind else {
                continue;
            };

            // Only a use of the name right after the declaration is worth the search of
            // the body for its other uses.
            if !a.names.first().is_some_and(|n| reads_first(next, n.name)) {
                continue;
            }

            let Some(a) = alias_candidate(cx, first, a, next, body) else {
                continue;
            };

            match &next.kind {
                S::Decl(b) => copy(cx, a, b, out),
                S::Return {
                    values,
                    backtick: false,
                    ..
                } => {
                    if let [v] = values.as_slice()
                        && v.name.is_none()
                        && v.target.is_none()
                        && !v.spread
                        && !v.context
                    {
                        returned(cx, a, &v.value, self.return_tys.as_deref(), out);
                    }
                }
                _ => {}
            }
        }
    }
}

/// `next` is `b := name;` or `return name;`.
fn reads_first(next: &Stmt, name: Sym) -> bool {
    let value = match &next.kind {
        S::Decl(b) => b.value.get(),
        S::Return {
            values, ..
        } => values.first().map(|v| &v.value),
        _ => None,
    };

    matches!(value, Some(Expr { kind: E::Ident(n, _), .. }) if *n == name)
}

struct Candidate<'a> {
    decl: &'a Decl,
    init: &'a Expr,
    /// Types of the local, per check of the body.
    tys: Vec<TypeId>,
    ents: Vec<EntityId>,
}

/// `first` declares a plain local with an initializer, only written twice in the body, with
/// nothing but whitespace and `;` up to `next`.
fn alias_candidate<'a>(
    cx: &Cx,
    first: &Stmt,
    d: &'a Decl,
    next: &Stmt,
    body: Span,
) -> Option<Candidate<'a>> {
    let init = d.value.get()?;

    if !plain(d) || !first.notes.is_empty() || matches!(init.kind, E::Uninit) {
        return None;
    }

    let name = &d.names[0];
    let between = cx
        .text
        .get(first.span.end as usize..next.span.start as usize)?;

    if !between.chars().all(|c| c.is_whitespace() || c == ';') {
        return None;
    }

    if cx.has_insert(body.start, body.end) {
        return None;
    }

    if cx.name_tokens(name.name, body.start, body.end).count() != 2 {
        return None;
    }

    let ents = cx.locals(name.span);

    if ents.is_empty() {
        return None;
    }

    let tys = local_types(cx, &ents)?;

    Some(Candidate {
        decl: d,
        init,
        tys,
        ents,
    })
}

/// A declaration of one ordinary variable: no `using`, backtick, notes or flags.
fn plain(d: &Decl) -> bool {
    d.kind == DeclKind::Var
        && !d.backtick
        && !d.using
        && !d.as_
        && d.names.len() == 1
        && d.extra_values().is_empty()
        && d.existing().is_empty()
        && d.backtick_names().is_empty()
        && d.notes.is_empty()
        && d.flags().is_empty()
        && d.align().is_none()
        && d.foreign().is_none()
        && d.using_filter().is_none()
}

fn local_types(cx: &Cx, ents: &[EntityId]) -> Option<Vec<TypeId>> {
    let mut tys = Vec::new();

    for &e in ents {
        match cx.compiler.entity(e).kind {
            EntityKind::Local {
                ty, ..
            } => tys.push(ty),
            _ => return None,
        }
    }

    tys.sort_by_key(|t| t.0);
    tys.dedup();
    (!tys.is_empty()).then_some(tys)
}

/// The use resolves to exactly the candidate's local.
fn is_use(cx: &Cx, a: &Candidate, e: &Expr) -> bool {
    let E::Ident(n, _) = e.kind else {
        return false;
    };

    n == a.decl.names[0].name
        && !cx.entities(e.span).is_empty()
        && cx.entities(e.span).iter().all(|x| a.ents.contains(x))
}

fn copy(cx: &Cx, a: Candidate, b: &Decl, out: &mut Vec<Finding>) {
    let Some(v) = b.value.get() else {
        return;
    };

    if !plain(b) || b.ty.is_some() || !is_use(cx, &a, v) {
        return;
    }

    let bname = &b.names[0];
    let (init_start, init_end) = cx.whole(a.init);

    // `b` named in the initializer would mean the outer `b` there, and the new one after.
    if cx
        .name_tokens(bname.name, init_start as u32, init_end as u32)
        .next()
        .is_some()
    {
        return;
    }

    let bents = cx.locals(bname.span);
    let Some(btys) = (!bents.is_empty())
        .then(|| local_types(cx, &bents))
        .flatten()
    else {
        return;
    };

    if btys != a.tys {
        return;
    }

    let aname = &a.decl.names[0];
    let (_, use_end) = cx.whole(v);

    push(
        aname.span,
        format!(
            "`{}` only exists to be copied into `{}`",
            aname.name, bname.name
        ),
        format!("declare `{}` with the value directly", bname.name),
        vec![
            Edit {
                start: aname.span.start as usize,
                end: aname.span.end as usize,
                text: bname.name.as_str().to_string(),
            },
            Edit {
                start: init_end,
                end: use_end,
                text: String::new(),
            },
        ],
        out,
    );
}

fn returned(
    cx: &Cx,
    a: Candidate,
    v: &Expr,
    return_tys: Option<&[TypeId]>,
    out: &mut Vec<Finding>,
) {
    if a.decl.ty.is_some() || !is_use(cx, &a, v) {
        return;
    }

    // The returned type is the local's type: no conversion happens at the `return`.
    let Some(rt) = return_tys else {
        return;
    };

    if rt != a.tys.as_slice() {
        return;
    }

    // A call's several results must not all end up in the `return`.
    if let E::Call {
        callee, ..
    } = &a.init.kind
    {
        let procs = callee_procs(cx, callee);

        if procs.is_empty()
            || procs
                .iter()
                .any(|&p| cx.compiler.pr.procs[p.0 as usize].lit.header.returns.len() != 1)
        {
            return;
        }
    }

    let aname = &a.decl.names[0];
    let (init_start, init_end) = cx.whole(a.init);
    let (_, use_end) = cx.whole(v);

    push(
        aname.span,
        format!("`{}` is returned right after it is declared", aname.name),
        "return the value directly".into(),
        vec![Edit {
            start: aname.span.start as usize,
            end: use_end,
            text: format!("return {}", &cx.text[init_start..init_end]),
        }],
        out,
    );
}

fn push(span: Span, message: String, help: String, edits: Vec<Edit>, out: &mut Vec<Finding>) {
    out.push(Finding {
        secondary: Vec::new(),
        start: span.start as usize,
        end: span.end as usize,
        message,
        label: None,
        help: Some(help.clone()),
        fix: Some(Fix {
            title: help,
            edits,
            machine_applicable: true,
        }),
        strict: false,
    });
}

/// The type of the procedure's only return value, per check; `None` for any other shape
/// (several returns, a named one, an unresolved signature).
fn return_types(cx: &Cx, header: Span) -> Option<Vec<TypeId>> {
    let procs = cx.procs_with_header(header);

    if procs.is_empty() {
        return None;
    }

    let mut tys = Vec::new();

    for &p in &*procs {
        let info = &cx.compiler.pr.procs[p.0 as usize];
        let sig = info.sig.as_ref()?;

        if sig.returns.len() != 1 || sig.return_names.iter().any(std::option::Option::is_some) {
            return None;
        }

        tys.push(sig.returns[0]);
    }

    tys.sort_by_key(|t| t.0);
    tys.dedup();
    (!tys.is_empty()).then_some(tys)
}
