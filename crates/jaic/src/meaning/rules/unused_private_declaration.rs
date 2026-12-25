//! `unused_private_declaration`: a top-level declaration after `#scope_file` that nothing in its
//! file mentions.
//!
//! ```jai
//! #scope_file
//!
//! clamp_index :: (i: int, count: int) -> int {    // nothing calls it
//!     return max(0, min(i, count - 1));
//! }
//! ```
//!
//! A `#scope_file` declaration cannot be seen from any other file, so a name nothing in its own
//! file uses is dead code: a helper left behind by a refactor, or a constant whose last use was
//! removed. Delete it, or move it under `#scope_export` if another file should use it.
//!
//! Looks at the procedures, structs, enums, constants and variables a file declares between a
//! `#scope_file` and the next `#scope_export` or `#scope_module`. A declaration counts as used
//! when its name appears as an identifier anywhere else in the file, in code the compiler
//! skipped (an `#if` branch left out) included; only mentions outside its own declaration
//! count, so a procedure that only calls itself is unused. The rule stays quiet where names
//! can be built or read without being written out:
//!
//! - files that contain an `#insert` or a `#placeholder`;
//! - declarations with notes, `#c_call`, `#foreign`, `#program_export`, `#compiler`,
//!   `#expand` (a macro may be named by a `for_expansion` convention) or operator forms, which
//!   something outside the file reads by name or signature (a `@test` or `@bench` procedure has a
//!   note, so it is never reported, and what only it calls is used);
//! - `main`, the entry point, `build` and `get_plugin`, which the compiler and build system
//!   call; `for_expansion`, which `for` finds by name; names starting with `__`, which the
//!   compiler reserves for what it looks up itself (the runtime support hooks); and `_` names;
//! - `using` declarations, declarations that bind several names, and generated files.
//!
//! The fix deletes the declaration with the comments written above it, and is applied by
//! `--fix` unless compiling the declaration runs code (`#run`, or a call in its value) or a
//! variable's initializer may have effects. The editor also offers to export
//! it: `#scope_export` goes before the declaration and `#scope_file` back after it, so no other
//! declaration changes scope.
use crate::ast::walk::{Node, walk_node};
use crate::ast::{Decl, DeclKind, ExprKind as E, ScopeKind, Stmt, StmtKind as S};
use crate::lints::{Edit, Fix};
use crate::meaning::site::{FileItem, file_scope, private_to_file};
use crate::meaning::{Finding, Site, State};
use crate::source::Span;

/// Names the compiler, the build system or `for` look up without the program writing them.
const READ_BY_NAME: &[&str] = &["main", "build", "get_plugin", "for_expansion", "_"];

pub fn check(cx: &Site, _state: &State, out: &mut Vec<Finding>) {
    if cx.generated() || reads_names(cx) {
        return;
    }

    let mut scope = ScopeKind::Export;

    for item in file_scope(cx.stmts) {
        let FileItem::Stmt(stmt) = item else {
            continue;
        };
        let decl = match &stmt.kind {
            S::Scope(kind) => {
                scope = *kind;
                continue;
            }
            S::Decl(decl) => decl,
            _ => continue,
        };

        let [name] = decl.names.as_slice() else {
            continue;
        };

        if !private_to_file(cx.compiler, cx.file, name).unwrap_or(scope == ScopeKind::File) {
            continue;
        }

        if read_from_outside(decl, name.name.as_str(), &cx.compiler.options.entry_point) {
            continue;
        }

        if cx.mentions(name.name, 0, cx.text.len() as u32, stmt.span) {
            continue;
        }

        let (start, end) = cx.declaration_removal(stmt.span);
        let text = name.name.as_str();

        out.push(Finding {
            start: name.span.start as usize,
            end: name.span.end as usize,
            message: format!("`{text}` is private to this file and nothing in the file uses it"),
            label: None,
            help: Some(
                "delete it, or put it under `#scope_export` if another file should use it".into(),
            ),
            // Under an `#if` a scope directive would change what follows the block too.
            alternatives: cx
                .stmts
                .iter()
                .position(|s| s.span == stmt.span)
                .map(|i| export(cx, i, text))
                .into_iter()
                .collect(),
            fix: Some(Fix {
                title: format!("delete the unused `{text}`"),
                edits: vec![Edit {
                    start,
                    end,
                    text: String::new(),
                }],
                machine_applicable: !has_effects(decl)
                    && !runs_at_compile_time(cx, stmt.span, decl),
            }),
        });
    }
}

/// The edits that export the declaration `cx.stmts[i]` and nothing after it: `#scope_export`
/// before it (in place of the `#scope_file` right above it, when there is one) and
/// `#scope_file` after it, unless the file ends there or another directive follows.
fn export(cx: &Site, i: usize, name: &str) -> Fix {
    let stmt = &cx.stmts[i];
    let (line, _) = cx.line_start(stmt.span.start as usize);
    let (_, after) = cx.statement_removal(stmt.span);
    let mut edits = Vec::new();

    match i.checked_sub(1).map(|p| &cx.stmts[p]) {
        Some(Stmt {
            kind: S::Scope(ScopeKind::File),
            span,
            ..
        }) => edits.push(replace(*span, "#scope_export")),
        _ => edits.push(insert(cx.comments_above(line), "#scope_export\n\n")),
    }

    let ends_file = cx.text[after..].trim().is_empty();
    let directive_follows = cx
        .stmts
        .get(i + 1)
        .is_some_and(|next| matches!(next.kind, S::Scope(_)));

    if !ends_file && !directive_follows {
        // Where the declaration's line ends; a blank line is kept between the two.
        let blank_follows = cx.text[after..]
            .lines()
            .next()
            .is_some_and(|rest| rest.trim().is_empty());
        let text = if blank_follows {
            "\n#scope_file\n"
        } else {
            "\n#scope_file\n\n"
        };

        edits.push(insert(after, text));
    }

    Fix {
        title: format!("export `{name}` with `#scope_export`"),
        edits,
        machine_applicable: false,
    }
}

fn replace(span: Span, text: &str) -> Edit {
    Edit {
        start: span.start as usize,
        end: span.end as usize,
        text: text.into(),
    }
}

fn insert(at: usize, text: &str) -> Edit {
    Edit {
        start: at,
        end: at,
        text: text.into(),
    }
}

/// Compiling the declaration runs code, which deleting it would lose: it writes `#run`, or its
/// value calls something (a constant's value is worked out by the compiler).
fn runs_at_compile_time(cx: &Site, span: Span, decl: &Decl) -> bool {
    let writes_run = cx.tokens.iter().any(|t| {
        span.start <= t.span.start
            && t.span.end <= span.end
            && t.tok.directive() == Some(crate::lexicon::directive::RUN)
    });
    let mut calls = false;

    if let Some(value) = decl.value.get() {
        walk_node(Node::Expr(value), &mut Vec::new(), &mut |n, _| {
            calls |= matches!(n, Node::Expr(e) if matches!(e.kind, E::Call { .. }));
            !calls
        });
    }

    writes_run || calls
}

/// Deleting the declaration drops an initializer that does something: a variable set from a
/// call, say. A procedure, a type or a constant is only a definition.
fn has_effects(decl: &Decl) -> bool {
    decl.kind == DeclKind::Var
        && decl
            .value
            .get()
            .is_some_and(|v| !super::unused_variable::pure(v))
}

/// A declaration something outside the program text reads by name or signature, so no use of it
/// need be written: `using`, noted and `` ` `` declarations, the names in [`READ_BY_NAME`],
/// `__` names, the entry point, and procedures with a calling convention, a foreign body or
/// an operator form that others rely on.
pub fn read_from_outside(decl: &crate::ast::Decl, name: &str, entry_point: &str) -> bool {
    if decl.using || decl.backtick || decl.is_exported() || !decl.notes.is_empty() {
        return true;
    }

    if READ_BY_NAME.contains(&name) || name.starts_with("__") || name == entry_point {
        return true;
    }

    if decl.kind == DeclKind::Const
        && let Some(value) = decl.value.get()
        && let E::Proc(lit) = &value.kind
    {
        let f = &lit.header.flags;

        return f.c_call()
            || f.expand()
            || f.compiler()
            || f.intrinsic()
            || f.elsewhere.is_some()
            || f.program_export.is_some()
            || f.cpp_method()
            || f.runtime_support()
            || lit.header.foreign.is_some()
            || lit.header.operator.is_some()
            || !lit.header.notes.is_empty();
    }

    false
}

/// The file writes code or names out of strings (`#insert`) or leaves a name to be provided
/// elsewhere (`#placeholder`).
fn reads_names(cx: &Site) -> bool {
    cx.tokens.iter().any(|t| {
        matches!(
            t.tok.directive(),
            Some(crate::lexicon::directive::INSERT | crate::lexicon::directive::PLACEHOLDER)
        )
    })
}
