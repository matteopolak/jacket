//! What an analysis knows about the file whose procedure bodies it replaced (see
//! `Compiler::ide_replace_body`): where the file's text now differs from what it compiled.
use std::sync::Arc;

use jaic::source::{FileId, Span};

use super::doc_map::DocMap;
use super::shift::Shift;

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
        Some((
            self.to_doc(span.file, span.start)? as usize,
            self.to_doc(span.file, span.end)? as usize,
        ))
    }

    /// Where `offset` of `file` (the edited file or a replaced body's segment) is in the text
    /// now, `None` when it lies in another file or in what an edit replaced.
    pub(crate) fn to_doc(&self, file: FileId, offset: u32) -> Option<u32> {
        let offset = offset as usize;
        let doc = if file == self.file {
            self.map.to_doc(offset)?
        } else {
            self.map.segment_to_doc(file, offset)?
        };

        u32::try_from(doc).ok()
    }
}

/// Where a compile's spans of one file are in its text now: moved by the `Shift` from the text
/// the compile checked, or through the bodies replaced in it since (`Edits`), whose spans are
/// in segment files of their own.
#[derive(Clone, Debug)]
pub(crate) enum Placement {
    Shifted(Shift),
    Edited(Edits),
}

impl Placement {
    /// The parts of the compile to ask about bytes `doc` of the text now: `file`, and the
    /// bodies replaced in it, each with its byte range.
    pub(crate) fn parts(
        &self,
        file: FileId,
        doc: std::ops::Range<usize>,
    ) -> Vec<(FileId, std::ops::Range<u32>)> {
        let bytes = |r: std::ops::Range<usize>| r.start as u32..r.end as u32;

        match self {
            Self::Shifted(shift) => vec![(file, shift.to_old_bytes(doc))],
            Self::Edited(edits) => edits
                .map
                .parts(doc)
                .into_iter()
                .map(|(segment, r)| (segment.unwrap_or(file), bytes(r)))
                .collect(),
        }
    }

    /// Where `offset` of `part` (one of `parts`) is in the text now, `None` when it lies in
    /// what an edit replaced.
    pub(crate) fn to_doc(&self, part: FileId, offset: u32) -> Option<usize> {
        match self {
            Self::Shifted(shift) => shift.to_new(offset as usize),
            Self::Edited(edits) => edits.to_doc(part, offset).map(|at| at as usize),
        }
    }

    /// `to_doc` of a span's two ends.
    pub(crate) fn to_doc_range(&self, span: Span) -> Option<(usize, usize)> {
        match self {
            Self::Shifted(shift) => shift.to_new_range(span.start as usize, span.end as usize),
            Self::Edited(edits) => edits.place(span),
        }
    }
}
