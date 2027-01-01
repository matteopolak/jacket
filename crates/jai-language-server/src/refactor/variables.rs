//! Extract and inline variable.
use jaic::ast::walk::{Node, walk, walk_node};
use jaic::ast::{
    BinOp, DeclKind, Expr, ExprKind as E, ForOver, ProcHeader, Stmt, StmtKind as S, UnOp,
};
use jaic::intern::Sym;
use jaic::source::{Span, line_end, line_start};

use super::exprs::{atomic, changes, contains_range, has_call, hoistable, suggest_name, type_like};
use super::text::{fresh, indent_at, starts_line, stmt_extent};
use super::tree::{in_list, plain_statement, proc_bodies, root};
use super::{Cx, EXTRACT, INLINE};
use crate::{CodeAction, Position};

/// The sort of a value that takes its type from where it is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Literal {
    Int,
    Float,
    /// A name that may be a constant's.
    Name,
    Other,
}

impl Literal {
    /// The sort of a value made of two.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Other, _) | (_, Self::Other) => Self::Other,
            (Self::Name, _) | (_, Self::Name) => Self::Name,
            (Self::Float, _) | (_, Self::Float) => Self::Float,
            _ => Self::Int,
        }
    }
}

impl Cx<'_> {
    // Extract into variable

    /// `foo(a + b)` with `a + b` selected becomes `value := a + b;` above and `foo(value)`.
    pub(super) fn extract_variable(&self, out: &mut Vec<CodeAction>) {
        let (a, b) = self.sel;

        if a >= b {
            return;
        }

        let Some(((e, extent), parents)) = self.find(false, |n, _| {
            let e = n.expr()?;
            let x = self.ex(e);
            // The selection may take in the parentheses written around the expression.
            let outer = e.extent();

            (x == (a, b)
                || (e.parenthesized() && (outer.start as usize, outer.end as usize) == (a, b)))
                .then_some((e, x))
        }) else {
            return;
        };

        if !hoistable(e) || type_like(e) {
            return;
        }

        // The statement the expression is evaluated in.
        let Some(at) = parents.iter().rposition(|n| n.stmt().is_some()) else {
            return;
        };
        let stmt = parents[at].stmt().unwrap();

        if !in_list(&parents[..at]) || !plain_statement(stmt) {
            return;
        }

        let (sa, _) = stmt_extent(self.text, stmt);

        if !starts_line(self.text, sa) {
            return;
        }

        // Moving the expression before the statement must not change when, or whether, it runs.
        if self.calls_before(stmt, a)
            && (has_call(e) || self.body_of(a).is_none_or(|b| self.reads(b, e, a).shared))
        {
            return;
        }

        for (k, node) in parents[at + 1..].iter().enumerate() {
            let Some(up) = node.expr() else {
                continue;
            };
            let below = parents[at + 1 + k + 1..]
                .first()
                .and_then(|n| n.expr())
                .unwrap_or(e);
            let below = self.ex(below);

            match &up.kind {
                E::Binary(BinOp::And | BinOp::Or, first, _) if self.ex(first) != below => return,
                E::Ifx {
                    cond, ..
                } if self.ex(cond) != below => return,
                E::Call {
                    callee, ..
                } if self.ex(callee) == below => return,
                E::Unary(UnOp::Star, _) => return,
                _ => {}
            }
        }

        if let Some(Node::Expr(up)) = parents.last()
            && matches!(&up.kind, E::Call { callee, .. } if self.ex(callee) == extent)
        {
            return;
        }

        match &stmt.kind {
            S::Decl(d) => {
                if d.kind != DeclKind::Var
                    || d.value.get().is_none_or(|v| self.ex(v) == extent)
                    || d.ty
                        .as_ref()
                        .is_some_and(|t| contains_range(self.ex(t), extent))
                {
                    return;
                }
            }
            S::Expr(x) if self.ex(x) == extent => return,
            S::Assign {
                lhs, ..
            } if lhs.iter().any(|l| contains_range(self.ex(l), extent)) => {
                return;
            }
            S::Switch(switch)
                if switch
                    .cases
                    .iter()
                    .flat_map(|c| &c.values)
                    .any(|v| contains_range(self.ex(v), extent)) =>
            {
                return;
            }
            S::For(f) if f.pointer_if.is_some() || f.reverse_if.is_some() => return,
            // `for *x` writes into the collection itself: a variable would hold a copy.
            S::For(f)
                if f.by_pointer
                    && let ForOver::Collection(c) = &f.over
                    && self.place_bases(c).any(|p| self.ex(p) == extent) =>
            {
                return;
            }
            _ => {}
        }

        let Some(annotation) = self.annotation(e, &parents, stmt, extent) else {
            return;
        };
        let name = fresh(self.text, &suggest_name(e));
        let indent = indent_at(self.text, sa);
        let value = self.slice(extent);
        let edits = vec![
            self.edit(
                line_start(self.text, sa),
                line_start(self.text, sa),
                match annotation {
                    Some(ty) => format!("{indent}{name}: {ty} = {value};{}", self.nl),
                    None => format!("{indent}{name} := {value};{}", self.nl),
                },
            ),
            self.edit(a, b, name),
        ];

        out.extend(self.action("Extract into variable".into(), EXTRACT, edits));
    }

    /// `place` and what it is a part of: `a.b[i]`, then `a.b`, then `a`.
    fn place_bases<'e>(&self, place: &'e Expr) -> impl Iterator<Item = &'e Expr> {
        std::iter::successors(Some(place), |p| match &p.kind {
            E::Member(base, ..) | E::Index(base, _) | E::Unary(UnOp::Deref, base) => Some(base),
            _ => None,
        })
    }

    /// The type the new variable's declaration has to write: `Some(None)` when `:=` gives
    /// the value the type it has where it is, `None` when that type is not known.
    fn annotation(
        &self,
        e: &Expr,
        parents: &[Node<'_>],
        stmt: &Stmt,
        extent: (usize, usize),
    ) -> Option<Option<String>> {
        let Some(sort) = self.takes_its_type(e) else {
            return Some(None);
        };
        let ty = self.type_where_it_is(e, parents, stmt, extent);
        let plain = match (sort, ty.as_deref()) {
            (Literal::Int, Some("s64" | "int" | "Any")) => true,
            (Literal::Float, Some("float32" | "float" | "Any")) => true,
            // A name declared elsewhere, which may be a constant: `:=` does when nothing
            // here says otherwise.
            (Literal::Name, None | Some("Any")) => true,
            // An index is an `int` anyway.
            (Literal::Int, None) => parents
                .last()
                .is_some_and(|n| matches!(n.expr().map(|e| &e.kind), Some(E::Index(..)))),
            _ => false,
        };

        if plain {
            Some(None)
        } else {
            ty.filter(|ty| ty != "Any" && !ty.contains('$')).map(Some)
        }
    }

    /// What sort of value `e` is when its type comes from where it is written: a number, an
    /// untyped constant, `.MEMBER`, `null`, `xx` and what is made of only those.
    fn takes_its_type(&self, e: &Expr) -> Option<Literal> {
        match &e.kind {
            E::Int(..) | E::Char(_) => Some(Literal::Int),
            E::Float(..) => Some(Literal::Float),
            E::InferredMember(..)
            | E::Null
            | E::Cast {
                ty: None, ..
            } => Some(Literal::Other),
            E::Unary(UnOp::Neg | UnOp::BitNot, a) => self.takes_its_type(a),
            E::Binary(op, a, b)
                if !matches!(op, BinOp::Eq | BinOp::Ne | BinOp::And | BinOp::Or) =>
            {
                Some(self.takes_its_type(a)?.and(self.takes_its_type(b)?))
            }
            E::Ifx {
                then_value: Some(a),
                else_value: Some(b),
                ..
            } => Some(self.takes_its_type(a)?.and(self.takes_its_type(b)?)),
            // Not a local of this code: an untyped constant takes its type from its place,
            // and writing that type is right for anything else the name may be.
            E::Ident(..) if self.variable_type(e).is_none() => Some(Literal::Name),
            _ => None,
        }
    }

    /// The type the context gives `e`: the parameter it is passed to, the other side of an
    /// operator, the variable it is assigned to or the result it is returned as.
    fn type_where_it_is(
        &self,
        e: &Expr,
        parents: &[Node<'_>],
        stmt: &Stmt,
        extent: (usize, usize),
    ) -> Option<String> {
        if let Some(ty) = self.parameter_type(extent) {
            return Some(ty);
        }

        if let Some(Expr {
            kind: E::Binary(op, a, b),
            ..
        }) = parents.last().and_then(|n| n.expr())
            && !matches!(op, BinOp::Shl | BinOp::Shr | BinOp::And | BinOp::Or)
        {
            let other = if self.ex(a) == self.ex(e) {
                b
            } else {
                a
            };

            return self.variable_type(other);
        }

        match &stmt.kind {
            S::Assign {
                lhs,
                rhs,
                ..
            } if lhs.len() == 1 && rhs.len() == 1 && self.ex(&rhs[0]) == extent => {
                self.variable_type(&lhs[0])
            }
            S::Return {
                values, ..
            } => {
                let at = values.iter().position(|v| self.ex(&v.value) == extent)?;

                self.procedure_around(extent)?
                    .returns
                    .get(at)?
                    .ty
                    .as_ref()
                    .map(|t| self.slice(self.ex(t)).to_string())
            }
            _ => None,
        }
    }

    /// The header of the innermost procedure whose body holds `extent`.
    fn procedure_around(&self, extent: (usize, usize)) -> Option<&ProcHeader> {
        let mut best: Option<(usize, &ProcHeader)> = None;

        walk(&self.file.stmts, &mut |n, _| {
            if let Node::Expr(x) = n
                && let E::Proc(lit) = &x.kind
                && let Some(body) = lit.body()
            {
                let (a, b) = (body.span.start as usize, body.span.end as usize);

                if a <= extent.0 && extent.1 <= b && best.is_none_or(|(size, _)| b - a < size) {
                    best = Some((b - a, &lit.header));
                }
            }

            true
        });

        best.map(|(_, header)| header)
    }

    /// The declared type of the parameter the argument at `extent` is passed to.
    fn parameter_type(&self, extent: (usize, usize)) -> Option<String> {
        self.session
            .checked(self.uri, |a, placement| {
                placement
                    .parts(extent.0..extent.1)
                    .into_iter()
                    .flat_map(|(part, range)| a.compiler.ide_argument_types(part, range))
                    .find(|(span, _)| placement.to_doc_range(*span) == Some(extent))
                    .map(|(_, ty)| ty)
            })
            .flatten()
    }

    /// The type of the variable or parameter `e` names.
    fn variable_type(&self, e: &Expr) -> Option<String> {
        if !matches!(e.kind, E::Ident(_, _)) {
            return None;
        }

        let declared = self.declaration_of(e)?;
        let is_it = |name: Span| self.position_of(name) == Some(declared);

        if let Some(p) = self.procedure_around(self.ex(e)).and_then(|header| {
            header
                .params
                .iter()
                .find(|p| p.name.is_some_and(|n| is_it(n.span)))
        }) {
            return p.ty.as_ref().map(|t| self.slice(self.ex(t)).to_string());
        }

        self.find(true, |n, _| {
            let S::Decl(d) = &n.stmt()?.kind else {
                return None;
            };

            if d.kind != DeclKind::Var {
                return None;
            }

            let index = d.names.iter().position(|n| is_it(n.span))?;

            Some(self.type_of_decl(d, index))
        })?
        .0
    }

    /// Where the name `e` is declared, when that is one place in this document.
    fn declaration_of(&self, e: &Expr) -> Option<Position> {
        let found = self
            .session
            .definition(self.uri, self.position_of(e.span)?)
            .ok()?;

        match found.as_slice() {
            [one] if one.uri == self.uri.as_str() => Some(one.range.start),
            _ => None,
        }
    }

    /// Where `span` of this document starts.
    fn position_of(&self, span: Span) -> Option<Position> {
        let span = crate::analysis::Span::new(span.start as usize, span.end as usize);

        self.session
            .range_of(self.uri, span)
            .map(|range| range.start)
    }

    // Inline variable

    /// `x := a + b;` with every use of `x` replaced by `a + b`, when `x` is never changed.
    pub(super) fn inline_variable(&self, out: &mut Vec<CodeAction>) {
        let (a, b) = self.sel;
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let from = self.text[..a]
            .char_indices()
            .rev()
            .take_while(|(_, c)| word(*c))
            .last()
            .map_or(a, |(i, _)| i);
        let to = a + self.text[a..]
            .find(|c: char| !word(c))
            .unwrap_or(self.text.len() - a);

        if from >= to || b > to {
            return;
        }

        // Only a variable of a body here is inlined. The references of any other name (a
        // procedure's, say) are looked for in every program, so they are not asked for.
        let written = &self.text[from..to];
        let local = self.find(false, |n, _| {
            let S::Decl(d) = &n.stmt()?.kind else {
                return None;
            };
            let span = d.names.first()?.span;

            (self.text.get(span.start as usize..span.end as usize) == Some(written)).then_some(())
        });

        if local.is_none() {
            return;
        }

        let Ok(doc) = self.session.document(self.uri) else {
            return;
        };
        let Ok(position) = doc.index.position(self.text, from) else {
            return;
        };
        let Ok(refs) = self.session.references(self.uri, position, true) else {
            return;
        };
        let mut spans: Vec<(usize, usize)> = Vec::new();

        for r in &refs {
            if r.uri != self.uri.as_str() {
                return;
            }

            let s = doc.index.byte(self.text, r.range.start);
            let e = doc.index.byte(self.text, r.range.end);

            spans.push((s, e));
        }

        if !spans.contains(&(from, to)) {
            return;
        }

        // The declaration among the references.
        let Some(((decl, stmt_at), parents)) = self.find(false, |n, _| {
            let s = n.stmt()?;
            let S::Decl(d) = &s.kind else {
                return None;
            };
            let name = d.names.first()?;
            let at = name.span.start as usize;

            (spans.contains(&(at, name.span.end as usize))).then_some((d.clone(), s))
        }) else {
            return;
        };
        let d = &*decl;

        if d.names.len() != 1
            || d.kind != DeclKind::Var
            || d.ty.is_some()
            || !d.extra_values().is_empty()
            || d.using
            || d.backtick
            || d.as_
            || d.align().is_some()
            || !d.flags().is_empty()
            || !d.notes.is_empty()
            || !d.existing().is_empty()
        {
            return;
        }

        let Some(value) = d.value.get() else {
            return;
        };

        if matches!(value.kind, E::Uninit | E::Proc(_) | E::Block(_)) {
            return;
        }

        let name = d.names[0];

        if !in_list(&parents) {
            return;
        }

        let (sa, sb) = stmt_extent(self.text, stmt_at);
        let (la, lb) = (line_start(self.text, sa), line_end(self.text, sb));

        if !starts_line(self.text, sa) || !self.text[sb..lb].trim().is_empty() {
            return;
        }

        let uses: Vec<(usize, usize)> = spans
            .iter()
            .copied()
            .filter(|&s| s != (name.span.start as usize, name.span.end as usize))
            .collect();

        if uses.is_empty() {
            return;
        }

        let value_extent = self.ex(value);
        let calls = has_call(value);

        if calls && uses.len() > 1 {
            return;
        }

        // Find each use in the tree of the body holding the declaration.
        let Some(body) = self.roots.iter().filter(|r| r.in_proc).find(|r| {
            r.stmts
                .iter()
                .any(|s| contains_range(stmt_extent(self.text, s), (sa, sb)))
        }) else {
            return;
        };
        let mut texts: Vec<((usize, usize), String)> = Vec::new();
        let mut bad = false;
        let value_text = self.slice(value_extent);
        let atom = atomic(value);

        walk(body.stmts, &mut |n, parents| {
            let Some(x) = n.expr() else {
                return true;
            };
            let at = self.ex(x);

            if !matches!(x.kind, E::Ident(n, _) if n == name.name) || !uses.contains(&at) {
                return true;
            }

            if changes(parents, x) {
                bad = true;
            }

            let wrap = !atom
                && match parents.last() {
                    Some(Node::Stmt(_)) => false,
                    Some(Node::Expr(up)) => !matches!(&up.kind, E::Call { args, .. }
                        if args.iter().any(|a| self.ex(&a.value) == at)),
                    None => false,
                };

            texts.push((
                at,
                if wrap {
                    format!("({value_text})")
                } else {
                    value_text.to_string()
                },
            ));
            true
        });

        // A use the walk did not reach (inside a lambda, say) cannot be checked.
        if bad || texts.len() != uses.len() || self.value_may_differ(body.stmts, value, sb, &uses) {
            return;
        }

        let mut edits =
            vec![self.edit(la, (lb + self.nl.len()).min(self.text.len()), String::new())];

        edits.extend(texts.into_iter().map(|((s, e), t)| self.edit(s, e, t)));
        out.extend(self.action(
            format!("Inline variable `{}`", name.name.as_str()),
            INLINE,
            edits,
        ));
    }

    /// Is there a call in `stmt` that has run by the time the expression at `at` does?
    fn calls_before(&self, stmt: &Stmt, at: usize) -> bool {
        let mut found = false;

        walk(std::slice::from_ref(stmt), &mut |n, _| {
            if let Some(x) = n.expr()
                && matches!(x.kind, E::Call { .. })
                && self.ex(x).1 <= at
            {
                found = true;
            }

            !found
        });
        found
    }

    /// The statements of the procedure body around `at`.
    fn body_of(&self, at: usize) -> Option<&[Stmt]> {
        self.roots
            .iter()
            .filter(|r| r.in_proc)
            .find(|r| self.around(r.stmts, at))
            .map(|r| r.stmts)
    }

    fn around(&self, stmts: &[Stmt], at: usize) -> bool {
        stmts.first().zip(stmts.last()).is_some_and(|(a, b)| {
            stmt_extent(self.text, a).0 <= at && at <= stmt_extent(self.text, b).1
        })
    }

    /// What `value`, at `at` in `body`, reads.
    fn reads(&self, body: &[Stmt], value: &Expr, at: usize) -> Reads {
        let mut names = Vec::new();
        let mut memory = false;

        walk_node(Node::Expr(value), &mut Vec::new(), &mut |n, _| {
            match n.expr().map(|x| &x.kind) {
                Some(E::Ident(name, _)) => names.push(*name),
                Some(E::Member(..) | E::Index(..) | E::Unary(UnOp::Deref, _)) => memory = true,
                _ => {}
            }

            true
        });

        let mut locals = Vec::new();
        let mut addressed = false;

        walk(body, &mut |n, _| {
            match n {
                Node::Stmt(s) => {
                    if let S::Decl(d) = &s.kind {
                        locals.extend(d.names.iter().map(|n| n.name));
                    }
                }
                Node::Expr(x) => {
                    if let E::Unary(UnOp::Star, inner) = &x.kind {
                        addressed |= root(inner).is_some_and(|r| names.contains(&r));
                    }
                }
            }

            true
        });

        let mut procs = Vec::new();

        if let Some(file) = self.roots.first() {
            proc_bodies(file.stmts, &mut procs);
        }

        for (header, block) in procs {
            if self.around(&block.stmts, at) {
                locals.extend(header.params.iter().filter_map(|p| p.name).map(|n| n.name));
            }
        }

        let shared = memory || addressed || names.iter().any(|n| !locals.contains(n));

        Reads {
            names,
            shared,
        }
    }

    /// Might `value`, computed at a use after `from` rather than where it is declared, be
    /// something else: a name it reads written or declared again, or the memory it reads
    /// (or a global) changed by an assignment or a call?
    fn value_may_differ(
        &self,
        body: &[Stmt],
        value: &Expr,
        from: usize,
        uses: &[(usize, usize)],
    ) -> bool {
        let Reads {
            names: reads,
            shared,
        } = self.reads(body, value, from);

        if reads.is_empty() && !shared && !has_call(value) {
            return false;
        }

        // A use inside a loop runs again after whatever follows it there.
        let mut to = uses.iter().map(|u| u.1).max().unwrap_or(from);

        walk(body, &mut |n, _| {
            if let Node::Stmt(s) = n {
                let (a, b) = stmt_extent(self.text, s);

                if a >= from && uses.iter().any(|&u| contains_range((a, b), u)) {
                    match s.kind {
                        S::For(_) | S::While(_) => to = to.max(b),
                        // It runs when its scope ends, after whatever follows it.
                        S::Defer {
                            ..
                        } => to = usize::MAX,
                        _ => {}
                    }
                }
            }

            true
        });

        let ordered = has_call(value);
        let mut differs = false;

        walk(body, &mut |n, _| {
            match n {
                Node::Stmt(s) if stmt_extent(self.text, s).0 >= from => {
                    if stmt_extent(self.text, s).0 >= to {
                        return false;
                    }

                    match &s.kind {
                        S::Decl(d) => differs |= d.names.iter().any(|n| reads.contains(&n.name)),
                        S::Assign {
                            lhs, ..
                        } => {
                            differs |= ordered
                                || lhs.iter().any(|l| {
                                    root(l).is_some_and(|r| reads.contains(&r))
                                        || (shared && !matches!(l.kind, E::Ident(_, _)))
                                });
                        }
                        // A loop declares its iterator and index, `it` and `it_index`
                        // unless it names them.
                        S::For(f) => {
                            differs |= [(f.it, "it"), (f.index, "it_index")]
                                .into_iter()
                                .map(|(written, name)| {
                                    written.map_or_else(|| Sym::intern(name), |w| w.name)
                                })
                                .any(|n| reads.contains(&n));
                        }
                        S::While(w) if w.bind_label => {
                            differs |= w.label.is_some_and(|l| reads.contains(&l.name));
                        }
                        _ => {}
                    }
                }
                Node::Expr(x) => {
                    let (a, b) = self.ex(x);

                    if a >= from && a < to {
                        match &x.kind {
                            // A call taking the use as an argument runs after it.
                            E::Call {
                                ..
                            } if !uses.iter().any(|&u| contains_range((a, b), u)) => {
                                differs |= shared || ordered;
                            }
                            E::Unary(UnOp::Star, inner) => {
                                differs |= root(inner).is_some_and(|r| reads.contains(&r));
                            }
                            _ => {}
                        }
                    }
                }
                Node::Stmt(_) => {}
            }

            !differs
        });
        differs
    }
}

/// The names a value reads, and whether another procedure or a pointer can change what it
/// reads (memory, a global, or a local whose address is taken).
struct Reads {
    names: Vec<Sym>,
    shared: bool,
}
