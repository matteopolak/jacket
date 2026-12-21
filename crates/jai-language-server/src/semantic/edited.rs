//! What an analysis knows about the file whose procedure bodies it replaced (see
//! `Compiler::ide_replace_body`): where the file's text now differs from what it compiled.
use std::sync::Arc;

use jaic::source::{FileId, Span};

use super::doc_map::{Bias, DocMap};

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

/// The edits of each file whose parts were replaced since the analysis' last full check, at
/// most one `Edits` for a file. Edits alternating between files each keep their file's map.
#[derive(Clone, Debug, Default)]
pub(crate) struct EditedFiles(Vec<Edits>);

impl EditedFiles {
    /// Whether no file has been edited since the check.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The edits of `file`, as the compile has it.
    pub(crate) fn of(&self, file: FileId) -> Option<&Edits> {
        self.0.iter().find(|e| e.file == file)
    }

    /// Keeps `edits` as its file's, in place of what was kept for the file.
    pub(crate) fn set(&mut self, edits: Edits) {
        match self.0.iter_mut().find(|e| e.file == edits.file) {
            Some(held) => *held = edits,
            None => self.0.push(edits),
        }
    }

    /// The files' edits, to be settled one after the other.
    pub(crate) fn take(&mut self) -> Vec<Edits> {
        std::mem::take(&mut self.0)
    }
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

    /// Where a request about byte `offset` of the file's text now is: see `DocMap::place_in_text`.
    /// An offset after a line break is the start of the line, in what follows a block that ends
    /// there.
    pub(crate) fn place_in_text(&self, offset: usize) -> super::doc_map::Place {
        let line_start = offset > 0 && self.text.as_bytes().get(offset - 1) == Some(&b'\n');

        self.map.place_in_text(offset, line_start)
    }

    /// Where `offset` of `file` (the edited file or a replaced body's segment) is in the text
    /// now, `None` when it lies in another file or in what an edit replaced.
    pub(crate) fn to_doc(&self, file: FileId, offset: u32) -> Option<u32> {
        let offset = offset as usize;
        let doc = if file == self.file {
            self.map.to_doc(offset, Bias::Outside)?
        } else {
            self.map.segment_to_doc(file, offset)?
        };

        u32::try_from(doc).ok()
    }
}

/// Where a compile's spans of one file are in the document now: through the bodies replaced in
/// the file since the check (`Edits`, whose spans are in segment files of their own), then by
/// the `DocMap` from the text the compile answers for to the document (none unless an older
/// compile answers). Every query about the file reads the compile through this.
#[derive(Clone, Debug)]
pub(crate) struct Placement {
    /// The file as the compile has it.
    pub file: FileId,
    pub edits: Option<Edits>,
    pub shift: DocMap,
}

/// `offset` as a `u32`, an offset past the largest staying the largest: the open end of a range
/// to the end of the document, moved back over a shorter body, must not wrap to a small number.
fn clamp(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

impl Placement {
    /// The parts of the compile that hold bytes `doc` of the document, in document order: the
    /// file and the bodies replaced in it, each with its byte range.
    pub(crate) fn parts(&self, doc: std::ops::Range<usize>) -> Vec<(FileId, std::ops::Range<u32>)> {
        let old = self.shift.bytes_to_compile(doc);

        match &self.edits {
            None => vec![(self.file, old)],
            Some(edits) => edits
                .map
                .parts(old.start as usize..old.end as usize)
                .into_iter()
                .map(|(segment, r)| (segment.unwrap_or(self.file), clamp(r.start)..clamp(r.end)))
                .collect(),
        }
    }

    /// The range of the body replaced in the file that holds all of `doc` (document offsets).
    pub(crate) fn replaced_block(&self, doc: std::ops::Range<usize>) -> Option<(usize, usize)> {
        self.edits.as_ref()?.map.block_holding(doc)
    }

    /// Where byte `doc` of the document is in the compile: in the file, or in the segment of
    /// a body replaced in it. `None` where the document was edited since an older compile.
    pub(crate) fn at(&self, doc: usize) -> Option<(FileId, u32)> {
        let old = self.shift.to_compile(doc, Bias::Outside)?;
        let (file, at) = match &self.edits {
            None => (self.file, old),
            Some(edits) => match edits.place_in_text(old) {
                super::doc_map::Place::Checked(at) => (self.file, at),
                super::doc_map::Place::Replaced(segment, at) => (segment, at),
            },
        };

        Some((file, u32::try_from(at).ok()?))
    }

    /// Where `offset` of `part` (one of `parts`) is in the document, `None` when it lies in
    /// another file or in what an edit replaced.
    pub(crate) fn to_doc(&self, part: FileId, offset: u32) -> Option<usize> {
        self.shift.to_doc(self.to_text(part, offset)?, Bias::After)
    }

    /// `to_doc` of a span's two ends; a span the document edited since an older compile is
    /// left out (see `DocMap::range_to_doc`).
    pub(crate) fn to_doc_range(&self, span: Span) -> Option<(usize, usize)> {
        let start = self.to_text(span.file, span.start)?;
        let end = self.to_text(span.file, span.end)?;

        self.shift.range_to_doc(start, end)
    }

    /// Where `offset` of `part` is in the text the compile answers for.
    fn to_text(&self, part: FileId, offset: u32) -> Option<usize> {
        match &self.edits {
            Some(edits) => edits.to_doc(part, offset).map(|at| at as usize),
            None => (part == self.file).then_some(offset as usize),
        }
    }
}
