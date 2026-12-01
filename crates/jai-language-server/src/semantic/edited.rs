//! What an analysis knows about the file whose procedure bodies it replaced (see
//! `Compiler::ide_replace_body`): where the file's text now differs from what it compiled.
use std::sync::Arc;

use jaic::source::{FileId, Span};

use super::doc_map::DocMap;

/// The edits of one file since the analysis' last full check.
#[derive(Clone, Debug)]
pub(crate) struct Edits {
    /// The file as the compile has it.
    pub file: FileId,
    /// Its replaced bodies.
    pub map: DocMap,
    /// The file's text now, the one the map leads to.
    pub text: Arc<str>,
}

impl Edits {
    /// The byte range of `span` in the text now, `None` when it lies in another file or in
    /// what an edit replaced.
    pub(crate) fn place(&self, span: Span) -> Option<(usize, usize)> {
        let (start, end) = (span.start as usize, span.end as usize);

        if span.file == self.file {
            return Some((self.map.to_doc(start)?, self.map.to_doc(end)?));
        }

        Some((
            self.map.segment_to_doc(span.file, start)?,
            self.map.segment_to_doc(span.file, end)?,
        ))
    }
}
