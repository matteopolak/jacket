//! Which compile-time code read which notes (note readers (`crates/jaic/src/ide/note_readers.rs`)).
//!
//! While `Compiler::ed` records, every compile-time run watches the text of the `Code_Note`s
//! handed to it (`interp::note_watch`). After the run the reads become `NoteReader`s: the
//! note's place, and the reading code's location in the first of its callers that is in a
//! recorded file (so a read inside a library helper lands on the user's call). A note and the
//! code that read it are usually in different workspace compilers, so `share_note_reads`
//! gives every compiler of a check the readers all of them found.
//!
//! Editor compiles, and `jaic` compiles that run the `unused_note` rule, record which compile-time code read each note (`@Traced`, `foo :: () @PrintLike`). `jailsp` answers go to definition on a note with those places. `jailint`'s `unused_note` rule reports notes nothing read.
//!
//! ## Recording and reporting reads
//!
//! 1. **Watch.** While `Compiler::ed` records, `call_thunk` turns on the interpreter's note watch (`interp/note_watch.rs`). It stays `None` in a batch compile.
//! 2. **Register.** Each note's text bytes are registered with the note's place: its file as `program_path` spells it, and the line and byte column where it starts and ends. Every note's text has its own allocation, so each byte range belongs to one note. Two paths hand out notes:
//!    - the record builder (`record_build.rs`) registers a `Code_Note`'s text when it gives a metaprogram the record;
//!    - type info (`Type_Info_Struct.notes`, and `Type_Info_Struct_Member.notes` of fields and constants): in editor compiles and in compiles whose rules report unread notes (`has_note_marks`) `set_notes_view` puts each note's text in a global of its own (`Out::note_global`, listed in `Program::note_globals`), and `Interp::global_addr` registers it when it makes the global.
//! 3. **Read.** An access that touches registered bytes is a read:
//!    - a load in the dispatch loop that watches blocks (`run_ops::<true>`; a watch switches the run to it), or in the IR fallback;
//!    - a copy (`Copy`, `MemCopy`, the `memcpy` intrinsic);
//!    - a `memcmp` that found the bytes equal.
//!
//!    The read keeps the interpreter's location and its callers' locations.
//! 4. **Record.** After each run, and whenever the running unit changes (`Compiler::ide_enter` and `ide_leave`), `Compiler::ide_note_reads` turns reads into `NoteReader`s in `IdeFacts::note_readers`, under the unit that was running when the code read them. Code that is still going when a nested unit is checked (a generator waiting for the check of a procedure it calls) has what it read so far recorded before the nested unit starts. The site is the innermost location in a recorded file, so a read inside a library helper lands on the user's call.
//! 5. **Share.** The note is usually in a workspace compiler and the reading code in the one running the metaprogram. After a check, `jaic::ide::share_note_reads` gives every compiler of that check all the readers. `jailsp` calls it in `semantic/compile.rs` and `jailint` in `driver/lint_root.rs`. A file several programs load is linted by one of them, so each `jailint` root also returns the notes it saw read (`RootResult::read_notes`), and the driver drops `unused_note` findings that any root read.
//! 6. **Ask.** `ide_note_readers_at(file, offset)` lists the readers of the note at a position (`Analysis::definition` adds them). `ide_note_readers_in(file)` lists the note spans read in a file (the lint uses it).
//!
//! ```jai,ignore
//! for note: header.notes {
//!     if note.text == "Traced" ...                        // reads @Traced only
//!     if note.text.count == 5 && note.text[0] == #char "S" ... // reads 5-byte notes starting with S
//! }
//! ```
//! A reader names its note by file, line and column. When the language server rebases a file onto its current text (`ide_rebase_file`), each reader's note moves with the text, so a note that only changed line is still found by go to definition.
//!
//! ## Precision
//!
//! Reads are per note, not per `notes` array. Walking an array and loading `note.text` (the string view) reads no note. Only the text bytes count, so the usual `==` test reads only the notes it matches. `==` compares lengths before calling `memcmp`, and a `memcmp` that finds a difference is not a read. A prefix test (`begins_with`) or parsing `@Tag(args)` byte by byte reads the notes it looks at.
//!
//! Not seen:
//!
//! - Bytes read by foreign code, such as a C `strcmp` in the sandbox.
//! - Notes on code given to the program as a string (`add_build_string`). Such a note has no file.
//!
//! ## Changing note readers
//!
//! - New ways for compile-time code to reach notes must give each note its own bytes and register them with a `NotePlace` while `Interp::note_watch` is on. Other batch compiles keep sharing equal note strings in type info; only a compile that watches notes pays for one global per note.
//! - A new memory-reading op in `interp/code` needs a `watch!` in `run_ops`, or the reads it does go unseen.
//! - The lint skips the compiler's own notes (`jaic::sema::COMPILER_NOTES`), jailint's declaration notes (`jailint::LINT_NOTES`, kept equal to the documented tables by a test) and the notes other tools read (`jailint::TOOL_NOTES`: `jacket test`'s and `@native`). Add a note to the first when the compiler starts reading it, to the tables when a rule does, and to `TOOL_NOTES` when `jacket test` (`test/options.rs`) or another tool does; a jacket test checks the runner knows every name in it.
//!
//! ## Enabling the lint
//!
//! None. Recording is on whenever editor facts are (`IdeFacts`). The `unused_note` rule is in the `restriction` group, so it is off unless enabled:
//!
//! ```toml
//! [lint.rules]
//! unused_note = "warn"
//! ```
//! ## Related code and limits
//!
//! - `record_build.rs` (the only path that gives metaprograms `Code_Note`s), `sema/typeinfo/views.rs`, `interp/globals.rs`, `interp/code/run.rs`, `interp/intrinsics.rs`, `interp/ir_fallback.rs`.
//! - IDE facts, language server.
//! - Readers kept per analysis: 16384 (`MAX_READERS`).
use std::sync::Arc;

use crate::fxhash::HashSet;
use crate::ide::{Owner, Recorder};
use crate::interp::note_watch::{NotePlace, NoteRead};
use crate::sema::Compiler;
use crate::source::{FileId, Span};

/// Compile-time code that read a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteReader {
    pub note: NotePlace,
    /// The reading code's file (as its compiler shows the path), that file's text, and the
    /// byte offset it is at.
    pub path: String,
    pub text: Arc<str>,
    pub offset: u32,
}

impl NoteReader {
    /// What tells two readers apart (the text goes with the path).
    pub(crate) fn key(&self) -> (NotePlace, String, u32) {
        (self.note.clone(), self.path.clone(), self.offset)
    }
}

/// Readers kept per analysis: a metaprogram that walks every note of a big program stays
/// bounded.
const MAX_READERS: usize = 16384;

impl Compiler {
    /// Turn on the note watch of this compiler's interpreter when it records for an editor.
    pub(crate) fn ide_watch_notes(&mut self) {
        if self.ed.is_live() || self.has_note_marks() {
            self.ct.interp.watch_notes();
        }
    }

    /// Makes `owner` the running unit (`Recorder::enter`). What compile-time code read so far
    /// belongs to the unit that was running: code that has not finished (the generator of an
    /// `#insert`) may be waiting for this unit to be checked, and would otherwise have its
    /// reads recorded by whichever run ends first.
    pub(crate) fn ide_enter(&mut self, owner: Owner) -> Owner {
        self.ide_note_reads();
        self.ed.enter(owner)
    }

    /// Leaves the unit `ide_enter` made the running one, in favor of `previous`.
    pub(crate) fn ide_leave(&mut self, previous: Owner) {
        self.ide_note_reads();
        self.ed.leave(previous);
    }

    /// Record the reads the interpreter saw since the last call.
    pub(crate) fn ide_note_reads(&mut self) {
        let Some(watch) = self.ct.interp.note_watch.as_mut() else {
            return;
        };
        let reads = watch.take();

        self.marks_note_reads(&reads);

        for read in reads {
            if let Some(reader) = self.note_reader(&read)
                && let Some(ide) = self.ed.facts_mut()
                && ide.note_reader_notes.len() < MAX_READERS
                && !ide
                    .note_reader_notes
                    .of(ide.owner)
                    .any(|r| r.key() == reader.key())
            {
                ide.note_reader_notes.push(ide.owner, reader);
            }
        }
    }

    /// Where `read` happened: the innermost location in a recorded file, else the innermost.
    fn note_reader(&mut self, read: &NoteRead) -> Option<NoteReader> {
        let files = self.src.sources.len();
        let mut site = None;

        for &loc in read.stack.iter().filter(|l| (l.0 as usize) < files) {
            site.get_or_insert(loc);

            if self.ide_wants(FileId(loc.0)) {
                site = Some(loc);
                break;
            }
        }

        let (file, line, col) = site?;
        let source = self.src.sources.get(FileId(file));

        Some(NoteReader {
            note: read.note.clone(),
            path: source.path.to_string(),
            text: source.text.clone(),
            offset: source.offset_of(line, col),
        })
    }

    /// The readers of notes written in `file`, with where each note is.
    pub fn ide_note_readers_in(&self, file: FileId) -> Vec<(Span, &NoteReader)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let source = self.src.sources.get(file);

        if source.path.as_file().is_none() {
            return Vec::new();
        }

        let path = crate::paths::program_path(&source.path.to_string());

        ide.note_readers()
            .filter(|r| *r.note.path == *path)
            .map(|r| {
                let span = Span {
                    file,
                    start: source.offset_of(r.note.start.0, r.note.start.1),
                    end: source.offset_of(r.note.end.0, r.note.end.1),
                };
                (span, r)
            })
            .collect()
    }

    /// The compile-time code that read the note at `offset` of `file`.
    pub fn ide_note_readers_at(&self, file: FileId, offset: u32) -> Vec<NoteReader> {
        self.ide_note_readers_in(file)
            .into_iter()
            .filter(|(span, _)| span.start <= offset && offset < span.end)
            .map(|(_, r)| r.clone())
            .collect()
    }
}

/// Give each of `compilers` (those of one check: the root and the workspaces its metaprogram
/// made) the note readers all of them recorded.
pub fn share_note_reads(compilers: &mut [&mut Compiler]) {
    let mut keys = HashSet::default();
    let mut all: Vec<NoteReader> = Vec::new();

    for c in compilers.iter() {
        if let Some(ide) = c.ed.facts() {
            for reader in ide.note_readers() {
                if keys.insert(reader.key()) {
                    all.push(reader.clone());
                }
            }
        }
    }

    for c in compilers.iter_mut() {
        if let Some(ide) = c.ed.facts_mut() {
            let known: HashSet<_> = ide.note_readers().map(NoteReader::key).collect();

            for reader in &all {
                if !known.contains(&reader.key()) {
                    ide.note_reader_notes.push(Owner::Top, reader.clone());
                }
            }
        }
    }
}
