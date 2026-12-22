//! Declaring what is typed where every declaration of a block was taken out.
use std::sync::Arc;

use super::{DeclarationRefused, DeclarationsEdited};
use crate::sema::Compiler;
use crate::sema::scope::EntityKind;
use crate::source::{FileId, Span};

impl Compiler {
    /// Declares the declarations written at `range` of `text` in the block at `block`, which
    /// holds none (they were taken out), after the declaration at `after`, a top-level
    /// declaration of the same file. Nothing changes when it is refused.
    pub fn ide_declare_after(
        &mut self,
        after: Span,
        block: Span,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        self.ide_replace_trimmed(&[], block, text, range, Some(after))
    }

    /// The top-level declarations of `file` (and of the segments of what replaced parts of it),
    /// in no order.
    pub fn ide_declaration_spans(&self, file: FileId) -> Vec<Span> {
        let origin = self.ide_origin_file(file);
        let Some(scopes) = self.ide_declaring_scopes(origin) else {
            return Vec::new();
        };
        let mut spans: Vec<Span> = self
            .ide_shadowed_spans()
            .filter(|d| self.ide_origin_file(d.file) == origin)
            .collect();

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                for &id in ids {
                    if let EntityKind::Decl {
                        decl, ..
                    } = &self.entity(id).kind
                        && self.ide_origin_file(decl.span.file) == origin
                        && !spans.contains(&decl.span)
                    {
                        spans.push(decl.span);
                    }
                }
            }
        }

        spans
    }
}
