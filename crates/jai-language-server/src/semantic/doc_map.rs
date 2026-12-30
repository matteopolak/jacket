//! Moving offsets between the text a compile saw and the text of the document now.
//!
//! The two texts differ in a few stretches, each a [`Run`]: its byte range in the checked text
//! (`compile`) and in the document (`doc`). Offsets outside every run differ only by the
//! growth of the runs before them, so they move by that; an offset inside a run has no
//! counterpart. A run is one of two kinds:
//!
//! - an edited stretch found by comparing the two texts ([`DocMap::between`]), as for a compile
//!   that answers for older text, or
//! - a procedure body or declaration replaced in the compile (see `Compiler::ide_replace_body`),
//!   whose spans live in a segment file of their own, moved on by `Run::shift` for the edits
//!   since ([`DocMap::replace`]).
//!
//! ```text
//! checked: fn a() { 1 }  fn b() { 2 }       run: compile 7..12, doc 7..16
//! doc:     fn a() { 1 + 2 + 3 }  fn b() { 2 }
//!          to_doc(compile 21) == 30            (`b` moved by the run's growth, 4)
//!          place(doc 10) == Replaced(run 0)    (a position in the replaced body)
//! ```
//!
//! An offset on the edge of a run is ambiguous: it is the end of what comes before and the start
//! of the run, or the end of the run and the start of what follows. Each query says which it
//! means with a [`Bias`].

use jaic::source::FileId;

use super::diff;

/// Which side of an edit an offset on its edge belongs to, as a cursor's affinity: the
/// mapping of an offset that is where one text stops and an edit starts, or where an edit stops
/// and the text goes on, depends on what the offset is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bias {
    /// The offset sits against the text after it: at the start of an edit it is inside the
    /// edit (an insertion there moves it along); at the end of one it is after it.
    After,
    /// Both edges are outside: an offset on either is in the text next to the edit, not in it.
    Outside,
    /// Both edges are inside: an offset on either belongs to the edit, as a cursor at the brace
    /// of a body asks about the body.
    Inside,
}

/// Where an offset lies against one run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    Inside,
    After,
}

impl Bias {
    /// Where `at` lies against the stretch `start..end`.
    fn side(self, at: usize, (start, end): (usize, usize)) -> Side {
        let (before, after) = match self {
            Self::After => (at < start, at >= end),
            Self::Outside => (at <= start, at >= end),
            Self::Inside => (at < start, at > end),
        };

        if before {
            Side::Before
        } else if after {
            Side::After
        } else {
            Side::Inside
        }
    }
}

/// One edited stretch: where it was in the checked text and where it is in the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// The stretch's byte range in the checked text.
    pub compile: (usize, usize),
    /// The stretch's byte range in the document now.
    pub doc: (usize, usize),
    /// The segment file holding the spans of a replaced body: offsets of the document as it was
    /// when the block was replaced. `None` for a stretch found by comparing the texts.
    pub segment: Option<FileId>,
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

/// Which text an offset is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Compile,
    Doc,
}

/// Where an offset is against the runs.
enum Located {
    /// Outside every run, `growth` past (or before) where it was.
    Outside(isize),
    /// In this run.
    In(Run),
}

/// The edits of a file since the text the compile saw, in order. A full check starts over with
/// `DocMap::default()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DocMap {
    runs: Vec<Run>,
}

impl DocMap {
    /// The text is as it was.
    pub(crate) const fn none() -> Self {
        Self {
            runs: Vec::new(),
        }
    }

    /// The edited stretches between `old` and `new`: the text a compile saw and the document.
    pub(crate) fn between(old: &[u8], new: &[u8]) -> Self {
        Self {
            runs: diff::hunks(old, new)
                .into_iter()
                .map(|h| Run {
                    compile: h.old,
                    doc: h.new,
                    segment: None,
                    shift: 0,
                })
                .collect(),
        }
    }

    /// The text is as it was.
    pub(crate) fn is_none(&self) -> bool {
        self.runs.is_empty()
    }

    /// How many stretches are edited; a caller can start a full check when it grows.
    pub(crate) fn len(&self) -> usize {
        self.runs.len()
    }

    /// Where `at` of `text` is against the runs, `bias` deciding an offset on an edge.
    fn locate(&self, at: usize, bias: Bias, text: Text) -> Located {
        self.locate_skipping(at, bias, text, false, false)
    }

    /// [`Self::locate`], `taken_out` leaving a block of the document that has no text (a
    /// declaration taken out) out of the offsets that lie in a run: an offset at its edge is in
    /// the text beside it.
    ///
    /// `line_start`: `at` begins a line, so an offset at the end of a block that has text is the
    /// start of what follows it, not the end of the block.
    fn locate_skipping(
        &self,
        at: usize,
        bias: Bias,
        text: Text,
        taken_out: bool,
        line_start: bool,
    ) -> Located {
        let mut growth = 0isize;

        for run in &self.runs {
            let range = match text {
                Text::Compile => run.compile,
                Text::Doc => run.doc,
            };

            let ends_here = line_start && range.0 < range.1 && at == range.1;

            if ((taken_out && range.0 == range.1) || ends_here) && run.segment.is_some() {
                if at < range.0 {
                    break;
                }

                growth += match text {
                    Text::Compile => run.growth(),
                    Text::Doc => -run.growth(),
                };

                continue;
            }

            match bias.side(at, range) {
                Side::Before => break,
                Side::Inside => return Located::In(*run),
                Side::After => {
                    growth += match text {
                        Text::Compile => run.growth(),
                        Text::Doc => -run.growth(),
                    };
                }
            }
        }

        Located::Outside(growth)
    }

    /// Where the checked-text offset `compile` is in the document, `None` inside an edit.
    pub(crate) fn to_doc(&self, compile: usize, bias: Bias) -> Option<usize> {
        match self.locate(compile, bias, Text::Compile) {
            Located::Outside(growth) => Some(compile.wrapping_add_signed(growth)),
            Located::In(_) => None,
        }
    }

    /// [`Self::to_doc`], an offset inside an edit staying where it is.
    pub(crate) fn to_doc_or_same(&self, compile: usize, bias: Bias) -> usize {
        self.to_doc(compile, bias).unwrap_or(compile)
    }

    /// Where the document offset `doc` was in the checked text, `None` inside an edit.
    pub(crate) fn to_compile(&self, doc: usize, bias: Bias) -> Option<usize> {
        match self.locate(doc, bias, Text::Doc) {
            Located::Outside(growth) => Some(doc.wrapping_add_signed(growth)),
            Located::In(_) => None,
        }
    }

    /// [`Self::to_compile`], an offset inside an edit becoming where the edit starts in the
    /// checked text.
    pub(crate) fn to_compile_or_edit(&self, doc: usize, bias: Bias) -> usize {
        match self.locate(doc, bias, Text::Doc) {
            Located::Outside(growth) => doc.wrapping_add_signed(growth),
            Located::In(run) => run.compile.0,
        }
    }

    /// The byte offsets of the checked text that what lies between `doc.start` and `doc.end`
    /// came from, an edit at either end included: a query asked about part of a document keeps
    /// what may move into it. An end past `u32::MAX` stays open.
    pub(crate) fn bytes_to_compile(&self, doc: std::ops::Range<usize>) -> std::ops::Range<u32> {
        let at = |offset: usize| match u32::try_from(offset) {
            Ok(u32::MAX) | Err(_) => u32::MAX,
            Ok(_) => {
                u32::try_from(self.to_compile_or_edit(offset, Bias::Outside)).unwrap_or(u32::MAX)
            }
        };

        at(doc.start)..at(doc.end)
    }

    /// A whole unchanged span of the checked text, in the document. Its end stays before an
    /// insertion at that boundary; its start follows an insertion before the span. A span
    /// crossing an edit has no place.
    pub(crate) fn range_to_doc(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        self.move_range(start, end, Text::Compile)
    }

    /// A whole unchanged span of the document, in the checked text.
    pub(crate) fn range_to_compile(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        self.move_range(start, end, Text::Doc)
    }

    fn move_range(&self, start: usize, end: usize, text: Text) -> Option<(usize, usize)> {
        let mut growth = 0isize;

        for run in &self.runs {
            let (from, to) = match text {
                Text::Compile => run.compile,
                Text::Doc => run.doc,
            };

            if end <= from {
                break;
            }

            if start < to {
                return None;
            }

            growth += match text {
                Text::Compile => run.growth(),
                Text::Doc => -run.growth(),
            };
        }

        Some((
            start.wrapping_add_signed(growth),
            end.wrapping_add_signed(growth),
        ))
    }

    /// The document offset of `offset` of a segment file, `None` when no run holds it (the body
    /// was replaced again since: what pointed there is gone).
    pub(crate) fn segment_to_doc(&self, segment: FileId, offset: usize) -> Option<usize> {
        let run = self.runs.iter().find(|r| r.segment == Some(segment))?;

        Some(offset.wrapping_add_signed(run.shift))
    }

    /// Where in the document the block held by `segment` is.
    pub(crate) fn segment_in_doc(&self, segment: FileId) -> Option<(usize, usize)> {
        self.runs
            .iter()
            .find(|r| r.segment == Some(segment))
            .map(|r| r.doc)
    }

    /// The block held by `segment`, as offsets of the segment's own text.
    pub(crate) fn segment_extent(&self, segment: FileId) -> Option<(usize, usize)> {
        self.runs
            .iter()
            .find(|r| r.segment == Some(segment))
            .map(|r| {
                (
                    r.doc.0.wrapping_sub_signed(r.shift),
                    r.doc.1.wrapping_sub_signed(r.shift),
                )
            })
    }

    /// Where a document offset is in the compile: in the checked file, or in the segment of a
    /// replaced body. An offset on a block's boundary is in the block, since a cursor at its
    /// brace asks about the body being edited.
    pub(crate) fn place(&self, doc: usize) -> Place {
        match self.locate(doc, Bias::Inside, Text::Doc) {
            Located::Outside(growth) => Place::Checked(doc.wrapping_add_signed(growth)),
            Located::In(run) => match run.segment {
                Some(segment) => Place::Replaced(segment, doc.wrapping_sub_signed(run.shift)),
                // An edited stretch has no segment: where it starts in the checked text.
                None => Place::Checked(run.compile.0),
            },
        }
    }

    /// [`Self::place`] for a request about the text: a block that has no text (a declaration
    /// taken out) holds nothing a cursor can be in, so an offset at its edge is in the text
    /// after it.
    pub(crate) fn place_in_text(&self, doc: usize, line_start: bool) -> Place {
        match self.locate_skipping(doc, Bias::Inside, Text::Doc, true, line_start) {
            Located::Outside(growth) => Place::Checked(doc.wrapping_add_signed(growth)),
            Located::In(run) => match run.segment {
                Some(segment) => Place::Replaced(segment, doc.wrapping_sub_signed(run.shift)),
                None => Place::Checked(run.compile.0),
            },
        }
    }

    /// The range of the replaced block that holds all of `doc`, if one does.
    pub(crate) fn block_holding(&self, doc: std::ops::Range<usize>) -> Option<(usize, usize)> {
        self.runs
            .iter()
            .find(|r| r.doc.0 <= doc.start && doc.end <= r.doc.1)
            .map(|r| r.doc)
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
                r.segment,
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
                debug_assert_eq!(
                    r.doc.1.wrapping_add_signed(growth),
                    block.1,
                    "the block replaced is not the one held"
                );
                r.doc = block;
                r.segment = Some(segment);
                r.shift = 0;
            }
            _ => {
                // Blocks replaced inside this one earlier are part of it now.
                let old_end = block.1.wrapping_sub_signed(growth);
                let inside = self.runs[at..]
                    .iter()
                    .take_while(|r| r.doc.0 >= block.0 && r.doc.1 <= old_end && r.segment.is_some())
                    .count();
                let inside_growth: isize =
                    self.runs.drain(at..at + inside).map(|r| r.growth()).sum();
                let before = self.growth_before(at);
                let compile = (
                    block.0.wrapping_sub_signed(before),
                    old_end.wrapping_sub_signed(before + inside_growth),
                );

                self.runs.insert(
                    at,
                    Run {
                        compile,
                        doc: block,
                        segment: Some(segment),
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

    /// Drops the replaced block at `doc_start` when `same(compile, doc)` says the document reads
    /// there as the checked text does (a pasted declaration taken out again): nothing is
    /// replaced there any more, and offsets after it stay where they are. Whether it did.
    pub(crate) fn take_back(
        &mut self,
        doc_start: usize,
        same: impl Fn((usize, usize), (usize, usize)) -> bool,
    ) -> bool {
        let Some(at) = self
            .runs
            .iter()
            .position(|r| r.segment.is_some() && r.doc.0 == doc_start)
        else {
            return false;
        };
        let run = self.runs[at];

        if run.growth() != 0 || !same(run.compile, run.doc) {
            return false;
        }

        self.runs.remove(at);
        true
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
    fn a_block_around_an_edited_one_counts_its_growth_once() {
        // The body of `fn a` was edited (grew by 4), then the whole declaration (by 2).
        let mut map = one();

        map.replace((0, 18), 2, FileId(8));
        assert_eq!(map.len(), 1);
        assert_eq!(map.place(10), Place::Replaced(FileId(8), 10));
        // `fn b` follows the declaration, which was 0..12 of the checked text.
        assert_eq!(map.to_doc(12, Bias::After), Some(18));
        assert_eq!(map.to_doc(21, Bias::Outside), Some(27));
    }

    #[test]
    fn a_block_that_reads_as_the_checked_text_again_is_taken_back() {
        let mut map = one();

        assert!(!map.take_back(7, |_, _| false));
        // The body grew: it cannot read as it was.
        assert!(!map.take_back(7, |_, _| true));

        let mut map = DocMap::default();

        map.replace((7, 12), 0, SEG);
        assert!(map.take_back(7, |compile, doc| compile == (7, 12) && doc == (7, 12)));
        assert!(map.is_none());
        assert_eq!(map.to_doc(30, Bias::Outside), Some(30));
    }

    #[test]
    fn a_request_at_the_edge_of_a_block_taken_out_reads_the_text_after_it() {
        // checked `fn a() { 1 }  fn b() { 2 }`: the first 14 bytes are taken out.
        let mut map = DocMap::default();

        map.replace((0, 0), -14, SEG);
        // An edit typed there goes into the block, a cursor there is in `fn b`.
        assert_eq!(map.place(0), Place::Replaced(SEG, 0));
        assert_eq!(map.place_in_text(0, false), Place::Checked(14));
        assert_eq!(map.place_in_text(5, false), Place::Checked(19));
    }

    #[test]
    fn a_request_at_the_start_of_a_line_after_a_block_reads_the_text_after_it() {
        // checked `fn a() {}\nfn b() {}\n`: `fn a() {}\n` (10 bytes) became 20.
        let mut map = DocMap::default();

        map.replace((0, 20), 10, SEG);
        assert_eq!(map.place_in_text(20, false), Place::Replaced(SEG, 20));
        assert_eq!(map.place_in_text(20, true), Place::Checked(10));
        assert_eq!(map.place_in_text(19, true), Place::Replaced(SEG, 19));
    }

    #[test]
    fn offsets_after_a_replaced_body_move_by_its_growth() {
        let map = one();

        assert_eq!(map.to_doc(5, Bias::Outside), Some(5));
        assert_eq!(map.to_doc(12, Bias::Outside), Some(16));
        assert_eq!(map.to_doc(21, Bias::Outside), Some(25));
        assert_eq!(map.place(25), Place::Checked(21));
    }

    #[test]
    fn offsets_inside_a_replaced_body_belong_to_its_segment() {
        let map = one();

        assert_eq!(map.place(10), Place::Replaced(SEG, 10));
        assert_eq!(map.place(7), Place::Replaced(SEG, 7));
        assert_eq!(map.place(16), Place::Replaced(SEG, 16));
        assert_eq!(map.place(6), Place::Checked(6));
        assert_eq!(map.to_doc(9, Bias::Outside), None);
        assert_eq!(map.to_doc(7, Bias::Outside), Some(7));
    }

    #[test]
    fn editing_the_same_body_again_grows_the_run() {
        let mut map = one();

        map.replace((7, 18), 2, SEG);

        assert_eq!(map.len(), 1);
        assert_eq!(map.to_doc(12, Bias::Outside), Some(18));
        assert_eq!(map.place(18), Place::Replaced(SEG, 18));
        assert_eq!(map.place(19), Place::Checked(13));
    }

    #[test]
    fn later_runs_move_when_an_earlier_one_grows() {
        let mut map = DocMap::default();

        // The second body is checked at 30..40.
        map.replace((30, 45), 5, SEG);
        // An earlier body grows by 3: the second run's block now starts 3 later.
        map.replace((7, 15), 3, FileId(8));

        assert_eq!(map.len(), 2);
        assert_eq!(map.to_doc(30, Bias::Outside), Some(33));
        assert_eq!(map.to_doc(40, Bias::Outside), Some(48));
        // The block was replaced when the document was 3 bytes shorter in front of it.
        assert_eq!(map.place(40), Place::Replaced(SEG, 37));
        assert_eq!(map.segment_to_doc(SEG, 37), Some(40));
        assert_eq!(map.segment_to_doc(FileId(1), 37), None);
        assert_eq!(map.place(49), Place::Checked(41));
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
        assert_eq!(map.to_doc(12, Bias::Outside), Some(12));
        assert_eq!(map.place(12), Place::Checked(12));
    }

    #[test]
    fn an_offset_on_the_edge_of_an_edit_goes_by_its_bias() {
        // The edit is compile 4..8, doc 4..10: `abc wxyzend` became `abc wxyzabend`... as one
        // stretch narrowed to what differs, here the inserted `ab`.
        let map = DocMap::between(b"abc XYZ end", b"abc xyzw end");
        let run = map.runs[0];
        let (start, end) = (run.compile.0, run.compile.1);
        let (doc_start, doc_end) = (run.doc.0, run.doc.1);
        let edges = |bias| {
            (
                map.to_doc(start, bias).is_some(),
                map.to_doc(end, bias).is_some(),
                map.to_compile(doc_start, bias).is_some(),
                map.to_compile(doc_end, bias).is_some(),
            )
        };

        // Outside: both edges are in the text beside the edit.
        assert_eq!(edges(Bias::Outside), (true, true, true, true));
        // After: the start edge is in the edit, the end edge after it.
        assert_eq!(edges(Bias::After), (false, true, false, true));
        // Inside: both edges are in it.
        assert_eq!(edges(Bias::Inside), (false, false, false, false));
    }

    #[test]
    fn offsets_move_past_the_edit() {
        let map = DocMap::between(b"abc def", b"abc\nx def");

        assert_eq!(map.to_compile(2, Bias::Outside), Some(2));
        assert_eq!(map.to_compile(7, Bias::Outside), Some(5));
        assert_eq!(map.to_compile(4, Bias::Outside), None);
        assert_eq!(map.to_compile_or_edit(4, Bias::Outside), 3);
        assert_eq!(map.to_doc(5, Bias::After), Some(7));
        assert_eq!(map.to_doc(0, Bias::After), Some(0));
        // What starts where text was inserted moves with it.
        assert_eq!(map.to_doc(3, Bias::After), Some(5));
    }

    #[test]
    fn the_same_text_moves_nothing() {
        let map = DocMap::between(b"abc", b"abc");

        assert!(map.is_none());
        assert_eq!(map.to_compile(3, Bias::Outside), Some(3));
        assert_eq!(map.to_doc(3, Bias::After), Some(3));
    }

    /// Two edits on separate lines: the lines between them keep their place in both texts.
    #[test]
    fn text_between_two_edits_is_kept() {
        let old = b"aaa\nbbb\nccc\nddd\n";
        let new = b"aaaX\nbbb\nccc\nYddd\n";
        let map = DocMap::between(old, new);

        // `bbb` and `ccc`.
        assert_eq!(map.to_doc(4, Bias::After), Some(5));
        assert_eq!(map.range_to_doc(8, 11), Some((9, 12)));
        assert_eq!(map.to_compile(9, Bias::Outside), Some(8));
        assert_eq!(map.range_to_compile(5, 8), Some((4, 7)));
        // Before the first edit, and after the second.
        assert_eq!(map.to_doc(1, Bias::After), Some(1));
        assert_eq!(map.to_doc(13, Bias::After), Some(15));
        // `Y` inserted before `ddd` moves `ddd` along.
        assert_eq!(map.to_doc(12, Bias::After), Some(14));
        // A span over an edit has no place.
        assert_eq!(map.range_to_doc(2, 6), None);
    }

    #[test]
    fn lines_removed_and_added_apart() {
        let old = b"one\ntwo\nthree\nfour\nfive\n";
        let new = b"two\nthree\nfour\nfive\nsix\n";
        let map = DocMap::between(old, new);

        // `three` (old 8) is at 4 now.
        assert_eq!(map.range_to_doc(8, 13), Some((4, 9)));
        assert_eq!(map.to_doc(0, Bias::After), None);
        assert_eq!(map.to_compile(20, Bias::Outside), None);
        assert_eq!(map.to_compile(19, Bias::Outside), Some(23));
    }

    /// A byte that maps either way, outside every edit, is the same byte in both texts.
    #[test]
    fn mapped_offsets_hold_the_same_byte() {
        let texts: [&[u8]; 5] = [
            b"main :: () {\n    x := 1;\n    y := 2;\n}\nf :: () {}\n",
            b"main :: () {\n    x := 12;\n    y := 2;\n}\nf :: () { g(); }\n",
            b"// top\nmain :: () {\n    y := 2;\n}\nf :: () {}\n\n",
            b"",
            b"f :: () {}\n",
        ];

        for old in texts {
            for new in texts {
                let map = DocMap::between(old, new);

                for (i, &byte) in old.iter().enumerate() {
                    if let Some(j) = map.to_doc(i, Bias::After)
                        && j < new.len()
                        && map.range_to_doc(i, i + 1).is_some()
                    {
                        assert_eq!(byte, new[j], "{i} -> {j}");
                    }
                }

                for (j, &byte) in new.iter().enumerate() {
                    if let Some((i, _)) = map.range_to_compile(j, j + 1)
                        && i < old.len()
                    {
                        assert_eq!(old[i], byte, "{j} <- {i}");
                    }
                }
            }
        }
    }

    /// Any sequence of replacements of blocks, each block replaced again and again, maps every
    /// offset as the texts themselves say: what lies between blocks moves by the growth in front
    /// of it, and what lies in a block is in the segment of the block's latest replacement, at
    /// the offset the document had when it was made, moved on by the edits in front since.
    #[test]
    fn replacements_in_any_order_map_like_the_final_text() {
        const BLOCKS: usize = 5;
        const GAP: usize = 4;
        const FIRST: usize = 6;

        // Where block `i` starts in a document whose blocks have these lengths.
        fn doc_start(lengths: &[usize; BLOCKS], i: usize) -> usize {
            GAP * (i + 1) + lengths[..i].iter().sum::<usize>()
        }

        for seed in 0..200u64 {
            let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut next = |n: usize| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state % n as u64) as usize
            };
            let mut lengths = [FIRST; BLOCKS];
            // Per block: the segment of its latest replacement, and where the document had it.
            let mut latest: [Option<(FileId, usize)>; BLOCKS] = [None; BLOCKS];
            let mut map = DocMap::default();
            let mut segments = 0;

            for _ in 0..=next(12) {
                let block = next(BLOCKS);
                let begin = doc_start(&lengths, block);
                let now = 2 + next(30);
                let growth = now as isize - lengths[block] as isize;

                segments += 1;
                map.replace((begin, begin + now), growth, FileId(100 + segments));
                lengths[block] = now;
                latest[block] = Some((FileId(100 + segments), begin));

                for i in 0..BLOCKS {
                    let compile_gap = i * (GAP + FIRST);
                    let compile_block = compile_gap + GAP;
                    let doc = doc_start(&lengths, i);

                    for k in 0..GAP {
                        assert_eq!(
                            map.to_doc(compile_gap + k, Bias::Outside),
                            Some(doc - GAP + k),
                            "seed {seed}: gap {i} offset {k}"
                        );
                    }

                    for k in 1..lengths[i] - 1 {
                        match latest[i] {
                            Some((segment, made_at)) => {
                                assert_eq!(
                                    map.place(doc + k),
                                    Place::Replaced(segment, made_at + k),
                                    "seed {seed}: block {i} offset {k}"
                                );
                                assert_eq!(
                                    map.segment_to_doc(segment, made_at + k),
                                    Some(doc + k),
                                    "seed {seed}: block {i} segment offset {k}"
                                );
                            }
                            None => assert_eq!(
                                map.place(doc + k),
                                Place::Checked(compile_block + k),
                                "seed {seed}: untouched block {i} offset {k}"
                            ),
                        }
                    }
                }
            }
        }
    }
}
