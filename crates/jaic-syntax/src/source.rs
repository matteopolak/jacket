//! Source files, spans and diagnostics.
//!
//! `jaic::source::LineIndex` is the one place that turns a byte offset into a line and column, and back. The compiler, diagnostic renderer, `jailint`, language server and playground all use it. Nothing else should count newlines.
//!
//! ```rust,ignore
//! let index = LineIndex::new(text);
//! let (line, col) = index.line_col(text, offset);   // one-based, columns in characters
//! ```
//! ## Offsets, lines and columns
//!
//! - `LineIndex::new` makes one pass; every query after is a binary search. A line ends at `\n`; a `\r` before it isn't part of the line, so CRLF behaves like LF.
//! - Column flavours: `line_col` (characters, what the CLI prints), `line_byte_col` (bytes, what `#location` and debug info use), `utf16_position` / `offset_utf16` (the language-server protocol's unit).
//! - Offsets past the end clamp. Offsets inside a character move back to its start.
//! - Each `SourceFile` owns an index (`SourceFile::lines()`). For one-off questions without an index use `source::line_start` / `line_end`; don't write `text[..x].rfind('\n')`.
//! - `SourceFile::path` is a `SourcePath`: `File(PathBuf)` or `Virtual(label)` for text with no file (`#import,string`, `#insert` expansions). Virtual sources print as `<label>`; the brackets belong to `Display`, the only place a name becomes text.
//!
//! ## Changing positions
//!
//! - The renderer takes the index through `Label::lines` and `Fix::lines`. A caller rendering many reports from one big file (jailint) builds the index once and passes it, or rendering goes quadratic.
//! - Protocol wrapping lives in `jai-language-server/src/position.rs`; position logic itself belongs in `jaic`.
//! - Keep the UTF-16 conversions exact, including surrogate pairs.
use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::{OnceLock, RwLock};

use crate::shared::Lock;

mod suggestion;

/// The offset of the first `\n` or `\r` in `bytes`, found eight bytes at a time.
#[allow(
    clippy::disallowed_methods,
    reason = "scans host text a word at a time, not program data"
)]
fn find_line_break(bytes: &[u8]) -> Option<usize> {
    const ONES: u64 = u64::from_ne_bytes([0x01; 8]);
    const HIGHS: u64 = u64::from_ne_bytes([0x80; 8]);
    let (words, rest) = bytes.as_chunks::<8>();
    let mut base = 0;

    for chunk in words {
        let word = u64::from_ne_bytes(*chunk);
        // A byte of `word ^ pattern` is zero where `word` has that byte; the test below is
        // non-zero exactly when some byte is zero, and the scan then finds which.
        let lf = word ^ (ONES * u64::from(b'\n'));
        let cr = word ^ (ONES * u64::from(b'\r'));
        let hit = ((lf.wrapping_sub(ONES) & !lf) | (cr.wrapping_sub(ONES) & !cr)) & HIGHS;

        if hit != 0 {
            let within = chunk.iter().position(|&b| b == b'\n' || b == b'\r');
            return within.map(|at| base + at);
        }

        base += 8;
    }

    rest.iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .map(|at| base + at)
}

pub use suggestion::{Applicability, Edit, ImportSuggestion, Suggestion, Suggestions};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
/// Names a file in a [`SourceMap`].
pub struct FileId(pub u32);

/// Which file a tree was read from does not make it a different tree: files always compare
/// equal.
impl<Cx: ?Sized> structeq::StructEq<Cx> for FileId {
    fn struct_eq(&self, _: &Self, _: &Cx) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
/// A byte range `start..end` of one file.
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

/// The same byte range, in whichever file.
impl<Cx: ?Sized> structeq::StructEq<Cx> for Span {
    fn struct_eq(&self, other: &Self, _: &Cx) -> bool {
        self.start == other.start && self.end == other.end
    }
}

impl Span {
    /// No location: a diagnostic or note with this span prints without a file and snippet.
    /// It is the only span without one; `Span` has no `Default`, so an empty span at the start
    /// of the first file always means that place.
    pub const NONE: Span = Span {
        file: FileId(u32::MAX),
        start: 0,
        end: 0,
    };

    /// The span `start..end` of `file`.
    pub fn new(file: FileId, start: usize, end: usize) -> Self {
        Self {
            file,
            start: start as u32,
            end: end as u32,
        }
    }

    #[must_use]
    /// The smallest span covering both, in `self`'s file.
    pub fn to(self, other: Span) -> Span {
        Span {
            file: self.file,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// Where the lines of one text start and end: the single answer to "which line and column is
/// this offset" for the compiler, the renderer, the language server and the linter.
///
/// Lines end at `\n`, `\r\n` or a lone `\r`, the three endings the language server protocol
/// names; the line ending is not part of the line (`line_end` excludes it). Offsets are bytes. Columns are counted in characters
/// (`line_col`) or UTF-16 units (`utf16_position`, the language server protocol's unit).
/// Building is one pass; every query after that is a binary search, so callers that ask
/// about many offsets of one text build the index once and keep it (`SourceFile::lines`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineIndex {
    starts: Vec<u32>,
    ends: Vec<u32>,
}

impl LineIndex {
    /// Builds the index in one pass over `text`.
    pub fn new(text: &str) -> Self {
        let mut index = Self {
            starts: vec![0],
            ends: Vec::new(),
        };

        index.scan(text);
        index
    }

    /// Bring the index up to date after an edit: `text` is the new text and `from` the first
    /// byte that differs from the text the index was built for. Lines before the one holding
    /// `from` keep their entries; that line and every one after it are scanned again.
    pub fn update(&mut self, text: &str, from: usize) {
        let mut from = from.min(text.len());

        // A `\n` typed after a `\r` turns that line ending into `\r\n`.
        if from > 0 && text.as_bytes()[from - 1] == b'\r' {
            from -= 1;
        }

        let line = self.line_of(from);

        self.starts.truncate(line + 1);
        self.ends.truncate(line);
        self.scan(text);
    }

    /// Record the lines of `text` from the start of the last known line to the end.
    fn scan(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut at = self.starts.last().map_or(0, |&start| start as usize);

        while let Some(found) = find_line_break(&bytes[at..]) {
            let end = at + found;
            let next = if bytes[end] == b'\r' && bytes.get(end + 1) == Some(&b'\n') {
                end + 2
            } else {
                end + 1
            };

            self.ends.push(end as u32);
            self.starts.push(next as u32);
            at = next;
        }

        self.ends.push(text.len() as u32);
    }

    /// The number of lines: one more than the newlines, so the empty text has one, and a text
    /// ending in a newline has an empty last line.
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The zero-based line holding `offset`; offsets past the end belong to the last line.
    pub fn line_of(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|&start| start as usize <= offset)
            .saturating_sub(1)
    }

    /// The offset where the line holding `offset` starts.
    pub fn line_start(&self, offset: usize) -> usize {
        self.starts[self.line_of(offset)] as usize
    }

    /// The offset where the line holding `offset` ends, before its `\n` and any `\r` in front
    /// of it.
    pub fn line_end(&self, offset: usize) -> usize {
        self.ends[self.line_of(offset)] as usize
    }

    /// The byte range of zero-based `line`, without its line ending.
    pub fn line_range(&self, line: usize) -> Option<(usize, usize)> {
        Some((*self.starts.get(line)? as usize, self.ends[line] as usize))
    }

    /// The byte ranges of every line, in order.
    pub fn lines(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.starts
            .iter()
            .zip(&self.ends)
            .map(|(&start, &end)| (start as usize, end as usize))
    }

    /// One-based line and column of `offset` in `text` (the text the index was built from),
    /// the column counted in characters. An offset past the end or inside a character is moved
    /// back to the character it falls in.
    pub fn line_col(&self, text: &str, offset: usize) -> (usize, usize) {
        let offset = text.floor_char_boundary(offset.min(text.len()));
        let line = self.line_of(offset);
        let start = self.starts[line] as usize;

        (line + 1, text[start..offset].chars().count() + 1)
    }

    /// One-based line and column of `offset`, the column counted in bytes.
    pub fn line_byte_col(&self, offset: usize) -> (usize, usize) {
        let line = self.line_of(offset);
        (line + 1, offset - self.starts[line] as usize + 1)
    }

    /// Zero-based line and UTF-16 column of `offset` in `text`, or `None` for an offset past
    /// the end or inside a character. An offset inside a line ending counts to the line's end.
    pub fn utf16_position(&self, text: &str, offset: usize) -> Option<(u32, u32)> {
        if offset > text.len() || !text.is_char_boundary(offset) {
            return None;
        }

        let line = self.line_of(offset);
        let end = offset.min(self.ends[line] as usize);
        let column = utf16_len(&text[self.starts[line] as usize..end]);

        Some((line as u32, column))
    }

    /// The offset of zero-based `line` and UTF-16 column `column` in `text`, clamped the way
    /// the language server protocol asks: a line past the last one names the end of the text,
    /// a column past the line's end names the line's end, and a column inside a surrogate pair
    /// names the start of that character.
    pub fn offset_utf16(&self, text: &str, line: u32, column: u32) -> usize {
        let Some((start, end)) = self.line_range(line as usize) else {
            return text.len();
        };
        let mut units = 0u32;

        for (relative, ch) in text[start..end].char_indices() {
            units += ch.len_utf16() as u32;

            if units > column {
                return start + relative;
            }
        }

        end
    }
}

/// The length of `text` in UTF-16 units, the language server protocol's column unit.
pub fn utf16_len(text: &str) -> u32 {
    // Most source lines are ASCII, where a byte is a unit; the check is cheaper than decoding.
    if text.is_ascii() {
        return text.len() as u32;
    }

    text.chars().map(|c| c.len_utf16() as u32).sum()
}

/// The start of the line holding `offset` in `text`, for callers that ask once. For many
/// offsets of one text, build a `LineIndex`. An offset past the end counts as the end; one
/// inside a character is fine.
pub fn line_start(text: &str, offset: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = offset.min(bytes.len());

    // The `\n` of a `\r\n` still belongs to the line the `\r` ends.
    if end > 0 && bytes.get(end) == Some(&b'\n') && bytes[end - 1] == b'\r' {
        end -= 1;
    }

    bytes[..end]
        .iter()
        .rposition(|&b| b == b'\n' || b == b'\r')
        .map_or(0, |n| n + 1)
}

/// The end of the line holding `offset` in `text`, before its line break (`\n`, `\r\n` or a
/// lone `\r`); the counterpart of `line_start`.
pub fn line_end(text: &str, offset: usize) -> usize {
    let bytes = text.as_bytes();
    let mut from = offset.min(bytes.len());

    if from > 0 && bytes.get(from) == Some(&b'\n') && bytes[from - 1] == b'\r' {
        from -= 1;
    }

    from + bytes[from..]
        .iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .unwrap_or(bytes.len() - from)
}

/// What a source is named: a file on disk, or a label for text with no file (`#import,string`,
/// `add_build_string`, `#insert` expansions).
///
/// A virtual source prints as its label in angle brackets (`<added string 1>`), in
/// diagnostics, `#file` and `#location` alike; the brackets are not part of the label.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourcePath {
    File(PathBuf),
    Virtual(String),
}

impl SourcePath {
    /// A source with no file on disk, named by `label` (written without the angle brackets).
    pub fn virtual_source(label: impl Into<String>) -> Self {
        SourcePath::Virtual(label.into())
    }

    /// The path of a source that is a file, `None` for a virtual one.
    pub fn as_file(&self) -> Option<&Path> {
        match self {
            SourcePath::File(path) => Some(path),
            SourcePath::Virtual(_) => None,
        }
    }

    /// Whether the source has no file on disk.
    pub fn is_virtual(&self) -> bool {
        matches!(self, SourcePath::Virtual(_))
    }

    /// The name as a path, for splitting it into a directory and a file name. A virtual
    /// source's path is its printed label.
    pub fn to_path(&self) -> Cow<'_, Path> {
        match self {
            SourcePath::File(path) => Cow::Borrowed(path),
            SourcePath::Virtual(_) => Cow::Owned(PathBuf::from(self.to_string())),
        }
    }
}

impl fmt::Display for SourcePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourcePath::File(path) => path.display().fmt(f),
            SourcePath::Virtual(label) => write!(f, "<{label}>"),
        }
    }
}

/// Text read as a path names a file; a virtual source is always made with
/// [`SourcePath::virtual_source`].
impl From<PathBuf> for SourcePath {
    fn from(path: PathBuf) -> Self {
        SourcePath::File(path)
    }
}

impl From<&Path> for SourcePath {
    fn from(path: &Path) -> Self {
        SourcePath::File(path.to_path_buf())
    }
}

impl From<String> for SourcePath {
    fn from(path: String) -> Self {
        SourcePath::File(path.into())
    }
}

impl From<&str> for SourcePath {
    fn from(path: &str) -> Self {
        SourcePath::File(path.into())
    }
}

#[derive(Clone)]
/// A source's name, text and line index.
pub struct SourceFile {
    pub path: SourcePath,
    pub text: Arc<str>,
    /// Built the first time something asks (a diagnostic, a location), so a file nothing asks
    /// about is never indexed.
    lines: OnceLock<LineIndex>,
    segment: Option<Segment>,
}

/// Where a source that replaces part of another one belongs: the new text of one block of
/// `of`, held as a source of its own so that nothing after the block in `of` has to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The file whose text this replaces a part of.
    pub of: FileId,
    /// The line of `of` (one-based, as `of`'s own text numbers it) where the replaced part
    /// started: the first line of the segment's text.
    pub line: u32,
    /// The line of `of` where the replaced part ended.
    pub last: u32,
    /// The line of this segment's text where the block starts: 1 when the text is the block
    /// alone, the line of its `{` in the file when the text is the whole file as it was then.
    pub at: u32,
}

impl SourceFile {
    /// A source with the given text. Its lines are indexed when first asked about.
    pub fn new(path: SourcePath, text: Arc<str>) -> Self {
        Self {
            path,
            text,
            lines: OnceLock::new(),
            segment: None,
        }
    }

    /// A text holding the new version of a block of `of` that took lines `line..=last` of `of`;
    /// the block starts at byte `block` of `text`, at the column it had in `of`. `text` is either the
    /// block alone (padded to its column) or the whole file as it is now, so that the offsets
    /// of the block are the editor's.
    pub fn segment(
        path: SourcePath,
        text: Arc<str>,
        of: FileId,
        (line, last): (u32, u32),
        block: usize,
    ) -> Self {
        let mut file = Self::new(path, text);
        let at = file.lines().line_of(block) as u32 + 1;

        file.segment = Some(Segment {
            of,
            line,
            last,
            at,
        });
        file
    }

    /// What this source replaces a part of, when it is a segment.
    pub fn segment_of(&self) -> Option<Segment> {
        self.segment
    }

    /// A source with no file on disk: `#import,string`, `add_build_string` or an expansion.
    pub fn is_virtual(&self) -> bool {
        self.path.is_virtual()
    }

    /// A file whose line index was built elsewhere, from the same `text`.
    pub fn with_lines(path: SourcePath, text: Arc<str>, lines: LineIndex) -> Self {
        Self {
            path,
            text,
            lines: OnceLock::from(lines),
            segment: None,
        }
    }

    /// The file's line index, built the first time it is asked for.
    pub fn lines(&self) -> &LineIndex {
        self.lines.get_or_init(|| LineIndex::new(&self.text))
    }

    /// Whether something has asked for a line of the file.
    pub fn has_lines(&self) -> bool {
        self.lines.get().is_some()
    }

    /// One-based line and column of a byte offset. The column counts bytes, as the compiler's
    /// own locations (`#location`, debug info) do; `LineIndex::line_col` counts characters.
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let (line, col) = self.lines().line_byte_col(offset as usize);
        (line as u32, col as u32)
    }

    /// Byte offset of a one-based line and column (clamped to the file).
    pub fn offset_of(&self, line: u32, col: u32) -> u32 {
        let lines = self.lines();
        let index = (line.max(1) as usize - 1).min(lines.line_count() - 1);
        let start = lines.line_range(index).map_or(0, |r| r.0) as u32;

        (start + col.max(1) - 1).min(self.text.len() as u32)
    }

    /// The text of one-based `line`, without its line ending.
    pub fn line_text(&self, line: u32) -> &str {
        let (start, end) = self
            .lines()
            .line_range(line as usize - 1)
            .unwrap_or((self.text.len(), self.text.len()));
        &self.text[start..end]
    }
}

/// The files of a map, in id order. Append-only and shared by every map made with
/// `SourceMap::share`: a cross build's two compilers number their files from one table, so a
/// span means the same file to both. A compile uses it from one thread at a time; the locks make
/// handing the compile (or a snapshot of its sources) to another thread sound.
#[derive(Default)]
struct FileTable {
    /// Only `push` and `replace` write, and `get` hands out references into a file's `Arc`
    /// allocation, not into this vector, so they stay valid while the table grows. A file
    /// `replace` takes out is dropped only by `SourceMap::replace_file`, when no reference to it
    /// can be alive.
    files: RwLock<Vec<Arc<SourceFile>>>,
    /// The code-record members (`Code_Declaration.type_inst`, or `Code_Declaration.*` for all of a
    /// type's) that compile-time code checked against these files reads
    /// (`SourceMap::note_node_read`).
    node_reads: Lock<ReadMap>,
    /// The `TYPECHECKED_*` bits these files set. Kept per table: a workspace's own sources
    /// cannot receive its messages, so the build-wide bits are too coarse for its export.
    bits: AtomicU8,
    /// Another map of the build has named `Message_Typechecked`: the answer of
    /// `SourceMap::may_export_typed_code`, kept once it is `true` because the bits only turn on.
    named_outside: AtomicBool,
    /// The same for the answer of `SourceMap::may_export_types`.
    types_read_outside: AtomicBool,
    /// How many of the files have been searched for `code_of` without finding it, and whether
    /// one names it (`SourceMap::names_code_of`).
    code_of_searched: AtomicUsize,
    code_of_named: AtomicBool,
    /// The answer of `SourceMap::may_export_bodies` and the generation of the build's sources it
    /// was made at, as `(generation + 1) << 1 | answer`; 0 before the first.
    bodies_read: AtomicU64,
    /// The blocks that have a segment now.
    replaced: Lock<Vec<Replaced>>,
    /// Files `SourceMap::replace_file` took the place of while another map read the table, kept
    /// alive for the references `get` handed out before.
    replaced_files: Lock<Vec<Arc<SourceFile>>>,
}

/// A block of a file whose current text is a segment: the lines it had in the file's own text
/// and how many the segment has.
#[derive(Clone, Copy, Debug)]
struct Replaced {
    of: FileId,
    first: u32,
    last: u32,
    lines: u32,
}

impl FileTable {
    fn files(&self) -> std::sync::RwLockReadGuard<'_, Vec<Arc<SourceFile>>> {
        self.files
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn files_mut(&self) -> std::sync::RwLockWriteGuard<'_, Vec<Arc<SourceFile>>> {
        self.files
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn push(&self, file: SourceFile) -> FileId {
        let mut files = self.files_mut();

        files.push(Arc::new(file));
        FileId(files.len() as u32 - 1)
    }

    fn get(&self, id: FileId) -> Option<&SourceFile> {
        let file = Arc::as_ptr(self.files().get(id.0 as usize)?);

        // SAFETY: a file leaves the table only through `SourceMap::replace_file`, which drops it
        // when no map but its own (borrowed mutably) reads the table, and keeps it in
        // `replaced_files` otherwise; no other reader holds a file. So the allocation outlives the borrow this reference came
        // from, and a `SourceFile` is never changed once added.
        #[allow(unsafe_code)]
        Some(unsafe { &*file })
    }

    /// Put `file` at `id`, returning the file it takes the place of.
    fn replace(&self, id: FileId, file: SourceFile) -> Arc<SourceFile> {
        std::mem::replace(&mut self.files_mut()[id.0 as usize], Arc::new(file))
    }

    fn len(&self) -> usize {
        self.files().len()
    }
}

#[derive(Default)]
/// The sources of a compile, by [`FileId`]. A clone is a snapshot; [`SourceMap::share`] makes a
/// map that sees later additions too.
pub struct SourceMap {
    table: Arc<FileTable>,
    typechecked_use: TypecheckedUse,
    library: LibraryRoot,
}

/// The spellings of the standard library's folder, with `/` between the parts: files of it that
/// declare or deliver what a build is searched for are not counted as asking for it.
#[derive(Clone, Default)]
struct LibraryRoot(Arc<[String]>);

impl LibraryRoot {
    /// Whether `path` is the library's own `file`. A project's file of that name is not.
    fn holds(&self, path: &SourcePath, file: &str) -> bool {
        let Some(path) = path.as_file() else {
            return false;
        };
        let path = crate::paths::to_slash(&path.to_string_lossy());

        self.0.iter().any(|root| {
            path.strip_prefix(root.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                == Some(file)
        })
    }
}

impl Clone for SourceMap {
    /// A snapshot: later additions to either map are not seen by the other (`share` is the map
    /// that follows).
    fn clone(&self) -> Self {
        let copy = FileTable {
            files: RwLock::new(self.table.files().clone()),
            bits: AtomicU8::new(self.table.bits.load(Relaxed)),
            replaced: Lock::new(self.table.replaced.borrow().clone()),
            ..FileTable::default()
        };

        Self {
            table: Arc::new(copy),
            typechecked_use: self.typechecked_use.clone(),
            library: self.library.clone(),
        }
    }
}

/// What the sources of one build say about reading `Message_Typechecked`, shared by every
/// compiler of the build (see `Compiler::attach_workspaces`). Bits only ever turn on, so a
/// build that cannot be sure keeps the full export.
pub type TypecheckedUse = Arc<TypecheckedState>;

/// The bits of a `TypecheckedUse`, and the file tables of the maps that report to it (so the
/// files of every compiler of the build can be searched for the readers of procedure bodies).
#[derive(Default)]
pub struct TypecheckedState {
    bits: AtomicU8,
    /// Grows with each file any map of the build gains or replaces, and with each new map, so
    /// an answer worked out from the sources says when to work it out again.
    generation: AtomicU32,
    tables: Lock<Vec<Arc<FileTable>>>,
}

impl TypecheckedState {
    /// The bits set so far: whether and how the program reads `Message_Typechecked`.
    pub fn get(&self) -> u8 {
        self.bits.load(Relaxed)
    }

    fn set(&self, bits: u8) {
        self.bits.store(bits, Relaxed);
    }

    fn register(&self, table: &Arc<FileTable>) {
        let mut tables = self.tables.borrow_mut();

        if !tables.iter().any(|known| Arc::ptr_eq(known, table)) {
            tables.push(table.clone());
            self.changed();
        }
    }

    /// Notes that the sources of the build changed; called after the change.
    fn changed(&self) {
        self.generation.fetch_add(1, Relaxed);
    }
}

/// Some source names `Message_Typechecked`, or the count of what still waits to be checked,
/// outside the files that define and deliver them: bodies are checked ahead for such a reader.
/// No code can look inside a TYPECHECKED message when none does, and the contents are not
/// exported.
pub const TYPECHECKED_NAMED: u8 = 1;

/// Some source names `compiler_get_nodes` outside the `Compiler` module's declaration of it:
/// compile-time code may ask for typed code trees, which carry each expression's type.
pub const CODE_NODES_NAMED: u8 = 4;

/// Some source of the map names `Message_Typechecked`, the `Compiler` module that declares it
/// included: without one, no code of the map knows a code record.
const RECORDS_NAMED: u8 = 8;

/// Code of the map reads the type of a node (`Code_Node.type`).
const TYPES_READ: u8 = 16;

/// Code of the map waits for the compiler's messages: without it, no code of the map holds a node
/// of another workspace.
const MESSAGES_TAKEN: u8 = 32;

/// Some source names `get_type_table` or `get_runtime_info`, which gives the same table, outside
/// [`TYPE_TABLE_FILES`]: compile-time code may list the types a workspace of the build made.
const TYPE_TABLE_NAMED: u8 = 64;

/// The names a source is searched for, each with the bit that asks for it and says it was found.
const NAMES: [(u8, &[u8]); 5] = [
    (TYPECHECKED_NAMED, b"Message_Typechecked"),
    (TYPECHECKED_NAMED, b"num_items_waiting_to_typecheck"),
    (CODE_NODES_NAMED, b"compiler_get_nodes"),
    (TYPE_TABLE_NAMED, b"get_type_table"),
    (TYPE_TABLE_NAMED, b"get_runtime_info"),
];

/// The library files that name the type table and list no types: the declarations, and the leak
/// report, which reads the program's globals.
const TYPE_TABLE_FILES: [&str; 2] = ["Compiler/workspace.jai", "Basic/leak-builder.jai"];

/// How many bytes of each name the search window holds: the shortest name's length.
const WINDOW: usize = 14;

/// For each pair of bytes, how far the search window moves when the pair ends it: the distance
/// from the pair's last use in any name (its first `WINDOW` bytes) to the window's end, or
/// `WINDOW - 1` when no name has the pair. Zero for the pair that ends a name's window.
static NAME_SHIFTS: [u8; 1 << 16] = name_shifts();

#[allow(
    clippy::large_stack_arrays,
    reason = "evaluated at compile time into a static"
)]
const fn name_shifts() -> [u8; 1 << 16] {
    let mut shifts = [(WINDOW - 1) as u8; 1 << 16];
    let mut name = 0;

    while name < NAMES.len() {
        let mut end = 1;

        while end < WINDOW {
            let text = NAMES[name].1;
            let pair = (text[end - 1] as usize) << 8 | text[end] as usize;
            let shift = (WINDOW - 1 - end) as u8;

            if shift < shifts[pair] {
                shifts[pair] = shift;
            }

            end += 1;
        }

        name += 1;
    }

    shifts
}

/// The bits of the names of `wanted` that `text` spells anywhere: in code, a comment, a string or
/// part of a longer name. It looks for all of them at once and stops when it has found what it
/// was asked for. The window moves by the shift of the two bytes that end it (the Wu-Manber
/// search), so most bytes are never compared with a name.
fn names_in(text: &str, wanted: u8) -> u8 {
    let bytes = text.as_bytes();
    let mut found = 0;
    let mut end = WINDOW - 1;

    while end < bytes.len() {
        let pair = usize::from(bytes[end - 1]) << 8 | usize::from(bytes[end]);
        let shift = NAME_SHIFTS[pair];

        if shift != 0 {
            end += usize::from(shift);

            continue;
        }

        let start = end + 1 - WINDOW;

        for (bit, name) in NAMES {
            if bytes[start..].starts_with(name) {
                found |= bit;
            }
        }

        if wanted & !found == 0 {
            break;
        }

        end += 1;
    }

    found & wanted
}

fn note_typechecked_name(
    usage: &TypecheckedUse,
    table: &FileTable,
    library: &LibraryRoot,
    path: &SourcePath,
    text: &str,
) {
    // The message is asked for by each table, the others by the build.
    let known = usage.get() & !TYPECHECKED_NAMED | table.bits.load(Relaxed) & TYPECHECKED_NAMED;
    let wanted = NAMES.iter().fold(0, |bits, (bit, _)| bits | bit) & !known;

    if wanted == 0 {
        return;
    }

    let found = names_in(text, wanted);
    let has_message = found & TYPECHECKED_NAMED != 0;
    let mut asked = found & (CODE_NODES_NAMED | TYPE_TABLE_NAMED);

    if asked & TYPE_TABLE_NAMED != 0
        && TYPE_TABLE_FILES
            .iter()
            .any(|file| library.holds(path, file))
    {
        asked &= !TYPE_TABLE_NAMED;
    }

    if asked != 0 && !library.holds(path, "Compiler/workspace.jai") {
        usage.set(usage.get() | asked);
    }

    if has_message {
        table.bits.fetch_or(RECORDS_NAMED, Relaxed);
    }

    // The record type itself and the delivery code of the `Compiler` module.
    if has_message && !library.holds(path, "Compiler/contract-records.jai") {
        table.bits.fetch_or(TYPECHECKED_NAMED, Relaxed);
        usage.set(usage.get() | TYPECHECKED_NAMED);
    }
}

impl SourceMap {
    /// Whether code of the build may list the types a workspace made (`get_type_table`,
    /// `get_runtime_info`). The answer only turns to `true`, as sources are added.
    pub fn may_list_types(&self) -> bool {
        self.typechecked_use.get() & TYPE_TABLE_NAMED != 0
    }

    /// Whether compile-time code of the build may see the types of checked expressions: some
    /// source asks for typed code trees (`CODE_NODES_NAMED`), or a source of another map names
    /// `Message_Typechecked` (`TYPECHECKED_NAMED`). Bits only turn on, as sources are added. This
    /// map's own sources cannot take its workspace's messages, so a library of the program that
    /// names the message does not make the program keep the type of every expression.
    pub fn may_export_typed_code(&self) -> bool {
        let bits = self.typechecked_use.get();

        if bits & CODE_NODES_NAMED != 0 {
            return true;
        }

        bits & TYPECHECKED_NAMED != 0 && self.message_named_outside()
    }

    /// Whether a source of another map names `Message_Typechecked`.
    fn message_named_outside(&self) -> bool {
        // Once another map names the message it keeps naming it, so only the answer `no` is looked up again.
        if self.table.named_outside.load(Relaxed) {
            return true;
        }

        let named = self.typechecked_use_outside() & TYPECHECKED_NAMED != 0;

        if named {
            self.table.named_outside.store(true, Relaxed);
        }

        named
    }

    /// Whether the checked body of a procedure may be read: compile-time code may take a
    /// workspace's `TYPECHECKED` messages, or ask for the nodes of `code_of(f)`, which takes both
    /// names.
    #[inline]
    pub fn may_export_bodies(&self) -> bool {
        // Asked for every checked expression, and no for nearly every build.
        self.typechecked_use.get() & (CODE_NODES_NAMED | TYPECHECKED_NAMED) != 0
            && self.bodies_read()
    }

    /// Asked for every checked expression of a build that names either: worked out once for
    /// each state of the sources.
    fn bodies_read(&self) -> bool {
        let at = u64::from(self.typechecked_use.generation.load(Relaxed)) + 1;
        let known = self.table.bodies_read.load(Relaxed);

        if known >> 1 == at {
            return known & 1 != 0;
        }

        let read = self.find_bodies_read();

        self.table
            .bodies_read
            .store(at << 1 | u64::from(read), Relaxed);
        read
    }

    fn find_bodies_read(&self) -> bool {
        let bits = self.typechecked_use.get();

        bits & CODE_NODES_NAMED != 0 && self.names_code_of()
            || bits & TYPECHECKED_NAMED != 0 && self.message_named_outside()
    }

    /// Whether a file of this map spells `code_of`. Only asked where `compiler_get_nodes` is
    /// named, and each file is searched once.
    fn names_code_of(&self) -> bool {
        if self.table.code_of_named.load(Relaxed) {
            return true;
        }

        let files = self.table.files();
        let searched = self.table.code_of_searched.load(Relaxed);

        if searched >= files.len() {
            return false;
        }

        let named = files[searched..]
            .iter()
            .any(|file| file.text.contains("code_of"));

        self.table.code_of_searched.store(files.len(), Relaxed);

        if named {
            self.table.code_of_named.store(true, Relaxed);
        }

        named
    }

    /// Whether the type of each checked expression must be kept: typed code may be exported
    /// (`may_export_typed_code`), and in more than messages whose readers never look at a type.
    #[inline]
    pub fn may_export_types(&self) -> bool {
        // Asked for every checked expression: the build-wide bits answer for nearly every build
        // in which nothing reads a type.
        self.typechecked_use.get() & (CODE_NODES_NAMED | TYPES_READ) != 0
            && self.types_read_outside()
    }

    fn types_read_outside(&self) -> bool {
        if !self.may_export_typed_code() {
            return false;
        }

        if self.typechecked_use.get() & CODE_NODES_NAMED != 0
            || self.table.types_read_outside.load(Relaxed)
        {
            return true;
        }

        // As with the name of the message, only the answer `no` is looked up again.
        let read = self
            .typechecked_use
            .tables
            .borrow()
            .iter()
            .filter(|table| !Arc::ptr_eq(table, &self.table))
            .any(|table| {
                table.bits.load(Relaxed) & (TYPES_READ | MESSAGES_TAKEN)
                    == TYPES_READ | MESSAGES_TAKEN
            });

        if read {
            self.table.types_read_outside.store(true, Relaxed);
        }

        read
    }

    /// What the sources of the build's other maps say about reading this map's TYPECHECKED
    /// messages: `TYPECHECKED_NAMED` when one names the message. This map's own files do not count: its workspace is the one
    /// intercepted, and code in it cannot take that workspace's messages (a library the program
    /// imports may name the message without ever being run by the metaprogram).
    pub fn typechecked_use_outside(&self) -> u8 {
        self.typechecked_use.register(&self.table);

        self.typechecked_use
            .tables
            .borrow()
            .iter()
            .filter(|table| !Arc::ptr_eq(table, &self.table))
            .fold(0, |bits, table| bits | table.bits.load(Relaxed))
            & TYPECHECKED_NAMED
    }

    /// Record that checked compile-time code reads member `field` of a code record (`*`:
    /// any member, as reflection may). Reads are kept per map: the map of the code that read.
    pub fn note_node_read(&self, record: &str, field: &str) {
        if matches!(record, "Code_Node" | ALL_RECORDS) && matches!(field, "type" | "*") {
            self.table.bits.fetch_or(TYPES_READ, Relaxed);
            self.typechecked_use.bits.fetch_or(TYPES_READ, Relaxed);
        }

        let mut reads = self.table.node_reads.borrow_mut();

        match reads.get_mut(record) {
            Some(fields) => {
                if !fields.contains(field) {
                    fields.insert(field.into());
                }
            }
            None => {
                reads.insert(record.into(), std::iter::once(field.into()).collect());
            }
        }
    }

    /// Checked compile-time code of this map waits for messages: what the map's code reads counts.
    pub fn note_messages_taken(&self) {
        self.table.bits.fetch_or(MESSAGES_TAKEN, Relaxed);
    }

    /// Whether code of this map waits for messages.
    pub fn takes_messages(&self) -> bool {
        self.table.bits.load(Relaxed) & MESSAGES_TAKEN != 0
    }

    /// Whether code of this map can know the code records at all.
    pub fn names_code_records(&self) -> bool {
        self.table.bits.load(Relaxed) & RECORDS_NAMED != 0
    }

    /// What the code checked against this map reads of code records.
    pub fn node_reads_here(&self) -> NodeReads {
        NodeReads(self.table.node_reads.borrow().clone())
    }

    /// What the code of the build's other maps reads of code records: the sources the message of
    /// this map's workspace goes to (see `typechecked_use_outside`). Code that takes no messages
    /// has none of its nodes to read.
    pub fn node_reads_outside(&self) -> NodeReads {
        self.typechecked_use.register(&self.table);
        let mut all = ReadMap::default();

        for table in self.typechecked_use.tables.borrow().iter() {
            if !Arc::ptr_eq(table, &self.table) && table.bits.load(Relaxed) & MESSAGES_TAKEN != 0 {
                for (record, fields) in table.node_reads.borrow().iter() {
                    all.entry(record.clone())
                        .or_default()
                        .extend(fields.iter().cloned());
                }
            }
        }

        NodeReads(all)
    }

    /// Names the standard library's folder by each path its files may be added under. Without
    /// one, every file counts as the program's.
    pub fn set_library_root(&mut self, roots: impl IntoIterator<Item = PathBuf>) {
        self.library = LibraryRoot(
            roots
                .into_iter()
                .map(|root| {
                    crate::paths::to_slash(&root.to_string_lossy())
                        .trim_end_matches('/')
                        .to_owned()
                })
                .collect(),
        );
    }

    /// Report this map's sources to `usage` (the build's) from now on.
    pub fn share_typechecked_use(&mut self, usage: TypecheckedUse) {
        usage.set(usage.get() | self.typechecked_use.get());
        usage.register(&self.table);
        // Generations of another build's sources say nothing of an answer made from these.
        self.table.bodies_read.store(0, Relaxed);

        self.typechecked_use = usage;
    }

    /// Adds a source and returns its id.
    pub fn add(&mut self, path: impl Into<SourcePath>, text: Arc<str>) -> FileId {
        let path = path.into();

        note_typechecked_name(
            &self.typechecked_use,
            &self.table,
            &self.library,
            &path,
            &text,
        );
        let id = self.table.push(SourceFile::new(path, text));

        self.typechecked_use.changed();
        id
    }

    /// Adds a source that is already built and returns its id.
    pub fn add_file(&mut self, file: SourceFile) -> FileId {
        note_typechecked_name(
            &self.typechecked_use,
            &self.table,
            &self.library,
            &file.path,
            &file.text,
        );
        let id = self.table.push(file);

        self.typechecked_use.changed();
        id
    }

    /// A map over the same files: what either adds, both see, under the same ids.
    #[must_use]
    pub fn share(&self) -> Self {
        Self {
            table: self.table.clone(),
            typechecked_use: self.typechecked_use.clone(),
            library: self.library.clone(),
        }
    }

    /// The text of the first file `wanted` accepts: one of this map, else one of another
    /// compiler of the same build (a metaprogram asks about the program it is building).
    #[must_use]
    pub fn find_in_build(&self, wanted: impl Fn(&SourcePath) -> bool) -> Option<Arc<str>> {
        let find = |table: &FileTable| {
            let files = table.files();

            files
                .iter()
                .find(|f| wanted(&f.path))
                .map(|f| f.text.clone())
        };

        find(&self.table).or_else(|| {
            self.typechecked_use
                .tables
                .borrow()
                .iter()
                .find_map(|table| find(table))
        })
    }

    /// The file `id` names. Only for ids of files known to exist; a span's file may be
    /// `Span::NONE`'s (builtins such as `OS` are declared nowhere), so take it with `try_get`.
    pub fn get(&self, id: FileId) -> &SourceFile {
        self.table
            .get(id)
            .expect("invariant: a span names a file of its map")
    }

    /// The file `id` names, or `None` for an id with no file (`Span::NONE`).
    pub fn try_get(&self, id: FileId) -> Option<&SourceFile> {
        self.table.get(id)
    }

    /// The file `id` names, held on to: it stays the same text whatever the map does later.
    pub fn held(&self, id: FileId) -> Option<Arc<SourceFile>> {
        self.table.files().get(id.0 as usize).cloned()
    }

    /// How many sources there are.
    pub fn len(&self) -> usize {
        self.table.len()
    }

    /// The files these sources were read from (virtual sources have none).
    pub fn files(&self) -> impl Iterator<Item = &Path> + '_ {
        (0..self.table.len() as u32)
            .filter_map(|id| self.try_get(FileId(id)))
            .filter_map(|file| file.path.as_file())
    }

    /// Whether there are no sources.
    pub fn is_empty(&self) -> bool {
        self.table.len() == 0
    }

    /// Adds a segment (`SourceFile::segment`) whose block has `lines` lines now, and makes it
    /// what the block's lines of the file read as.
    ///
    /// # Panics
    ///
    /// When `file` is not a segment.
    pub fn add_segment(&mut self, file: SourceFile, lines: u32) -> FileId {
        let segment = file.segment.expect("invariant: a segment was given");
        let id = self.add_file(file);

        self.replace_lines(segment.of, segment.line, segment.last, lines);
        id
    }

    /// Make `text` the text of `id`, which is no longer read through segments: every span of
    /// it must already be an offset of `text` (`Compiler::ide_rebase_file`). Its path stays.
    pub fn replace_text(&mut self, id: FileId, text: Arc<str>) {
        let path = self.get(id).path.clone();

        self.table.replaced.borrow_mut().retain(|r| r.of != id);
        self.replace_file(id, SourceFile::new(path, text));
    }

    /// Drop the text of the segment `id` once nothing points into it: a span still naming it
    /// reads an empty text, so a test that compares answers finds it.
    pub fn retire_segment(&mut self, id: FileId) {
        let path = self.get(id).path.clone();

        self.replace_file(id, SourceFile::new(path, Arc::from("")));
    }

    /// Put `file` at `id`. The file it takes the place of is dropped now when this map is the
    /// only one that reads the table, since `&mut self` means no reference `get` gave is alive;
    /// otherwise it is kept for another map's references until a later replacement finds this
    /// map alone.
    fn replace_file(&mut self, id: FileId, file: SourceFile) {
        let old = self.table.replace(id, file);

        // The new text is searched with the others.
        self.table.code_of_searched.store(0, Relaxed);
        self.typechecked_use.changed();
        let registered = self
            .typechecked_use
            .tables
            .borrow()
            .iter()
            .any(|table| Arc::ptr_eq(table, &self.table));
        let alone = Arc::strong_count(&self.table) == 1 + usize::from(registered);
        let mut kept = self.table.replaced_files.borrow_mut();

        if alone {
            kept.clear();
        } else {
            kept.push(old);
        }
    }

    /// Records that lines `first..=last` of file `of` (as its own text numbers them) now read
    /// as the `lines` lines of a segment. Replacing the same block again takes the place of
    /// the earlier record.
    pub fn replace_lines(&self, of: FileId, first: u32, last: u32, lines: u32) {
        let mut replaced = self.table.replaced.borrow_mut();
        let new = Replaced {
            of,
            first,
            last,
            lines,
        };

        match replaced.iter_mut().find(|r| r.of == of && r.first == first) {
            Some(known) => *known = new,
            None => replaced.push(new),
        }
    }

    /// The line `line` of file `of` (as its own text numbers it) has in the text the editor
    /// shows: the blocks replaced above it moved it.
    pub fn real_line(&self, of: FileId, line: u32) -> u32 {
        let moved: i64 = self
            .table
            .replaced
            .borrow()
            .iter()
            .filter(|r| r.of == of && r.first < line)
            .map(|r| i64::from(r.lines) - i64::from(r.last - r.first + 1))
            .sum();

        (i64::from(line) + moved).max(1) as u32
    }

    /// One-based line and column of byte `offset` of `file` in the text the editor shows: a
    /// segment is placed by the line it replaced, and the lines of a file are counted after the
    /// blocks replaced above them. Equal to `SourceFile::line_col` for a file nothing replaced.
    pub fn real_line_col(&self, file: FileId, offset: u32) -> (u32, u32) {
        let source = self.get(file);
        let (line, col) = source.line_col(offset);

        match source.segment {
            Some(segment) => (
                self.real_line(segment.of, segment.line) + line - segment.at,
                col,
            ),
            None => (self.real_line(file, line), col),
        }
    }

    /// The text of `span`, or "" for a span without a place: no file (`Span::NONE`), or a
    /// range that is reversed, past the end or not on character boundaries.
    pub fn snippet(&self, span: Span) -> &str {
        self.try_get(span.file)
            .and_then(|f| f.text.get(span.start as usize..span.end as usize))
            .unwrap_or("")
    }
}

#[cfg(test)]
mod tests;


/// The record name that stands for every code record: code that writes a tree back
/// (`compiler_modify_procedure`) needs each member of each node it was given.
pub const ALL_RECORDS: &str = "*";

/// The code record a struct named `name` is (`Typechecked(Code_Struct)` is `Typechecked`), if it
/// is one: a node of the syntax tree, or the message that carries them.
pub fn code_record(name: &str) -> Option<&str> {
    let base = name.split('(').next().unwrap_or(name);

    (base.starts_with("Code_") || matches!(base, "Typechecked" | "Message_Typechecked"))
        .then_some(base)
}

/// The members read of each code record, by record name (`*`: every member).
type ReadMap = crate::fxhash::HashMap<Box<str>, crate::fxhash::HashSet<Box<str>>>;

/// The members of code records that checked compile-time code reads (`SourceMap::node_reads_outside`).
#[derive(Clone, Debug, Default)]
pub struct NodeReads(ReadMap);

impl NodeReads {
    /// The reads named by `keys` (`Code_Declaration.name`, `Code_Struct.*`).
    pub fn of(keys: &[&str]) -> Self {
        let mut reads = ReadMap::default();

        for key in keys {
            if let Some((record, field)) = key.split_once('.') {
                reads.entry(record.into()).or_default().insert(field.into());
            }
        }

        Self(reads)
    }

    /// Adds a read of `field` of `record`.
    pub fn add(&mut self, record: &str, field: &str) {
        self.0
            .entry(record.into())
            .or_default()
            .insert(field.into());
    }

    /// Whether `field` of `record` can be read: named by some access, or its type reflected.
    pub fn wants(&self, record: &str, field: &str) -> bool {
        let named = |record: &str| {
            self.0
                .get(record)
                .is_some_and(|fields| fields.contains(field) || fields.contains("*"))
        };

        named(record) || named(ALL_RECORDS)
    }

    /// Whether any member of `record` is read.
    pub fn touches(&self, record: &str) -> bool {
        self.0.contains_key(record) || self.0.contains_key(ALL_RECORDS)
    }

    /// Whether a procedure's header or place in a TYPECHECKED message can be read: its name,
    /// parameters or result, through the message's procedure lists or the header's own record.
    pub fn reads_procedures(&self) -> bool {
        self.reads_bodies()
            || self.wants("Message_Typechecked", "procedure_headers")
            || self.wants("Message_Typechecked", "procedures")
            || self.wants("Message_Typechecked", "all")
            || self.touches("Code_Procedure_Header")
    }

    /// Whether the declarations that are not procedures (constants, variables, structs, enums) in
    /// a TYPECHECKED message can be read.
    pub fn reads_declarations(&self) -> bool {
        ["declarations", "structs", "enums", "all"]
            .iter()
            .any(|field| self.wants("Message_Typechecked", field))
            || self.touches("Code_Declaration")
            || self.touches("Code_Struct")
            || self.touches("Code_Enum")
    }

    /// Whether the body of a procedure in a TYPECHECKED message can be read: through the message's
    /// lists that hold bodies, the header's `body_or_null`, the nodes under an item, or a body's
    /// own record.
    pub fn reads_bodies(&self) -> bool {
        self.wants("Message_Typechecked", "procedure_bodies")
            || self.wants("Message_Typechecked", "all")
            || self.wants("Code_Procedure_Header", "body_or_null")
            || self.wants("Typechecked", "subexpressions")
            || self.wants("Typechecked", "expressions")
            || self.touches("Code_Procedure_Body")
    }
}
