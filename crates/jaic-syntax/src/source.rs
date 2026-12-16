//! Source files, spans and diagnostics.
use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicU8, AtomicUsize};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
/// A byte range `start..end` of one file.
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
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
    /// How far `SourceMap::reads_procedure_bodies` has looked, and what it found.
    scanned: AtomicUsize,
    /// The `TYPECHECKED_*` bits these files set. Kept per table: a workspace's own sources
    /// cannot receive its messages, so the build-wide bits are too coarse for its export.
    bits: AtomicU8,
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
        // `replaced_files` otherwise; the build's other readers take files by `Arc` (see
        // `scan_for_body_readers`). So the allocation outlives the borrow this reference came
        // from, and a `SourceFile` is never changed once added.
        #[allow(unsafe_code)]
        Some(unsafe { &*file })
    }

    /// The file at `id`, kept alive by the caller rather than by the table.
    fn get_shared(&self, id: FileId) -> Option<Arc<SourceFile>> {
        self.files().get(id.0 as usize).cloned()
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
        }
    }
}

/// Some source names `Message_Typechecked` outside the files that define and deliver it:
/// no code can look inside a TYPECHECKED message when none does, and the contents are not
/// exported.
pub const TYPECHECKED_NAMED: u8 = 1;

/// Some source can read a procedure body in a TYPECHECKED message (found by
/// `SourceMap::reads_procedure_bodies`).
pub const TYPECHECKED_BODIES: u8 = 2;

/// Some source names `compiler_get_nodes` outside the `Compiler` module's declaration of it:
/// compile-time code may ask for typed code trees, which carry each expression's type.
pub const CODE_NODES_NAMED: u8 = 4;

/// Where the `#string` at byte `at` ends: after its delimiter, or at the end of the text.
fn here_string_end(text: &str, at: usize) -> usize {
    let rest = &text[at + "#string".len()..];
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let header = rest[..line_end].trim_start_matches(|c: char| c != ' ' && c != '\t');
    let delimiter = header.trim();
    let body = at + "#string".len() + line_end;

    if delimiter.is_empty() {
        return text.len();
    }

    text[body..]
        .find(delimiter)
        .map_or(text.len(), |found| body + found + delimiter.len())
}

/// `text` with its comments blanked, for a search that must not count a word in a comment.
/// Words in strings stay: they may be code that is inserted. A `#string` runs to its
/// delimiter, and comment markers in it are text.
fn without_comments(text: &str) -> std::borrow::Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let (mut i, mut depth, mut in_string) = (0, 0usize, false);

    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();

        if depth > 0 {
            if b == b'/' && next == Some(b'*') {
                depth += 1;
                i += 2;
            } else if b == b'*' && next == Some(b'/') {
                depth -= 1;
                i += 2;
            } else {
                i += 1;
            }

            out.push(b' ');

            continue;
        }

        if in_string {
            if b == b'\\' && next.is_some() {
                out.extend_from_slice(&bytes[i..i + 2]);
                i += 2;

                continue;
            }

            in_string = b != b'"';
        } else if b == b'"' {
            in_string = true;
        } else if bytes[i..].starts_with(b"#string") {
            let end = here_string_end(text, i);

            out.extend_from_slice(&bytes[i..end]);
            i = end;

            continue;
        } else if b == b'/' && next == Some(b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }

            out.push(b' ');

            continue;
        } else if b == b'/' && next == Some(b'*') {
            depth = 1;
            i += 2;
            out.push(b' ');

            continue;
        }

        out.push(b);
        i += 1;
    }

    // Only whole comments were replaced by a space, so what is left is still valid UTF-8.
    String::from_utf8(out).map_or_else(|_| text.into(), Into::into)
}

/// Whether `text` can read the body of a procedure that a TYPECHECKED message reports: it
/// names the members that lead to one (`procedure_bodies`, `body_or_null`, `subexpressions`),
/// the node type or kind of a body, `.all` (the list that includes the bodies) or, in a file
/// that names the message, a bare `all`. Comments do not count.
fn can_read_procedure_bodies(text: &str) -> bool {
    const NAMES: [&str; 5] = [
        "procedure_bodies",
        "body_or_null",
        "subexpressions",
        "Code_Procedure_Body",
        "PROCEDURE_BODY",
    ];

    let names_message = text.contains("Message_Typechecked");
    let candidate = (names_message && text.contains("all"))
        || text.contains(".all")
        || NAMES.iter().any(|name| text.contains(name));

    if !candidate {
        return false;
    }

    let code = without_comments(text);
    let word = |at: usize, len: usize| {
        let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let bytes = code.as_bytes();
        let after = bytes.get(at + len).copied();

        !after.is_some_and(ident) && (at == 0 || !ident(bytes[at - 1]))
    };

    NAMES.iter().any(|name| code.contains(name))
        || code.match_indices(".all").any(|(at, _)| word(at + 1, 3))
        || (names_message && code.match_indices("all").any(|(at, _)| word(at, 3)))
}

const MESSAGE_NAME: &[u8] = b"Message_Typechecked";
const NODES_NAME: &[u8] = b"compiler_get_nodes";

/// How many bytes of each name the search window holds: the shorter name's length.
const WINDOW: usize = 18;

/// For each pair of bytes, how far the search window moves when the pair ends it: the distance
/// from the pair's last use in either name (its first `WINDOW` bytes) to the window's end, or
/// `WINDOW - 1` when neither name has the pair. Zero for the pair that ends a name's window.
static NAME_SHIFTS: [u8; 1 << 16] = name_shifts();

#[allow(
    clippy::large_stack_arrays,
    reason = "evaluated at compile time into a static"
)]
const fn name_shifts() -> [u8; 1 << 16] {
    let names = [MESSAGE_NAME, NODES_NAME];
    let mut shifts = [(WINDOW - 1) as u8; 1 << 16];
    let mut name = 0;

    while name < names.len() {
        let mut end = 1;

        while end < WINDOW {
            let pair = (names[name][end - 1] as usize) << 8 | names[name][end] as usize;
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

/// Whether `text` spells `Message_Typechecked` (first) and `compiler_get_nodes` (second),
/// anywhere: in code, a comment, a string or part of a longer name. It looks for both at once
/// and stops when it has found all it was asked for. The window moves by the shift of the two
/// bytes that end it (the Wu-Manber search), so most bytes are never compared with a name.
fn names_in(text: &str, message: bool, nodes: bool) -> (bool, bool) {
    let bytes = text.as_bytes();
    let (mut found_message, mut found_nodes) = (false, false);
    let mut end = WINDOW - 1;

    while end < bytes.len() {
        let pair = usize::from(bytes[end - 1]) << 8 | usize::from(bytes[end]);
        let shift = NAME_SHIFTS[pair];

        if shift != 0 {
            end += usize::from(shift);

            continue;
        }

        let start = end + 1 - WINDOW;

        found_message |= bytes[start..].starts_with(MESSAGE_NAME);
        found_nodes |= bytes[start..].starts_with(NODES_NAME);

        if (found_message || !message) && (found_nodes || !nodes) {
            break;
        }

        end += 1;
    }

    (found_message, found_nodes)
}

fn note_typechecked_name(usage: &TypecheckedUse, table: &FileTable, path: &SourcePath, text: &str) {
    let want_nodes = usage.get() & CODE_NODES_NAMED == 0;
    let want_message = table.bits.load(Relaxed) & TYPECHECKED_NAMED == 0;

    if !want_nodes && !want_message {
        return;
    }

    let (has_message, has_nodes) = names_in(text, want_message, want_nodes);

    if has_nodes && !crate::paths::to_slash(&path.to_string()).ends_with("Compiler/workspace.jai") {
        usage.set(usage.get() | CODE_NODES_NAMED);
    }

    // The record type itself and the delivery code of the `Compiler` module.
    if has_message
        && !crate::paths::to_slash(&path.to_string()).ends_with("Compiler/contract-records.jai")
    {
        table.bits.fetch_or(TYPECHECKED_NAMED, Relaxed);
        usage.set(usage.get() | TYPECHECKED_NAMED);
    }
}

impl SourceMap {
    /// Whether any source of the build can read the body of a procedure reported by a
    /// TYPECHECKED message (see `can_read_procedure_bodies`). Files are looked at once, as they
    /// appear, so ask only when a metaprogram names the message. The record definition and the
    /// `Compiler` module's declarations do not count.
    pub fn reads_procedure_bodies(&self) -> bool {
        self.scan_for_body_readers();

        let usage = &self.typechecked_use;

        if usage.get() & TYPECHECKED_BODIES != 0 {
            return true;
        }

        if usage
            .tables
            .borrow()
            .iter()
            .any(|table| table.bits.load(Relaxed) & TYPECHECKED_BODIES != 0)
        {
            usage.set(usage.get() | TYPECHECKED_BODIES);
            return true;
        }

        false
    }

    /// Whether compile-time code of the build may see the types of checked expressions: some
    /// source names `Message_Typechecked` or `compiler_get_nodes` (`CODE_NODES_NAMED`). Bits only
    /// turn on, as sources are added.
    pub fn may_export_typed_code(&self) -> bool {
        self.typechecked_use.get() & (TYPECHECKED_NAMED | CODE_NODES_NAMED) != 0
    }

    /// What the sources of the build's other maps say about reading this map's TYPECHECKED
    /// messages: `TYPECHECKED_NAMED` when one names the message, `TYPECHECKED_BODIES` when one
    /// can read a procedure body. This map's own files do not count: its workspace is the one
    /// intercepted, and code in it cannot take that workspace's messages (a library the program
    /// imports may name the message without ever being run by the metaprogram).
    pub fn typechecked_use_outside(&self) -> u8 {
        self.scan_for_body_readers();

        self.typechecked_use
            .tables
            .borrow()
            .iter()
            .filter(|table| !Arc::ptr_eq(table, &self.table))
            .fold(0, |bits, table| bits | table.bits.load(Relaxed))
    }

    /// Look at the files added since the last call, in every map of the build, and mark the
    /// tables that hold a reader of procedure bodies.
    fn scan_for_body_readers(&self) {
        let usage = &self.typechecked_use;

        usage.register(&self.table);

        for table in usage.tables.borrow().iter() {
            let upto = table.len();

            for id in table.scanned.load(Relaxed)..upto {
                // By `Arc`: another map's `replace_file` may drop the table's own.
                let Some(file) = table.get_shared(FileId(id as u32)) else {
                    continue;
                };
                let own = crate::paths::to_slash(&file.path.to_string());

                if ["Compiler/contract-records.jai", "Compiler/workspace.jai"]
                    .iter()
                    .any(|name| own.ends_with(name))
                {
                    continue;
                }

                if can_read_procedure_bodies(&file.text) {
                    table.bits.fetch_or(TYPECHECKED_BODIES, Relaxed);
                }
            }

            table.scanned.store(upto, Relaxed);
        }
    }

    /// Report this map's sources to `usage` (the build's) from now on.
    pub fn share_typechecked_use(&mut self, usage: TypecheckedUse) {
        usage.set(usage.get() | self.typechecked_use.get());
        usage.register(&self.table);
        self.typechecked_use = usage;
    }

    /// Adds a source and returns its id.
    pub fn add(&mut self, path: impl Into<SourcePath>, text: Arc<str>) -> FileId {
        let path = path.into();

        note_typechecked_name(&self.typechecked_use, &self.table, &path, &text);
        self.table.push(SourceFile::new(path, text))
    }

    /// Adds a source that is already built and returns its id.
    pub fn add_file(&mut self, file: SourceFile) -> FileId {
        note_typechecked_name(&self.typechecked_use, &self.table, &file.path, &file.text);
        self.table.push(file)
    }

    /// A map over the same files: what either adds, both see, under the same ids.
    #[must_use]
    pub fn share(&self) -> Self {
        Self {
            table: self.table.clone(),
            typechecked_use: self.typechecked_use.clone(),
        }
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
