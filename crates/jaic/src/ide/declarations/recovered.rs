//! The declarations that come with an edit, read from their text: by the strict parser, or,
//! when they or the file have syntax errors, as a parse of the whole file recovers from them.
use std::sync::Arc;

use super::DeclarationRefused;
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::sema::Compiler;
use crate::source::{FileId, Span};

/// What the text that comes holds.
pub(super) struct Arrivals {
    pub stmts: Vec<ast::Stmt>,
    /// The syntax errors in the text, which a check of the whole program reports.
    pub errors: Vec<Diagnostic>,
}

impl Compiler {
    /// The statements written at `range` of `text`, read as the segment `segment`, which come
    /// in place of `block`. Where there are syntax errors, in the text or elsewhere in the
    /// file, they are read by a parse of the whole of `text`, and only when what it recovers
    /// from stays in the range and leaves the rest of the file as the compile has it.
    pub(super) fn ide_read_arrivals(
        &self,
        origin: FileId,
        block: Span,
        segment: FileId,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
    ) -> Result<Arrivals, DeclarationRefused> {
        let inside = |s: Span| s.file == block.file && block.start <= s.start && s.end <= block.end;
        let of_file = |s: Span| {
            let file = self.src.sources.get(s.file);

            file.segment_of().map_or(s.file, |part| part.of) == origin
        };
        let Some(facts) = self.ed.facts() else {
            return Err(DeclarationRefused::NotRecorded);
        };
        let tree = facts.trees.get(&origin);
        let broken = tree.is_some_and(|tree| !tree.diagnostics.is_empty())
            || facts.parse_errors.iter().any(|d| of_file(d.span));

        if !broken
            && let Ok((stmts, lenient)) =
                jaic_syntax::parser::parse_stmts_range_noting(segment, text, range.clone())
        {
            // A construct read leniently is reported by the parse of the whole file, which a
            // check of the whole program does again.
            if !lenient.is_empty() {
                return Err(DeclarationRefused::Syntax);
            }

            return Ok(Arrivals {
                stmts,
                errors: Vec::new(),
            });
        }

        let Some(tree) = tree else {
            return Err(DeclarationRefused::Syntax);
        };

        // The braces around the block stay paired as they were only if those in it are.
        let old = self.src.sources.snippet(block);
        let old_read = jaic_syntax::parser::parse_confined(block.file, old, 0..old.len());

        if old_read.is_none() {
            return Err(DeclarationRefused::Syntax);
        }

        let read = jaic_syntax::parser::parse_confined(segment, text, range)
            .ok_or(DeclarationRefused::Syntax)?;

        if !read.lenient.is_empty() {
            return Err(DeclarationRefused::Syntax);
        }

        // Outside the block the file reads as the compile has it: the same statements and the
        // same errors.
        let kept = tree.file.stmts.iter().filter(|s| !inside(s.span));

        if !kept.map(outline).eq(read.outside.iter().map(outline)) {
            return Err(DeclarationRefused::Syntax);
        }

        let mut before: Vec<(&str, &str)> = facts
            .parse_errors
            .iter()
            .filter(|d| of_file(d.span) && !inside(d.span))
            .map(|d| (d.message.as_str(), self.src.sources.snippet(d.span)))
            .collect();
        let mut after: Vec<(&str, &str)> = read
            .outside_errors
            .iter()
            .map(|d| {
                let at = d.span.start as usize..d.span.end as usize;

                (d.message.as_str(), text.get(at).unwrap_or_default())
            })
            .collect();

        before.sort_unstable();
        before.dedup();
        after.sort_unstable();
        after.dedup();

        if before != after {
            return Err(DeclarationRefused::Syntax);
        }

        Ok(Arrivals {
            stmts: read
                .stmts
                .into_iter()
                .filter(|s| !matches!(s.kind, ast::StmtKind::Empty))
                .collect(),
            errors: read.errors,
        })
    }
}

/// What a statement is, and the names it declares: what stays of one whose text was not edited,
/// however its body was replaced since the tree was read.
fn outline(
    stmt: &ast::Stmt,
) -> (
    std::mem::Discriminant<ast::StmtKind>,
    Vec<crate::intern::Sym>,
) {
    let names = match &stmt.kind {
        ast::StmtKind::Decl(d) => d.names.iter().map(|n| n.name).collect(),
        _ => Vec::new(),
    };

    (std::mem::discriminant(&stmt.kind), names)
}
