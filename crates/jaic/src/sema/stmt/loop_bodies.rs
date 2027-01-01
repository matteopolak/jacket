use crate::diagnostics::Code;
use crate::sema::calls::binop_text;
use crate::sema::{Compiler, ProcId, Result, ScopeId, Span, Sym, TypeId, ast, err_help};

/// The variable a place expression starts from: `a` in `a`, `a.b` and `a[i].b`.
fn root_name(expr: &ast::Expr) -> Option<Sym> {
    use ast::ExprKind as E;

    match &expr.kind {
        E::Ident(name, _) => Some(*name),
        E::Member(inner, ..) | E::Index(inner, _) => root_name(inner),
        _ => None,
    }
}

/// Whether a loop body over `iterated` cannot write the array it reads: it only reads, declares
/// locals, assigns to plain variables other than the array's own, and takes branches. Any call,
/// insertion or write through a member, index or pointer might, so such a body gets a copy of
/// each element it names by value.
///
/// ```jai
/// for item: items total += item.weight;   // reads only: no copy
/// for item: items add(*items, item);      // a call: copies each element
/// ```
pub(super) fn leaves_array_alone(body: &ast::Stmt, iterated: &ast::Expr) -> bool {
    use ast::{ExprKind as E, StmtKind as S, walk::Node};

    let Some(root) = root_name(iterated) else {
        return false;
    };
    let mut alone = true;
    let mut stack = Vec::new();

    ast::walk::walk_node(Node::Stmt(body), &mut stack, &mut |node, _| {
        let allowed = match node {
            Node::Expr(e) => matches!(
                e.kind,
                E::Ident(_, _)
                    | E::Int(..)
                    | E::Float(..)
                    | E::Str(_)
                    | E::Bool(_)
                    | E::Null
                    | E::Binary(..)
                    | E::Unary(..)
                    | E::Member(..)
                    | E::Index(..)
                    | E::Cast { .. }
                    | E::InferredMember(_)
            ),
            Node::Stmt(st) => match &st.kind {
                S::Assign {
                    lhs, ..
                } => lhs
                    .iter()
                    .all(|target| matches!(&target.kind, E::Ident(name, _) if *name != root)),
                S::Decl(_)
                | S::Expr(_)
                | S::Block(_)
                | S::If {
                    ..
                }
                | S::Switch(_)
                | S::While(_)
                | S::For(_)
                | S::Break(_)
                | S::Continue(_)
                | S::Return {
                    ..
                }
                | S::Case(_)
                | S::Empty => true,
                _ => false,
            },
        };

        alone &= allowed;
        alone
    });

    alone
}

/// The operators `body` writes, as `operator` declarations name them.
fn operator_texts(body: &ast::Stmt) -> Vec<String> {
    use ast::{AssignOp, ExprKind as E, StmtKind as S, UnOp, walk::Node};

    let mut texts = Vec::new();
    let mut add = |text: String| {
        if !texts.contains(&text) {
            texts.push(text);
        }
    };
    let mut stack = Vec::new();

    ast::walk::walk_node(Node::Stmt(body), &mut stack, &mut |node, _| {
        match node {
            Node::Expr(e) => match &e.kind {
                E::Binary(op, ..) => {
                    add(binop_text(*op).to_owned());

                    // `!=` is what a `==` answers, negated.
                    if *op == ast::BinOp::Ne {
                        add("==".to_owned());
                    }
                }
                E::Unary(UnOp::Neg, _) => add("-".to_owned()),
                E::Unary(UnOp::Not, _) => add("!".to_owned()),
                E::Unary(UnOp::BitNot, _) => add("~".to_owned()),
                E::Index(..) => add("[]".to_owned()),
                _ => {}
            },
            Node::Stmt(st) => match &st.kind {
                S::Assign {
                    op: AssignOp::Op(op),
                    ..
                } => {
                    add(binop_text(*op).to_owned());
                    add(format!("{}=", binop_text(*op)));
                }
                S::Switch(_) => add("==".to_owned()),
                _ => {}
            },
        }

        true
    });

    texts
}

fn needs_the_element(body: &ast::Stmt, name: Sym) -> bool {
    use ast::{ExprKind as E, StmtKind as S, UnOp, walk::Node};

    let mut found = false;
    let mut stack = Vec::new();

    ast::walk::walk_node(Node::Stmt(body), &mut stack, &mut |node, _| {
        match node {
            Node::Expr(e) => {
                if let E::Unary(UnOp::Star, operand) = &e.kind
                    && root_name(operand) == Some(name)
                {
                    found = true;
                }
            }
            Node::Stmt(st) => found |= matches!(st.kind, S::Remove(_)),
        }

        !found
    });

    found
}

impl Compiler {
    /// Whether the loop variable `it_name` can name the element itself instead of a copy: the
    /// body cannot write the array, it takes the variable's address (`return *it`), which has to
    /// be the element's, or it removes elements (`remove it`, after which the variable shows the
    /// element that moved in). An operator the program overloads is a call, which might write.
    ///
    /// ```jai
    /// find :: (entries: [] Entry) -> *Entry { for entries if it.hit return *it; return null; }
    /// ```
    pub(super) fn names_element_in_place(
        &mut self,
        scope: ScopeId,
        body: &ast::Stmt,
        iterated: &ast::Expr,
        (it_name, elem): (Sym, TypeId),
    ) -> Result<bool> {
        if needs_the_element(body, it_name) {
            return Ok(true);
        }

        if !leaves_array_alone(body, iterated) {
            return Ok(false);
        }

        for text in operator_texts(body) {
            let procs = self.operand_operator_candidates(scope, &text, &[elem])?;

            // The standard library's operators read their operands and nothing of the program's.
            if procs
                .iter()
                .any(|&p| !self.is_library_file(self.proc(p).span.file))
            {
                return Ok(false);
            }
        }

        Ok(true)
    }

    /// Only a macro can insert a `for` loop's body: a call of another `for_expansion` would drop it.
    pub(super) fn check_expansion_is_macro(&self, procs: &[ProcId], span: Span) -> Result<()> {
        if let Some(&first) = procs.first()
            && !procs.iter().any(|&p| self.proc(p).is_macro)
        {
            let name = self.proc(first).name;

            return err_help(
                Code::CannotIterateOver,
                span,
                format!("`{name}` expands a `for` loop, so it has to be a macro"),
                format!("add `#expand` to the declaration of `{name}`"),
            );
        }

        Ok(())
    }
}
