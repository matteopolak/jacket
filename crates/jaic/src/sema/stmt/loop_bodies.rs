use crate::diagnostics::Code;
use crate::sema::{Compiler, ProcId, Result, Span, Sym, ast, err_help};

/// The variable a place expression starts from: `a` in `a`, `a.b` and `a[i].b`.
fn root_name(expr: &ast::Expr) -> Option<Sym> {
    use ast::ExprKind as E;

    match &expr.kind {
        E::Ident(name) => Some(*name),
        E::Member(inner, _) | E::Index(inner, _) => root_name(inner),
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
                E::Ident(_)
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
                    .all(|target| matches!(&target.kind, E::Ident(name) if *name != root)),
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

/// Whether the loop variable `it_name` can name the element itself instead of a copy: the body
/// cannot write the array, it takes the variable's address (`return *it`), which has to be the
/// element's, or it removes elements (`remove it`, after which the variable shows the element that
/// moved in).
///
/// ```jai
/// find :: (entries: [] Entry) -> *Entry { for entries if it.hit return *it; return null; }
/// ```
pub(super) fn names_element_in_place(body: &ast::Stmt, iterated: &ast::Expr, it_name: Sym) -> bool {
    leaves_array_alone(body, iterated) || needs_the_element(body, it_name)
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
