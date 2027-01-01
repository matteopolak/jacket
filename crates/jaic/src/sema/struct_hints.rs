//! Help for a struct declared without the word `struct`: `Pool :: (T: Type, N: int) { items: [N]
//! T; }` is a procedure, whose parameters have no value while it compiles. The help shows only
//! when the declaration would be a struct with the word added, so not for a procedure that runs
//! code, returns something or is called. Like the name help it is worked out when the error is
//! rendered (see `suggestions.rs`).
use super::scope::{EntityId, EntityKind};
use super::{Compiler, Sym, TypeId};
use crate::ast::walk::{Node, walk_node};
use crate::ast::{Decl, DeclKind, Expr, ExprKind as E, ProcHeader, Stmt, StmtKind as S, UnOp};
use crate::diagnostics::Diagnostic;
use crate::lexer::{P, Tok};
use crate::source::{Applicability, FileId, Span, Suggestion};
use crate::types::TypeKind;

/// The procedures a member's default may call: the compiler answers them without running code.
const LAYOUT_PROCS: [&str; 2] = ["size_of", "align_of"];

/// The names of the variables `stmts` declare, which are a struct's members, in every branch of
/// a `#if`.
fn members(stmts: &[Stmt], out: &mut Vec<Sym>) {
    for stmt in stmts {
        match &stmt.kind {
            S::Decl(decl) if decl.kind == DeclKind::Var => {
                out.extend(decl.names.iter().map(|n| n.name));
            }
            S::StaticIf(branches) => {
                members(&branches.then_branch, out);
                members(&branches.else_branch, out);
            }
            _ => {}
        }
    }
}

/// Whether `node` reads one of `names`, in the bodies of nested procedures and structs too,
/// where a parameter or declaration of the same name hides it.
fn reads(node: Node<'_>, names: &[Sym]) -> bool {
    let mut found = false;

    walk_node(node, &mut Vec::new(), &mut |node, _| {
        let Some(expr) = node.expr() else {
            return !found;
        };

        match &expr.kind {
            E::Ident(name, _) => found |= names.contains(name),
            E::Proc(lit) => {
                let params = lit.header.params.iter().filter_map(|p| p.name);
                let body = lit.body().map_or(&[][..], |b| &b.stmts);

                found |= body_reads(body, params.map(|n| n.name).collect(), names);
            }
            E::Struct(lit) => {
                let params = lit.params.iter().filter_map(|p| p.name);

                found |= body_reads(&lit.body, params.map(|n| n.name).collect(), names);
            }
            _ => {}
        }

        !found
    });

    found
}

/// [`reads`] for the body of a nested declaration, which declares `own` and its variables.
fn body_reads(body: &[Stmt], mut own: Vec<Sym>, names: &[Sym]) -> bool {
    members(body, &mut own);
    let visible: Vec<Sym> = names.iter().copied().filter(|n| !own.contains(n)).collect();

    !visible.is_empty() && body.iter().any(|s| reads(Node::Stmt(s), &visible))
}

/// Whether a name between the tokens `before` and `after` is used as a procedure is: called as
/// a statement, or without arguments as a value (`p := name;`, `start(name)`), which a struct
/// with parameters is not. `name(...)` anywhere else can be a type.
fn is_procedure_use(before: Option<Tok>, after: Tok) -> bool {
    let called = after == Tok::Punct(P::LParen);
    let alone = matches!(after, Tok::Punct(P::RParen | P::Comma | P::Semi));

    match before {
        None => called,
        Some(Tok::Punct(P::Semi | P::LBrace | P::RBrace | P::RParen)) => called,
        Some(Tok::Punct(P::Eq | P::ColonEq | P::ColonColon | P::LParen | P::Comma)) => alone,
        Some(Tok::Directive(name)) => called && name.as_str() == "run",
        // `if ready name(...)`, `else name(...)`, `defer name(...)`: any word but those that a
        // type or a value follows.
        Some(Tok::Ident(word)) => {
            called
                && !matches!(
                    word.as_str(),
                    "using" | "return" | "case" | "xx" | "distinct"
                )
        }
        Some(Tok::Int(_) | Tok::Float(_) | Tok::Str(_)) => called,
        Some(_) => false,
    }
}

impl Compiler {
    /// `d`, an error about the local variable `local` in a compile-time expression, with the
    /// offer to write `struct` when `local` is a parameter of a procedure that reads as one.
    pub(super) fn suggest_struct(&self, d: &Diagnostic, local: EntityId) -> Option<Diagnostic> {
        let declared = self.entity(local).span;
        // The parameter's span is its own: an instance of the procedure has the same source.
        let (_, proc) = self.pr.iter().find(|(_, p)| {
            p.sig
                .as_ref()
                .is_some_and(|s| s.params.iter().any(|param| param.span == declared))
        })?;
        let header = &proc.lit.header;
        let body = proc.lit.body()?;
        let mut fields = Vec::new();

        members(&body.stmts, &mut fields);

        let would_compile = !fields.is_empty()
            && self.only_takes_parameters(header)
            && self.are_struct_parameters(header, &proc.sig.as_ref()?.params, &fields)
            && self.is_only_declaration(proc.name, header.span)
            && self.are_members(&body.stmts, &fields)
            && !self.is_used_as_procedure(proc.name, header.span.file);

        would_compile.then(|| {
            let name = proc.name;

            d.clone().with_suggestion(
                Suggestion::insert(
                    format!(
                        "if `{name}` is meant to be a struct, write `struct` before its parameters"
                    ),
                    header.span,
                    "struct ",
                    Applicability::MaybeIncorrect,
                )
                .with_action(format!("Make `{name}` a struct")),
            )
        })
    }

    /// Whether nothing stands between the parameters and the body: no results, and no directive
    /// such as `#expand` or `#c_call`.
    fn only_takes_parameters(&self, header: &ProcHeader) -> bool {
        let text = self.src.sources.snippet(header.span);

        header.returns.is_empty()
            && header.modify.is_empty()
            && header.operator.is_none()
            && text.starts_with('(')
            && text.ends_with(')')
    }

    /// Whether a struct could have the parameters of `header`: each has a type whose values an
    /// instance can be made for, and none is named like one of the members `fields`.
    fn are_struct_parameters(
        &self,
        header: &ProcHeader,
        params: &[super::procs::ParamInfo],
        fields: &[Sym],
    ) -> bool {
        header.params.iter().all(|p| {
            !p.using
                && !p.discard
                && !p.auto_bake
                && p.name.is_some_and(|n| !fields.contains(&n.name))
        }) && params.iter().all(|p| self.has_constant_values(p.ty))
    }

    /// Whether values of type `ty` are known while compiling, so not those that hold a pointer.
    fn has_constant_values(&self, ty: TypeId) -> bool {
        match self.ty.types.kind(ty) {
            TypeKind::Bool
            | TypeKind::Int {
                ..
            }
            | TypeKind::Float {
                ..
            }
            | TypeKind::String
            | TypeKind::Type
            | TypeKind::Proc(_)
            | TypeKind::Enum(_) => true,
            TypeKind::Array {
                elem, ..
            } => self.has_constant_values(*elem),
            _ => false,
        }
    }

    /// Whether `name` is declared as `name :: (...) { ... }` with the header at `header`, and
    /// has no other declaration beside that one: a struct has no overloads.
    fn is_only_declaration(&self, name: Sym, header: Span) -> bool {
        let is_this = |decl: &Decl| {
            let value = decl.value.get().map(|v| &v.kind);

            decl.kind == DeclKind::Const
                && decl.ty.is_none()
                && decl.names.len() == 1
                && matches!(value, Some(E::Proc(lit)) if lit.header.span == header)
        };
        let declaration = self.ns.entities.iter().find(|e| {
            e.name == name && matches!(&e.kind, EntityKind::Decl { decl, .. } if is_this(decl))
        });

        name.as_str() != "main"
            && declaration
                .and_then(|e| self.scope_names(e.scope, name))
                .is_some_and(|all| all.len() == 1)
    }

    /// Whether a struct could have the statements of a procedure's body, whose variables are
    /// `fields`: declarations, with defaults known while compiling.
    fn are_members(&self, stmts: &[Stmt], fields: &[Sym]) -> bool {
        stmts.iter().all(|stmt| match &stmt.kind {
            S::Decl(decl) => self.is_member(decl, fields),
            S::StaticIf(branches) => {
                !reads(Node::Expr(&branches.cond), fields)
                    && self.are_members(&branches.then_branch, fields)
                    && self.are_members(&branches.else_branch, fields)
            }
            // An anonymous `struct { ... }` or `union { ... }`, whose members are the outer's.
            S::Expr(expr) => matches!(expr.kind, E::Struct(_)) && !reads(Node::Expr(expr), fields),
            S::Assert(_) => !reads(Node::Stmt(stmt), fields),
            S::Empty => true,
            _ => false,
        })
    }

    fn is_member(&self, decl: &Decl, fields: &[Sym]) -> bool {
        let plain = !decl.backtick
            && decl.existing().is_empty()
            && decl.extra_values().is_empty()
            && decl.flags().is_empty()
            && decl.foreign().is_none();
        let value = decl.value.get();

        plain
            && !(decl.ty.as_ref()).is_some_and(|ty| reads(Node::Expr(ty), fields))
            && match decl.kind {
                DeclKind::Var => value.is_none_or(|v| self.is_default(v, fields)),
                DeclKind::Const => value.is_some_and(|v| {
                    !matches!(v.kind, E::UnknownDirective(_)) && !reads(Node::Expr(v), fields)
                }),
            }
    }

    /// Whether `value` can be a member's default, which is known while compiling. What it does
    /// not recognize it refuses.
    fn is_default(&self, value: &Expr, fields: &[Sym]) -> bool {
        let is_default = |e: &Expr| self.is_default(e, fields);

        match &value.kind {
            E::Int(..)
            | E::Float(..)
            | E::Str(_)
            | E::Bool(_)
            | E::Char(_)
            | E::Null
            | E::Uninit
            | E::InferredMember(_) => true,
            E::Ident(name, _) => !fields.contains(name) && !self.names_variable(*name),
            E::Unary(op, a) => !matches!(op, UnOp::Star | UnOp::Deref) && is_default(a),
            E::Binary(_, a, b) => is_default(a) && is_default(b),
            E::Member(base, ..) => is_default(base),
            E::Cast {
                ty,
                value,
                ..
            } => {
                is_default(value) && !(ty.as_ref()).is_some_and(|ty| reads(Node::Expr(ty), fields))
            }
            E::StructLit {
                fields: args, ..
            } => args
                .iter()
                .all(|a| a.target.is_none() && is_default(&a.value)),
            E::ArrayLit {
                elems, ..
            } => elems.iter().all(is_default),
            E::Call {
                callee, ..
            } => {
                matches!(&callee.kind, E::Ident(name, _) if LAYOUT_PROCS.contains(&name.as_str()))
                    && !reads(Node::Expr(value), fields)
            }
            _ => false,
        }
    }

    /// Whether a variable outside the procedure is called `name`.
    fn names_variable(&self, name: Sym) -> bool {
        self.ns.entities.iter().any(|e| {
            e.name == name
                && matches!(&e.kind, EntityKind::Decl { decl, .. } if decl.kind == DeclKind::Var)
        })
    }

    /// Whether the program uses `name`, declared in `declared`, as a procedure. The bodies that
    /// use it may not be checked, so this reads the tokens of the files that mention it.
    fn is_used_as_procedure(&self, name: Sym, declared: FileId) -> bool {
        let sources = &self.src.sources;
        let uses = |file: FileId| {
            let text = self.text_now(file);

            if !text.contains(name.as_str()) {
                return false;
            }

            let Ok(tokens) = crate::lexer::lex(file, text) else {
                return false;
            };

            (0..tokens.len().saturating_sub(1)).any(|i| {
                let before = i.checked_sub(1).map(|before| tokens[before].tok);

                tokens[i].tok == Tok::Ident(name) && is_procedure_use(before, tokens[i + 1].tok)
            })
        };
        let declared = sources
            .get(declared)
            .segment_of()
            .map_or(declared, |s| s.of);

        uses(declared)
            || (self.src.files.iter())
                .any(|f| f.id != declared && !self.is_library_file(f.id) && uses(f.id))
    }

    /// The text of `file` as it is now: an editor's compile holds it in the last segment that
    /// replaced a part of the file.
    fn text_now(&self, file: FileId) -> &str {
        let sources = &self.src.sources;
        let segment = (0..sources.len() as u32)
            .rev()
            .map(|id| sources.get(FileId(id)))
            .find(|source| source.segment_of().is_some_and(|s| s.of == file));

        &segment.unwrap_or_else(|| sources.get(file)).text
    }
}
