//! Replacing the body of one procedure in a finished compile: the new text is parsed alone, set
//! in a source of its own, and checked again. Nothing after the body in its file moves.
use std::sync::Arc;

use crate::ast::{self, ExprKind as E, StmtKind as S, walk::Node};
use crate::diagnostics::Diagnostic;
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
    /// Replace the body of `id` by the block at `body` (its `{` to its `}`) of `text`, the
    /// whole file as it is now, and check it again. What the old body recorded is taken back, so
    /// the facts end as a fresh compile of the edited file leaves them; errors in the new body
    /// are returned, and the old body's warnings are dropped. `Err` means nothing changed.
    ///
    /// `text` becomes a source of its own (see `SourceFile::segment`) that only the new body
    /// points into, at the offsets it has in `text`; the spans of everything else stay as they
    /// were, so the cost is that of the body.
    pub fn ide_replace_body(
        &mut self,
        id: ProcId,
        text: &Arc<str>,
        body: std::ops::Range<usize>,
    ) -> Result<Vec<Diagnostic>, Refused> {
        let info = self.proc(id);

        if self.ed.facts().is_none() || !self.body_was_checked(id) {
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

        let (header, span) = (info.lit.header.clone(), old.span);
        let (file, first, last) = self.block_lines(span);
        let path = self.src.sources.get(span.file).path.clone();
        let source = SourceFile::segment(path, text.clone(), file, (first, last), body.start);
        let seg = self.src.sources.add_file(source);
        let mut tokens = crate::lexer::lex(seg, text.get(body.clone()).ok_or(Refused::Syntax)?)
            .map_err(|_| Refused::Syntax)?;

        for token in &mut tokens {
            token.span.start += body.start as u32;
            token.span.end += body.start as u32;
        }

        let block = crate::parser::parse_block(text, tokens).map_err(|_| Refused::Syntax)?;

        if !is_plain(&block.stmts) {
            return Err(Refused::Declares);
        }

        let lines = text[body].matches('\n').count() as u32 + 1;

        self.src.sources.replace_lines(file, first, last, lines);
        self.diag.warnings.retain(|w| {
            !(w.span.file == span.file && span.start <= w.span.start && w.span.end <= span.end)
        });
        self.pr.procs[id.0 as usize].lit = Arc::new(ast::ProcLit {
            header,
            body: Some(block),
        });
        let _ = self.ide_recheck_body(id);

        Ok(self
            .ed
            .facts_mut()
            .map(|ide| ide.errors.take_all())
            .unwrap_or_default())
    }

    /// The procedure whose body block contains `start..end` of `file` (the innermost one), and
    /// the block's span: what a caller needs to ask for that body to be replaced. `file` is
    /// the file a body's spans are in, so the segment of a body already replaced, not the file
    /// it came from. A body the edit touches the braces of is not found.
    pub fn ide_body_containing(
        &self,
        file: crate::source::FileId,
        start: u32,
        end: u32,
    ) -> Option<(ProcId, crate::source::Span)> {
        self.pr
            .procs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((ProcId(i as u32), p.lit.body.as_ref()?.span)))
            .filter(|(id, _)| self.body_was_checked(*id))
            .filter(|(_, span)| span.file == file && span.start < start && end < span.end)
            .min_by_key(|(_, span)| span.end - span.start)
    }

    /// The body of `id` was checked, and either passed or failed in a way the editor check
    /// recorded (it is checked again as a whole when something asks).
    fn body_was_checked(&self, id: ProcId) -> bool {
        match self.proc(id).body_state {
            BodyState::Done => true,
            BodyState::Queued => self.pr.lenient_failures.contains_key(&id),
            _ => false,
        }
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
