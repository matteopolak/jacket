//! Replacing the body of one procedure in a finished compile: the new text is parsed alone, set
//! in a source of its own, and checked again. Nothing after the body in its file moves.
use std::sync::Arc;

use crate::ast::{self, ExprKind as E, StmtKind as S, walk::Node};
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::value::ProcId;
use crate::source::SourceFile;

/// Why a body could not be replaced in place; the caller checks the whole program instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The compile records no editor facts, or never checked this body.
    NotChecked,
    /// The procedure has no body, or is polymorphic or a macro: its body is checked once per
    /// use, not once.
    NoSingleBody,
    /// The old or the new body declares a procedure, type, import or compile-time run of its
    /// own, which the compile keeps beyond the body.
    Declares,
    /// The new text is not one block that ends where the text ends.
    Syntax,
}

impl Compiler {
    /// Replace the body of `id` by `text`, the new text of the block from its `{` to its `}`,
    /// and check it again. What the old body recorded is taken back, so the facts end as a
    /// fresh compile of the edited file leaves them; errors in the new body are recorded as
    /// they are for any body. `Err` means nothing changed.
    ///
    /// The text becomes a source of its own (see `SourceFile::segment`), so the spans of
    /// everything outside the body stay as they were and the cost is that of the body.
    pub fn ide_replace_body(&mut self, id: ProcId, text: &str) -> Result<(), Refused> {
        let info = self.proc(id);

        if self.ed.facts().is_none() || info.body_state != BodyState::Done {
            return Err(Refused::NotChecked);
        }

        let Some(old) = info.lit.body.as_ref() else {
            return Err(Refused::NoSingleBody);
        };

        if info.is_poly || info.is_macro || !info.instances.is_empty() {
            return Err(Refused::NoSingleBody);
        }

        if !is_plain(&old.stmts) {
            return Err(Refused::Declares);
        }

        let (lit, header, span) = (info.lit.clone(), info.lit.header.clone(), old.span);
        let (file, first, last) = self.block_lines(span);
        let source = self.src.sources.get(span.file);
        let (path, column) = (source.path.clone(), source.line_col(span.start).1);
        let padded: Arc<str> = format!("{}{text}", " ".repeat(column as usize - 1)).into();
        let segment = SourceFile::segment(path, padded.clone(), file, first, last);
        let seg = self.src.sources.add_segment(segment);
        let tokens = crate::lexer::lex(seg, &padded).map_err(|_| Refused::Syntax)?;
        let body = crate::parser::parse_block(&padded, tokens).map_err(|_| Refused::Syntax)?;

        if !is_plain(&body.stmts) {
            return Err(Refused::Declares);
        }

        let new = ast::ProcLit {
            header,
            body: Some(body),
        };

        drop(lit);
        self.pr.procs[id.0 as usize].lit = Arc::new(new);
        let _ = self.ide_recheck_body(id);
        Ok(())
    }

    /// The file whose own text numbers the lines of the block at `span`, and the first and last
    /// of them: for a block already replaced, the lines the first replacement took.
    fn block_lines(&self, span: crate::source::Span) -> (crate::source::FileId, u32, u32) {
        let source = self.src.sources.get(span.file);

        match source.segment_of() {
            Some(segment) => (segment.of, segment.line, segment.last),
            None => (
                span.file,
                source.line_col(span.start).0,
                source
                    .line_col(span.end.saturating_sub(1).max(span.start))
                    .0,
            ),
        }
    }
}

/// Whether `stmts` declare nothing the compile keeps after the body is checked again: no
/// procedure, struct, enum, `#run`, `#insert`, `#code`, `#import`, `#load` or assembly.
fn is_plain(stmts: &[ast::Stmt]) -> bool {
    let mut plain = true;

    ast::walk::walk(stmts, &mut |node, _| {
        let declares = match node {
            Node::Expr(e) => matches!(
                e.kind,
                E::Proc(_)
                    | E::Struct(_)
                    | E::Enum(_)
                    | E::Run { .. }
                    | E::Code(_)
                    | E::Insert(_)
                    | E::Asm(_)
            ),
            Node::Stmt(s) => matches!(
                s.kind,
                S::Run(_) | S::Insert(_) | S::Import(_) | S::Load { .. } | S::AddContext(_)
            ),
        };

        plain &= !declares;
        plain
    });
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_that_declares_something_is_not_plain() {
        let parse = |text: &str| {
            let tokens = crate::lexer::lex(crate::source::FileId(0), text).unwrap();

            crate::parser::parse_block(text, tokens).unwrap()
        };

        assert!(is_plain(&parse("{ x := 1; y := x + 2; }").stmts));
        assert!(!is_plain(&parse("{ f := () { }; }").stmts));
        assert!(!is_plain(&parse("{ #run foo(); }").stmts));
        assert!(!is_plain(&parse("{ P :: struct { a: int; }; }").stmts));
    }
}
