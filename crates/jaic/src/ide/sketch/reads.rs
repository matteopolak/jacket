//! Whether compile-time code written in a sketched procedure reads a value the sketch made up.
//! Its parameters, `$T`s and locals are stand-ins, and so is a constant made from one; code
//! naming any of them would run with values no build gives it, side effects included.
use crate::ast::{self, DeclKind, ExprKind as E, StmtKind as S};
use crate::fxhash::HashSet;
use crate::intern::Sym;
use crate::lexer::{P, Tok, Token};
use crate::sema::{Compiler, ProcId};
use crate::source::Span;

/// The procedure being sketched.
#[derive(Debug)]
pub(crate) struct Sketched {
    id: ProcId,
    body: Span,
}

fn within(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

/// Whether `tokens` name something in `names`. A member (`x.name`) names nothing.
fn names_any(tokens: &[Token], names: &HashSet<Sym>) -> bool {
    tokens.iter().enumerate().any(|(i, t)| {
        matches!(t.tok, Tok::Ident(name) if names.contains(&name))
            && (i == 0 || tokens[i - 1].tok != Tok::Punct(P::Dot))
    })
}

impl Compiler {
    pub(super) fn ide_sketched(&self, id: ProcId) -> Option<Sketched> {
        Some(Sketched {
            id,
            body: self.proc(id).lit.body_span()?,
        })
    }

    /// The text at `span`, as tokens; none when it cannot be lexed.
    fn tokens_at(&self, span: Span) -> Vec<Token> {
        let source = self.src.sources.get(span.file);

        source
            .text
            .get(span.start as usize..span.end as usize)
            .and_then(|text| crate::lexer::lex(span.file, text).ok())
            .map_or_else(Vec::new, |tokens| tokens.into_parts().0)
    }

    /// Whether the compile-time code at `code` is part of the procedure being sketched and names
    /// a stand-in of it.
    pub(crate) fn reads_stand_ins(&self, code: Span) -> bool {
        let Some(sketched) = self.ct.sketched.as_ref().filter(|s| within(s.body, code)) else {
            return false;
        };
        let names = self.stand_in_names(sketched.id, code);

        names_any(&self.tokens_at(code), &names)
    }

    /// The names of procedure `id` whose values its sketch made up, as `code` sees them: what
    /// `code` declares itself is its own.
    fn stand_in_names(&self, id: ProcId, code: Span) -> HashSet<Sym> {
        let p = self.proc(id);
        let lit = p.lit.clone();
        let mut names: HashSet<Sym> = lit
            .header
            .params
            .iter()
            .filter_map(|param| Some(param.name?.name))
            .collect();
        let Some(body) = lit.body() else {
            return names;
        };

        // The `$T`s, written anywhere in the header.
        if p.span.file == body.span.file && p.span.start < body.span.start {
            let header = self.tokens_at(Span {
                end: body.span.start,
                ..p.span
            });

            for pair in header.windows(2) {
                if let (Tok::Punct(P::Dollar), Tok::Ident(name)) = (pair[0].tok, pair[1].tok) {
                    names.insert(name);
                }
            }
        }

        // Locals are stand-ins; a constant is one when what it is made from names one.
        let mut constants: Vec<&ast::Decl> = Vec::new();

        ast::walk::walk(&body.stmts, &mut |node, _| {
            match node.stmt().map(|s| (s.span, &s.kind)) {
                Some((_, S::Decl(decl))) if !within(code, decl.span) => match decl.kind {
                    DeclKind::Const => constants.push(decl),
                    DeclKind::Var => names.extend(decl.names.iter().map(|n| n.name)),
                },
                Some((span, S::For(each))) if !within(code, span) => {
                    let named = [each.it, each.index].into_iter().flatten();

                    names.extend(named.map(|n| n.name));
                    names.extend(["it", "it_index"].map(Sym::intern));
                }
                _ => {}
            }

            true
        });

        // Until nothing changes, so constants may name each other in any order, or in a cycle.
        loop {
            let before = names.len();

            constants.retain(|decl| {
                // A procedure of the body may take or return the stand-in types.
                let procedure = matches!(decl.value.get().map(|v| &v.kind), Some(E::Proc(_)));
                let depends = procedure || names_any(&self.tokens_at(decl.span), &names);

                if depends {
                    names.extend(decl.names.iter().map(|n| n.name));
                }

                !depends
            });

            if names.len() == before {
                break;
            }
        }

        names
    }
}
