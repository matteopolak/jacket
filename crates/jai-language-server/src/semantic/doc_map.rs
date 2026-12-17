//! Moving offsets between a compile that replaced procedure bodies and the document as edited.
//!
//! A compile keeps the offsets of the text it checked. Each body replaced since (see
//! `Compiler::ide_replace_body`) is one [`Run`]: the block's range in the checked text, and
//! its range in the document now. Offsets outside every run differ only by the length changes
//! of the runs before them, so they are found by binary search over the sorted runs; offsets
//! inside a run belong to its segment file, whose spans are document offsets as of the edit
//! that made it, moved on by `Run::shift` for the edits since.
//!
//! ```text
//! checked: fn a() { 1 }  fn b() { 2 }       run: compile 7..12, doc 7..16
//! doc:     fn a() { 1 + 2 + 3 }  fn b() { 2 }
//!          to_doc(compile 21) == 30            (`b` moved by the run's growth, 4)
//!          to_compile(doc 10) == In(run 0)     (a position in the replaced body)
//! ```

use jaic::source::FileId;

/// One replaced body: where the block was in the checked text and where it is in the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// The block's byte range in the checked text.
    pub compile: (usize, usize),
    /// The block's byte range in the document now.
    pub doc: (usize, usize),
    /// The segment file holding the block's spans: offsets of the document as it was when the
    /// block was replaced.
    pub segment: FileId,
    /// How far the document has moved those offsets since: edits in front of the block, in
    /// other bodies.
    pub shift: isize,
}

impl Run {
    fn growth(&self) -> isize {
        (self.doc.1 - self.doc.0) as isize - (self.compile.1 - self.compile.0) as isize
    }
}

/// Where a document offset lies in the compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// At this offset of the checked file.
    Checked(usize),
    /// In the replaced body held by this segment file, at this offset of it.
    Replaced(FileId, usize),
}

/// The replaced bodies of one file since its last full check, in order. A full check starts
/// over with `DocMap::default()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DocMap {
    runs: Vec<Run>,
}

impl DocMap {
    /// How many bodies have been replaced; a caller can start a full check when it grows.
    pub(crate) fn len(&self) -> usize {
        self.runs.len()
    }

    /// The range of the replaced block that holds all of `doc`, if one does.
    pub(crate) fn block_holding(&self, doc: std::ops::Range<usize>) -> Option<(usize, usize)> {
        self.runs
            .iter()
            .find(|r| r.doc.0 <= doc.start && doc.end <= r.doc.1)
            .map(|r| r.doc)
    }

    /// The document offset of a checked-text offset, `None` inside a replaced block (its old
    /// spans no longer exist). The start of a block is the start of its replacement and the
    /// end of one follows it.
    pub(crate) fn to_doc(&self, compile: usize) -> Option<usize> {
        let before = self.runs.partition_point(|r| r.compile.1 <= compile);
        let growth = self.growth_before(before);

        match self.runs.get(before) {
            Some(r)
                if r.compile.0 <= compile && compile < r.compile.1 && compile != r.compile.0 =>
            {
                None
            }
            Some(r) if compile == r.compile.0 => Some(r.doc.0),
            _ => Some(compile.wrapping_add_signed(growth)),
        }
    }

    /// The document offset of `offset` of a segment file, `None` when no run holds it (the body
    /// was replaced again since: what pointed there is gone).
    pub(crate) fn segment_to_doc(&self, segment: FileId, offset: usize) -> Option<usize> {
        let run = self.runs.iter().find(|r| r.segment == segment)?;

        Some(offset.wrapping_add_signed(run.shift))
    }

    /// Where in the document the block held by `segment` starts.
    pub(crate) fn segment_start(&self, segment: FileId) -> Option<usize> {
        self.runs
            .iter()
            .find(|r| r.segment == segment)
            .map(|r| r.doc.0)
    }

    /// Where a document offset is in the compile. An offset on a block's boundary is in the
    /// block, since a cursor at its brace asks about the body being edited.
    pub(crate) fn to_compile(&self, doc: usize) -> Place {
        let before = self.runs.partition_point(|r| r.doc.1 < doc);

        if let Some(r) = self.runs.get(before)
            && r.doc.0 <= doc
            && doc <= r.doc.1
        {
            return Place::Replaced(r.segment, doc.wrapping_sub_signed(r.shift));
        }

        Place::Checked(doc.wrapping_sub_signed(self.growth_before(before)))
    }

    /// The parts of the compile that hold the document bytes `doc`, in document order: ranges
    /// of the checked text (`None`) and of replaced blocks' segment files.
    pub(crate) fn parts(
        &self,
        doc: std::ops::Range<usize>,
    ) -> Vec<(Option<FileId>, std::ops::Range<usize>)> {
        let mut parts = Vec::new();
        let (mut at, mut growth) = (doc.start, 0);

        for r in &self.runs {
            if r.doc.1 < at {
                growth += r.growth();
                continue;
            }

            if r.doc.0 > doc.end {
                break;
            }

            if at < r.doc.0 {
                parts.push((
                    None,
                    at.wrapping_sub_signed(growth)..r.doc.0.wrapping_sub_signed(growth),
                ));
            }

            let (start, end) = (at.max(r.doc.0), doc.end.min(r.doc.1));

            parts.push((
                Some(r.segment),
                start.wrapping_sub_signed(r.shift)..end.wrapping_sub_signed(r.shift),
            ));
            at = end;
            growth += r.growth();
        }

        if at < doc.end || parts.is_empty() {
            parts.push((
                None,
                at.wrapping_sub_signed(growth)..doc.end.wrapping_sub_signed(growth),
            ));
        }

        parts
    }

    /// Record that the block now at `block` (document offsets, after the edit) is held by
    /// `segment`, and that the document grew by `growth` bytes inside it, or in front of the
    /// first run after it if it is new. `at` locates the block in the document before the
    /// edit; callers pass the block's start, which an edit inside the body does not move.
    pub(crate) fn replace(&mut self, block: (usize, usize), growth: isize, segment: FileId) {
        let at = self.runs.partition_point(|r| r.doc.1 < block.0);

        match self.runs.get_mut(at) {
            Some(r) if r.doc.0 == block.0 => {
                r.doc = block;
                r.segment = segment;
                r.shift = 0;
            }
            _ => {
                let compile = (
                    block.0.wrapping_sub_signed(self.growth_before(at)),
                    (block.1.wrapping_sub_signed(growth))
                        .wrapping_sub_signed(self.growth_before(at)),
                );

                self.runs.insert(
                    at,
                    Run {
                        compile,
                        doc: block,
                        segment,
                        shift: 0,
                    },
                );
            }
        }

        for r in &mut self.runs[at + 1..] {
            r.doc.0 = r.doc.0.wrapping_add_signed(growth);
            r.doc.1 = r.doc.1.wrapping_add_signed(growth);
            r.shift += growth;
        }
    }

    /// The summed growth of the first `n` runs.
    fn growth_before(&self, n: usize) -> isize {
        self.runs[..n].iter().map(Run::growth).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEG: FileId = FileId(9);

    fn one() -> DocMap {
        // checked `fn a() { 1 }  fn b() { 2 }`: block `{ 1 }` is 7..12; doc grew by 4.
        let mut map = DocMap::default();

        map.replace((7, 16), 4, SEG);
        map
    }

    #[test]
    fn offsets_after_a_replaced_body_move_by_its_growth() {
        let map = one();

        assert_eq!(map.to_doc(5), Some(5));
        assert_eq!(map.to_doc(12), Some(16));
        assert_eq!(map.to_doc(21), Some(25));
        assert_eq!(map.to_compile(25), Place::Checked(21));
    }

    #[test]
    fn offsets_inside_a_replaced_body_belong_to_its_segment() {
        let map = one();

        assert_eq!(map.to_compile(10), Place::Replaced(SEG, 10));
        assert_eq!(map.to_compile(7), Place::Replaced(SEG, 7));
        assert_eq!(map.to_compile(16), Place::Replaced(SEG, 16));
        assert_eq!(map.to_compile(6), Place::Checked(6));
        assert_eq!(map.to_doc(9), None);
        assert_eq!(map.to_doc(7), Some(7));
    }

    #[test]
    fn editing_the_same_body_again_grows_the_run() {
        let mut map = one();

        map.replace((7, 18), 2, SEG);

        assert_eq!(map.len(), 1);
        assert_eq!(map.to_doc(12), Some(18));
        assert_eq!(map.to_compile(18), Place::Replaced(SEG, 18));
        assert_eq!(map.to_compile(19), Place::Checked(13));
    }

    #[test]
    fn later_runs_move_when_an_earlier_one_grows() {
        let mut map = DocMap::default();

        // The second body is checked at 30..40.
        map.replace((30, 45), 5, SEG);
        // An earlier body grows by 3: the second run's block now starts 3 later.
        map.replace((7, 15), 3, FileId(8));

        assert_eq!(map.len(), 2);
        assert_eq!(map.to_doc(30), Some(33));
        assert_eq!(map.to_doc(40), Some(48));
        // The block was replaced when the document was 3 bytes shorter in front of it.
        assert_eq!(map.to_compile(40), Place::Replaced(SEG, 37));
        assert_eq!(map.segment_to_doc(SEG, 37), Some(40));
        assert_eq!(map.segment_to_doc(FileId(1), 37), None);
        assert_eq!(map.to_compile(49), Place::Checked(41));
    }

    #[test]
    fn a_range_is_split_into_the_checked_text_and_the_replaced_blocks() {
        let mut map = DocMap::default();

        // Checked blocks 30..40 and 7..12; the first grew by 5 and the second by 3.
        map.replace((30, 45), 5, SEG);
        map.replace((7, 15), 3, FileId(8));

        // doc: 0..7 checked, 7..15 block 8, 15..33 checked (12..30), 33..48 block 9 (replaced
        // when the document was 3 bytes shorter in front of it), then checked from 40.
        assert_eq!(
            map.parts(0..60),
            [
                (None, 0..7),
                (Some(FileId(8)), 7..15),
                (None, 12..30),
                (Some(SEG), 30..45),
                (None, 40..52),
            ]
        );
        assert_eq!(
            map.parts(10..20),
            [(Some(FileId(8)), 10..15), (None, 12..17)]
        );
        assert_eq!(map.parts(20..21), [(None, 17..18)]);
        assert_eq!(map.parts(50..55), [(None, 42..47)]);
        assert_eq!(DocMap::default().parts(3..9), [(None, 3..9)]);
    }

    #[test]
    fn an_empty_map_is_the_identity() {
        let map = DocMap::default();

        assert_eq!(map.len(), 0);
        assert_eq!(map.to_doc(12), Some(12));
        assert_eq!(map.to_compile(12), Place::Checked(12));
    }
}
