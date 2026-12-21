//! Moving the spans of one edited file to the file's text now.
//!
//! `Compiler::ide_replace_body` leaves every span of a file at the offset it had in the text the
//! compile read, and puts each new body in a segment of its own. A reader that only places spans
//! through a map of those edits can use the compile as it is. Every other reader needs the file
//! as a fresh compile of its text leaves it: `ide_rebase_file` rewrites its spans once, through a
//! map from the old offsets to the new ones, so each reader works unchanged afterwards.
//!
//! What is rewritten: the file's syntax tree (in place, through `ast::relocate::Relocator`; the
//! tree is this compile's own, see `IdeFacts::trees`), every syntax node and owned copy of one the
//! compiler holds, the spans of procedures, entities, scopes, types and warnings, and every fact
//! family (`IdeFacts::rebase`, beside `IdeFacts::retract`). A family or table left out keeps old
//! offsets: `ide_facts_golden::rebasing_matches_a_fresh_compile` compares the digest, which shows
//! spans as offsets, with a fresh compile's, and a span of a replaced body left behind names a
//! segment whose text is gone.
//!
//! Every request of an editor session should answer within 5 ms, whatever the size of the program, without each request being made fast on its own. This note is the design that gets there and the order it is built in. `tools/bench/lsp_editor.py` checks each step.
//!
//! ## Why requests waited
//!
//! Typing in a procedure body of a file of about 4,500 lines, in the generated programs of `tools/bench/lsp_editor.py` (25,000 lines in 6 files, 150,000 in 36), cost one keystroke:
//!
//! | Work of one keystroke | Grows with |
//! |---|---|
//! | Parse of the document (`Syntax::new`, outline, exports) | file |
//! | Moving the compile's spans to the new text (`settle`: the syntax's spans, then the facts') | program |
//! | Lints run again on a worker | program |
//!
//! A request that needed the compile in the text's own positions (semantic tokens, code actions) was parked until the spans had moved; code actions also waited for the lints. Inlay hints, which placed their spans themselves, waited only for the parse.
//!
//! Moving spans costs what the program costs because a span is a byte offset into its whole file: an edit moves every span after it, in every table that holds one.
//!
//! ## The design
//!
//! **The compile keeps its own positions.** A compile's spans are offsets into the text it read. After an edit inside one body, the body is checked again in a source of its own (`Compiler::ide_replace_body`), and the file's edit map (`DocMap`) says where each part of the compile is in the text now. Nothing in the compile moves.
//!
//! 1. **One conversion.** Every request reads a compile through its placement (`semantic::Placement`): the cursor becomes a part of the compile (the file or a replaced body) and an offset in it, and every span it answers with goes back to the text through the same map. After 64 replaced bodies, an edit outside a body or an edit in a second file, the program is checked again on a worker. Moving the compile's spans to the text (`settle`, `Compiler::ide_rebase_file`) is left only in the lint job, since the lints read a file's tree and text whole, until step 3.
//! 2. **Facts by owner.** The facts a compile records are kept in runs by owner (a body, or the file level) and file (`ide::owned::OwnedLog`), with where each run lies. A request reads the runs that touch the lines it asks about; an edit takes back one body's runs and records them again.
//! 3. **Lints by body.** A body's lints are kept with the body: an edit runs the edited body's lints again, not the program's, on the body's own segment. Code actions answer with the lints there are. Moving spans goes.
//! 4. **Requests never wait.** Every request answers from the newest compile and parse it has. Work for newer text runs on the workers, and the client is asked to fetch hints, tokens, lenses and diagnostics again when it lands.
//! 5. **Parses by item.** The syntax tree of a document (`jaic::parser::Tree`) is a list of its top-level items. An item is one statement of the top level, with the declarations its expressions hoist before it, or the damaged text one recovery skips. Each item is its own `Arc`, and the spans inside it are relative to where it starts, in a file id no real file has (`ITEM_FILE`). Every position read from an item goes through its `Frame` (`Item::frame().span(span)`), which adds the start; the trees that other code reads whole (`parse_file_ide`, the compile) keep spans of the text, and `Frame::WHOLE` leaves those as they are. After an edit, `Syntax::edited` lexes the touched lines again and builds the new list by walking the old one: an item is kept (the same `Arc`, a new start) when it was read without recovering from an error and neither its tokens nor the tokens it looked at past its end are among the ones the edit replaced, and every other item is read again from the new tokens. An item that starts at the first replaced token is read again too, as a read may look at the token before it. The result is the tree of a parse of the whole text: `incremental_fuzz` (through `verify_relexing`) and the tests of `parser::items_tests` and `lexer::relex_tests` compare every edited tree with a whole one on random edits, including edits that open a comment, a string or a brace, join items, and change `#if`, `#insert`, `#load` and here-strings. A tree is read whole when the lines cannot be lexed alone or a literal is scanned again. The outline, the exports and the symbols read the items through their frames, so an edit costs the items it touches and the old list is not freed with it: whoever still holds the old tree (the outline, a request) keeps it. The readers that need statements in the document's positions (call hierarchy, selection ranges, refactorings) read only the items at the cursor or selection again from the tokens (`Syntax::items_file`); a tree whose literal was scanned again is read whole instead. `jaic::parser::items_read` counts the items a thread has read, which `tests/item_reads.rs` uses to check that a request after an edit reads a few items however long the file is.
//!
//! 6. **Dependencies by declaration.** An edit that adds, removes or replaces top-level declarations, and lies outside any body, is made in the kept compile (`Compiler::ide_replace_declarations`, `Cache::replace_declaration`). While a body is checked, each name it looks up is recorded with the scope it looked from (`IdeFacts::lookups`, by owner). An edit finds the entities, signatures and struct layouts that read the names it touches, makes each of those again from its own declaration, and checks again the bodies that looked the names up, through the same path as a body edit. The rest of what an edit costs is the work around the compile, kept small the same way: the help of an error (similar names, the imports that declare a name) is kept for each error and warning and made again only for one an edit touched or one whose word is near a name the edit declared or took away (`Analysis::forget_suggestions`); the settings files above a folder are read again only after a settings file may have changed (`Index::config_changed`); the closed files no program reaches are read again only when something reported them changed; the programs of the workspace are found again only when an edit touches a line that names a directive, a build call, `main` or a test (`auto_import::shape_kept`), not for a procedure pasted; and the bodies that failed are indexed by the words of their text (`FailedIndex`), kept up to date as bodies are checked again, so the names an edit touches find them without reading every text. A declaration pasted between two others replaces only the new text: the declarations at the ends of the edited block whose text did not change stay in the compile, and so does what was checked against them. A declaration taken out is dropped, and the bodies that named it are checked again and report what is missing; a paste taken out again (an undo) leaves the compile as it was. A pasted procedure costs what its own body and the bodies that call its name cost: on `focus-editor--focus` (`src/buffer.jai`, 2,265 lines) opening the program costs about 12.2 G instructions, a check of the whole program again about 0.58 G, and pasting a procedure into the file (built from `first.jai`), or taking it out again, about 0.04 G. On a generated program of 25,000 lines in one file (`large-25k`, `tools/bench/main.py lsp`), taking out a procedure that a few bodies call costs about 4.0 G instructions in place against 6.6 G for a check of the whole program again, and changing a procedure that a body with a bad signature names costs 3.9 G against 6.5 G; both sit on the 3.6 G a pasted procedure costs there, which is the work around the compile (lints, tokens, hints). A polymorphic instance or a library procedure (one whose body is checked only for those that use it) that the edit leaves with no use is taken back: its facts and errors go, an instance is dropped (and its procedure sketched when it has no instance left), and a library procedure goes back to having no target and no body to check, as in a program that never reached it. Taking the last call of a polymorphic instance out of a body and typing it back (probe `did_change_drops_use`, on `large-25k`) costs 2.3 G instructions an edit in place against 4.1 G when the first of the two edits checked the program again. Declaring the type that a procedure with an unresolved signature names in its header (probe `did_change_unresolved`, on `large-25k`) costs 3.8 G instructions in place against 7.2 G for the check of the whole program again that it needed. Edits that alternate between two open files (a procedure pasted into each and both taken out, probe `did_change_two_files` on `large-25k-split`: 25,000 lines in a main file and two loaded files) cost 1.3 G instructions an edit, in place; when the compile kept the edits of one file only, every edit after the first checked the program again and an edit cost 2.0 G on average (`tools/bench/main.py lsp` probes `did_change_paste`, `did_change_delete`, `did_change_two_files` and `did_change_large` report instructions on macOS).
//!
//!    When the edit cannot be made in place, the program is checked again. That is the defined path for these edits, and `jai/stats` says why: `declarations` counts the declarations replaced, and `declarationFallbacks` counts the checks again by reason (`DeclarationFallback`; tests read `Session::compile_work().fallbacks`). The reasons:
//!
//!    | Reason | The edit |
//!    |---|---|
//!    | `placement` | is not one change in one open file the compile still has (several files differ, the file is the metaprogram's own, a metaprogram that loaded the file may have built the program from it, or too many parts replaced in the file since the last check; an edit to a file the program did not read (its import is gone now) leaves the compile as it is, unless compile-time code ran; each file keeps the map of its own replaced parts, so edits that alternate between two files stay in place) |
//!    | `noDeclarations`, `besideDeclarations` | reaches no declaration: white space, a comment, text between declarations that takes nothing out |
//!    | `failedBodies` | a procedure of a file the editor checks whole has a signature that did not resolve, its header names one the edit changes, and the declaration that made it is not written in a file of the compile (one whose declaration is, is made again in place with what read the name). A body that failed partway is not a reason: the names it would have looked up after the failure are not recorded, so the edit checks it again when its text names one the edit changes |
//!    | `notADeclaration`, `syntax` | holds an `#import`, `#if`, `#load` or other statement, a syntax error, or nothing where nothing was |
//!    | `runsCode`, `needsCompileTime`, `ranAtCompileTime`, `dependentRanAtCompileTime`, `compileTimeCodeFailed` | runs or inserts code, or compile-time code ran a procedure the edit changes or checks again, or compile-time code failed in the kept compile: what it did came from the old text |
//!    | `type` | makes or drops a polymorphic struct, turns a type into something else or the reverse, adds or removes a polymorphic procedure without one replacing it, or a struct holds a type declared in a body |
//!    | `macro` | takes away a macro, whose expansions hold spans of its text |
//!    | `readByDirective` | makes again a name that a check made once as the program loaded read: a static `#if`, an `#import`'s arguments, a `using`, a top-level `#run` or `#assert`, or the type of an `#add_context` member |
//!    | `duplicate` | declares a name another declaration keeps: which of the two an error calls the first depends on the order of the text |
//!    | `readByMetaprogram` | takes away or makes a declaration of a kind the build program reads from the messages of the program it built (`Message_Typechecked`: its `declarations`, `structs`, procedure headers or bodies); pasting a procedure into a built program is made in place when it reads none |
//!    | `entryPoint` | makes `main` come, go, change its signature or be something other than a procedure |
//!    | `operator` | adds or removes an operator overload, which is looked up by operand types, not by name |
//!    | `unresolved` | declares a procedure whose signature does not resolve |
//!    | `sharedTree`, `notRecorded`, `noSuchDeclaration` | is made in a compile that cannot take it |
//!
//!    `tests/lsp/` fixtures and `incremental_fuzz --declarations` apply random additions, removals and replacements of declarations (copies under new names, renames, header type changes, one declaration written over another) and compare the server with a fresh one after each; `incremental_fresh::declaration_edits_agree_with_a_fresh_server` runs a fixed set.
//!
//! The rest of the planned work fits the same units. Bodies on demand check a body when a request first needs it. The shared module base shares the parses and checks of modules that several programs read.
//!
//! A program a metaprogram built (a project's `first.jai` or `build.jai`) is edited the same way, as long as the metaprogram itself did not load the edited file. Declarations are edited there when the metaprogram reads none of that kind from its messages (`Compiler::ide_declarations_read_by_metaprogram`).
//!
//! **Lexing an edit.** The parse thread keeps the lexing and the tree of the text it parsed last. For an edit, `Syntax::edited` lexes again only the lines the edit touches (widened to whole tokens and comments) and moves the tokens and comments after them by the change in length, so the cost follows the edit instead of the file. A text with lexical errors, or one whose edit makes a parse rescan a literal, is lexed and parsed whole. `incremental_fuzz` checks every such lexing and tree against those of the whole text (`verify_relexing`), and `relex_tests` and `items_tests` do the same on random edits of fixed texts.
//!
//! **What still costs more than one body.** References, rename and workspace symbols cost what their matches cost. A signature edit costs what the bodies that use it cost. The cases of the table above check the program again. An edit inside code that generates code (`#run`, `#insert`, macros) checks again what it generated. Opening a program checks all of it once.
//!
//! **Rejected:**
//!
//! - Spans relative to their item in the compile's tree. Every place the compiler reads a span's text or line, or compares files, would change (about 200 files, debug info included), and the editor layer would still convert each span to the document, since a cursor is a document offset. Only the editor's syntax tree is read this way.
//! - Keeping spans absolute and moving one file's facts in place after an edit: cheaper than today but still work for every fact of a 5,000-line file on each keystroke, which the budget does not allow.
//! - A general query framework (salsa-style). The type checker is a worklist with polymorph instantiation and compile-time execution, not pure queries; making it one is a rewrite.
//!
//! ## Order
//!
//! | Step | Changes | Removes |
//! |---|---|---|
//! | One conversion | the server's semantic queries | requests parked while spans move |
//! | Lints by body | the server's lint cache, `jailint`'s entry by body | lints of the whole program per edit, `settle`, `rebase.rs` |
//! | Requests never wait | the server | parked requests |
//! | Parses by item | `jaic-syntax` (`Syntax`), the server's document parse | the parse wait |
//! | Dependencies by declaration | `jaic` (sema), the server's cache | whole-program checks after a pasted or replaced declaration |
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::ast;
use crate::ast::relocate::{Relocator, SpanMap};
use crate::diagnostics::Diagnostic;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::Compiler;
use crate::sema::scope::{EntityKind, UsingEntry};
use crate::sema::value::ProcId;
use crate::sema::{ProcTypeParams, procs::Signature};
use crate::source::{FileId, Span};

pub(crate) mod runs;

/// Why a file's spans could not be moved; the caller checks the program again instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebaseRefused {
    /// The compile records no editor facts, or did not keep the file's tree (it is not an open
    /// document, or another compile shares the tree).
    NoTree,
    /// Some span has no place in the text now (a debug build asserts there is none).
    Lost,
}

/// Where each span of the edited file and its segments is in the text now.
pub(crate) struct Rebase<'a> {
    /// The edited file.
    file: FileId,
    /// It and the segments of its replaced bodies.
    of: HashSet<FileId>,
    /// The offset in the text now of an offset of one of `of`, `None` when the text there was
    /// replaced since.
    to_doc: &'a dyn Fn(FileId, u32) -> Option<u32>,
    /// The old texts of `of`, to recognize a fact that keeps a text with an offset into it.
    texts: Vec<(Arc<str>, FileId)>,
    /// The text now.
    pub(crate) text: Arc<str>,
    /// How the program spells the edited file's path (`paths::program_path`), which is how a note
    /// names the file it is in.
    path: Arc<str>,
    /// The line tables of the old text and of the text now, for moving the place of a note.
    note_lines: Option<(crate::source::LineIndex, crate::source::LineIndex)>,
    /// Spans of `of` with no place in the text now: what a replaced body held that nothing took
    /// back. A debug build asserts there are none.
    pub(crate) lost: usize,
    /// The first of them, for the assertion's message.
    first_lost: Option<Span>,
    /// Whether the spans being moved may be a replaced body's left unreachable in a table: the
    /// compiler keeps the entities, scopes and types a body made after the body is replaced.
    /// Such a span in replaced text becomes `Span::NONE` instead of counting as lost, so it
    /// claims no place in the text now. The syntax tree, the procedures and the facts are
    /// moved with this off.
    stale: Rc<Cell<bool>>,
    /// Set when a stale span became `Span::NONE`, for a table to drop what it was the key of.
    dropped: bool,
    /// Walk everything and change nothing, only counting in `changed`: what a debug build
    /// compares a rebase that reads only the items of the file with.
    probe: bool,
    /// How many spans moved, or would have.
    changed: usize,
}

impl Rebase<'_> {
    /// The edited file.
    pub(crate) fn file(&self) -> FileId {
        self.file
    }

    /// Whether `file` is the edited file or one of its segments.
    pub(crate) fn is_of(&self, file: FileId) -> bool {
        self.of.contains(&file)
    }

    /// Whether the items of `file` (`None`: of no one file) are read: those of the edited file
    /// and its segments, or every one in a probe.
    pub(crate) fn takes(&self, file: Option<FileId>) -> bool {
        self.probe || file.is_some_and(|file| self.of.contains(&file))
    }

    /// Whether this walk only counts (see `probe`).
    pub(crate) fn probing(&self) -> bool {
        self.probe
    }

    /// Move `span` to the text now; other files' spans stay. See `stale` for a span in text
    /// replaced since.
    pub(crate) fn span(&mut self, span: &mut Span) {
        if !self.of.contains(&span.file) {
            return;
        }

        let new = match (
            (self.to_doc)(span.file, span.start),
            (self.to_doc)(span.file, span.end),
        ) {
            (Some(start), Some(end)) => Span {
                file: self.file,
                start,
                end,
            },
            _ if self.stale.get() => Span::NONE,
            _ => {
                if !self.probe {
                    self.lost += 1;
                    self.first_lost.get_or_insert(*span);
                }

                return;
            }
        };

        if new == *span {
            return;
        }

        self.changed += 1;

        if !self.probe {
            self.dropped |= new == Span::NONE;
            *span = new;
        }
    }

    /// The file a fact that keeps a text with an offset into it (a note reader) is about.
    pub(crate) fn text_file(&self, text: &Arc<str>) -> Option<FileId> {
        self.texts
            .iter()
            .find(|(t, _)| Arc::ptr_eq(t, text))
            .map(|(_, f)| *f)
    }

    /// Move the place of a note written in the edited file (line and column, which name a
    /// position in the text the compile read) to where the text now has it.
    pub(crate) fn note_place(&mut self, place: &mut crate::interp::note_watch::NotePlace) {
        if self.probe || *place.path != *self.path {
            return;
        }

        let Some((old, _)) = self.texts.iter().find(|(_, id)| *id == self.file) else {
            return;
        };
        let old = old.clone();
        let (before, after) = self.note_lines.get_or_insert_with(|| {
            (
                crate::source::LineIndex::new(&old),
                crate::source::LineIndex::new(&self.text),
            )
        });
        let file = self.file;
        let to_doc = self.to_doc;
        let moved = |(line, col): (u32, u32)| {
            let index = (line.max(1) as usize - 1).min(before.line_count() - 1);
            let start = before.line_range(index).map_or(0, |r| r.0);
            let at = (start + col.max(1) as usize - 1).min(old.len());
            let now = to_doc(file, at as u32)? as usize;
            let (line, col) = after.line_byte_col(now.min(self.text.len()));

            Some((line as u32, col as u32))
        };

        if let (Some(start), Some(end)) = (moved(place.start), moved(place.end)) {
            place.start = start;
            place.end = end;
        }
    }

    /// The offset in the text now of `offset` of `file`, one of `of`.
    pub(crate) fn offset(&mut self, file: FileId, offset: u32) -> u32 {
        (self.to_doc)(file, offset).unwrap_or_else(|| {
            self.lost += 1;
            offset
        })
    }
}

/// A rebase as the relocator's map; procedure literals the tree still holds for replaced
/// bodies become the procedures' current ones.
struct TreeMap<'r, 'a> {
    rebase: &'r mut Rebase<'a>,
    /// The current literal of each replaced procedure, by its header (shared with the old one).
    current: HashMap<*const ast::ProcHeader, Arc<ast::ProcLit>>,
}

impl SpanMap for TreeMap<'_, '_> {
    fn span(&mut self, span: &mut Span) {
        self.rebase.span(span);
    }

    fn proc_lit(&mut self, lit: &mut Arc<ast::ProcLit>) {
        if let Some(now) = self.current.get(&Arc::as_ptr(&lit.header))
            && !Arc::ptr_eq(now, lit)
        {
            *lit = now.clone();
        }
    }
}

/// Something holding spans that a rebase rewrites.
pub(crate) trait Respan {
    fn respan(&mut self, r: &mut Rebase<'_>);
}

macro_rules! no_spans {
    ($($t:ty),* $(,)?) => {
        $(impl Respan for $t {
            fn respan(&mut self, _: &mut Rebase<'_>) {}
        })*
    };
}

no_spans!(
    (),
    bool,
    u32,
    u64,
    usize,
    String,
    crate::types::TypeId,
    crate::types::StructId,
    crate::sema::scope::EntityId,
    crate::sema::scope::ScopeId,
    crate::sema::value::ProcId,
    crate::intern::Sym,
    super::owned::Owner,
    super::facts::IdeExprFact,
    super::facts::IdeCast,
    super::facts::IdeOperatorHome,
    super::facts::IdeFieldSite,
    super::facts::IdeReceiver,
    super::facts::LoopHint,
    super::meta::IdeExpansionKind,
    super::values::AInfo,
    &'static str,
);

impl Respan for super::facts::ReceiverSet {
    fn respan(&mut self, _: &mut Rebase<'_>) {
    }
}

impl Respan for Span {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(self);
    }
}

impl<T: Respan> Respan for Option<T> {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        if let Some(t) = self {
            t.respan(r);
        }
    }
}

impl<T: Respan> Respan for Vec<T> {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        for t in self {
            t.respan(r);
        }
    }
}

impl<A: Respan, B: Respan> Respan for (A, B) {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.0.respan(r);
        self.1.respan(r);
    }
}

impl<A: Respan, B: Respan, C: Respan> Respan for (A, B, C) {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.0.respan(r);
        self.1.respan(r);
        self.2.respan(r);
    }
}

impl Respan for Diagnostic {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.spans_mut(&mut |span| r.span(span));
    }
}

impl Respan for super::facts::IdeRef {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::meta::IdeCall {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);

        for arg in &mut self.args {
            r.span(&mut arg.span);
        }
    }
}

impl Respan for super::meta::IdeExpansion {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::meta::IdeInterpolation {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.string);
    }
}

impl Respan for super::polymorphs::IdePolymorph {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::note_readers::NoteReader {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.note_place(&mut self.note);

        if let Some(file) = r.text_file(&self.text)
            && !r.probing()
        {
            self.offset = r.offset(file, self.offset);
            self.text = r.text.clone();
        }
    }
}

impl super::lifetimes::LifetimeBody {
    /// Every span the events and source ranges hold.
    fn spans_mut(&mut self, f: &mut dyn FnMut(&mut Span)) {
        use super::lifetimes::LifetimeEvent as E;

        for block in &mut self.blocks {
            for event in &mut block.events {
                match event {
                    E::Expression {
                        span, ..
                    }
                    | E::Parameter {
                        span, ..
                    }
                    | E::Use {
                        span, ..
                    }
                    | E::Address {
                        span, ..
                    }
                    | E::Initialize {
                        span, ..
                    }
                    | E::Store {
                        span, ..
                    }
                    | E::Load {
                        span, ..
                    }
                    | E::Borrow {
                        span, ..
                    }
                    | E::Offset {
                        span, ..
                    }
                    | E::View {
                        span, ..
                    }
                    | E::Iteration {
                        span, ..
                    }
                    | E::ReadMemory {
                        span, ..
                    }
                    | E::Return {
                        span, ..
                    }
                    | E::Local {
                        span, ..
                    }
                    | E::ScopeEnd {
                        span, ..
                    }
                    | E::BoxAny {
                        span, ..
                    }
                    | E::StatementEnd {
                        span, ..
                    }
                    | E::Procedure {
                        span, ..
                    }
                    | E::Branch {
                        span, ..
                    }
                    | E::Grow {
                        span, ..
                    }
                    | E::StaticChoice {
                        span, ..
                    }
                    | E::Field {
                        span, ..
                    } => f(span),
                    E::Call {
                        span,
                        args,
                        ..
                    }
                    | E::IndirectCall {
                        span,
                        args,
                        ..
                    } => {
                        f(span);

                        for arg in args {
                            f(&mut arg.span);
                        }
                    }
                    E::Expansion {
                        site,
                        output,
                        ..
                    } => {
                        f(site);
                        output.iter_mut().for_each(&mut *f);
                    }
                    E::Cleanup {
                        exit,
                        deferred,
                    } => {
                        f(exit);

                        if let Some(deferred) = deferred {
                            f(deferred);
                        }
                    }
                    _ => {}
                }
            }
        }

        for range in &mut self.source_ranges {
            f(&mut range.site);
        }
    }

    /// The files whose spans it holds, its syntax's and those of the declarations its calls
    /// name included: what a rebase of another file need not read it for.
    pub(crate) fn held_files(&mut self) -> Box<[FileId]> {
        use super::lifetimes::LifetimeEvent as E;

        let mut files = vec![self.syntax.header.span.file];

        for event in self.blocks.iter().flat_map(|b| &b.events) {
            if let E::CallContract {
                declaration, ..
            } = event
            {
                files.push(declaration.span.file);
            }
        }

        self.spans_mut(&mut |span| files.push(span.file));
        files.sort_unstable();
        files.dedup();
        files.into()
    }
}

impl Respan for super::lifetimes::LifetimeBody {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.spans_mut(&mut |span| r.span(span));

        if !r.probing() && self.files.iter().any(|&f| r.is_of(f)) {
            let mut files: Vec<FileId> = self
                .files
                .iter()
                .copied()
                .filter(|&f| !r.is_of(f))
                .collect();

            files.push(r.file());
            files.sort_unstable();
            self.files = files.into();
        }
    }
}

impl Compiler {
    /// Move every span of `file` and of the segments its replaced bodies live in (see
    /// `ide_replace_body`) to `text`, the file's text now: `to_doc` gives the offset in `text` of
    /// an offset of one of them, `None` where the text was replaced since. Afterwards the compile
    /// reads as a fresh compile of `text` would: `text` is the file's text, its segments are gone
    /// and no span names them, and offsets of the file are offsets of `text`.
    ///
    /// Costs a walk over the file's tree and over the compiler's tables, not a check.
    pub fn ide_rebase_file(
        &mut self,
        file: FileId,
        text: Arc<str>,
        to_doc: &dyn Fn(FileId, u32) -> Option<u32>,
    ) -> Result<(), RebaseRefused> {
        let mark = self.ide_index_mark(None);
        let Some(mut tree) = self
            .ed
            .facts_mut()
            .and_then(|facts| facts.trees.remove(&file))
        else {
            return Err(RebaseRefused::NoTree);
        };

        // Another compile shares the tree: it cannot be edited in place.
        if Arc::get_mut(&mut tree).is_none() {
            if let Some(facts) = self.ed.facts_mut() {
                facts.trees.insert(file, tree);
            }

            return Err(RebaseRefused::NoTree);
        }

        let segments: Vec<FileId> = (0..self.src.sources.len() as u32)
            .map(FileId)
            .filter(|&id| {
                self.src
                    .sources
                    .get(id)
                    .segment_of()
                    .is_some_and(|s| s.of == file)
            })
            .collect();
        let of: HashSet<FileId> = std::iter::once(file)
            .chain(segments.iter().copied())
            .collect();
        let texts = of
            .iter()
            .map(|&id| (self.src.sources.get(id).text.clone(), id))
            .collect();
        let mut rebase = Rebase {
            file,
            of,
            to_doc,
            texts,
            text: text.clone(),
            path: crate::paths::program_path(&self.src.sources.get(file).path.to_string()).into(),
            note_lines: None,
            lost: 0,
            first_lost: None,
            stale: Rc::default(),
            dropped: false,
            probe: false,
            changed: 0,
        };

        // What walking every item would move, to check that reading the file's alone finds all
        // of it.
        #[cfg(debug_assertions)]
        let everything = {
            rebase.probe = true;
            self.rebase_walk(&mut tree, &mut rebase);
            rebase.probe = false;
            std::mem::take(&mut rebase.changed)
        };

        self.rebase_walk(&mut tree, &mut rebase);

        #[cfg(debug_assertions)]
        assert_eq!(
            rebase.changed, everything,
            "a rebase of {file:?} missed spans of the file that items of other files hold"
        );

        debug_assert_eq!(
            rebase.lost, 0,
            "spans of {file:?} with no place in its text now, the first {:?}",
            rebase.first_lost
        );

        if rebase.lost != 0 {
            return Err(RebaseRefused::Lost);
        }

        self.relabel_rebase_runs(&|f| rebase.is_of(f), file);

        self.src.sources.replace_text(file, text);

        // A span a walk missed, left in a segment, now reads an empty text, so a test that
        // compares answers finds it.
        for &segment in &segments {
            self.src.sources.retire_segment(segment);
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.trees.insert(file, tree);
        }

        // A retired segment is a document of its own: what the index held of it is out of date.
        self.ide_index_follow(mark, std::iter::once(file).chain(segments));
        Ok(())
    }

    /// Moves the file's spans in its tree, the compiler's tables and the facts, reading the
    /// items the file's runs name (every item in a probe).
    fn rebase_walk(&mut self, tree: &mut Arc<crate::parser::SharedParse>, rebase: &mut Rebase) {
        let ids = self.rebase_ids(&|f| rebase.takes(Some(f)));

        rebase.stale.set(false);
        self.rebase_syntax(tree, rebase, &ids);
        self.rebase_tables(rebase, &ids);
        rebase.stale.set(false);

        if let Some(facts) = self.ed.facts_mut() {
            facts.rebase(rebase);
        }
    }

    /// The file's tree, and every syntax node and copy of one the compiler holds of the file.
    fn rebase_syntax(
        &mut self,
        tree: &mut Arc<crate::parser::SharedParse>,
        rebase: &mut Rebase,
        ids: &runs::RebaseIds,
    ) {
        let file = rebase.file;
        let probe = rebase.probe;
        let of = rebase.of.clone();
        let ours = |span: Span| of.contains(&span.file);
        // The procedures whose bodies were replaced: their literals are new, the tree's old.
        let current = ids
            .procs
            .iter()
            .map(|&id| &self.pr.procs[id])
            .filter(|p| {
                p.lit
                    .body_span()
                    .is_some_and(|span| span.file != file && ours(span))
            })
            .map(|p| (Arc::as_ptr(&p.lit.header), p.lit.clone()))
            .collect();
        let stale = rebase.stale.clone();
        let mut map = TreeMap {
            rebase,
            current,
        };
        // SAFETY: the tree is this compile's alone (`Arc::get_mut` succeeded on its root, and an
        // open document is parsed for one compile, see `IdeFacts::trees`). Every other node given
        // to the relocator has a span in the edited file or its segments, so it is a node of that
        // tree, of a replaced body or a copy of one, all held by this compiler alone; no
        // reference into any of them is alive while the relocator runs.
        #[allow(unsafe_code)]
        let mut r = unsafe { Relocator::new(&mut map) };
        let parse = Arc::get_mut(tree).expect("invariant: checked by the caller");

        r.file(&mut parse.file);

        for diagnostic in &mut parse.diagnostics {
            diagnostic.spans_mut(&mut |span| r.span(span));
        }

        for &id in &ids.procs {
            let info = &mut self.pr.procs[id];
            // A procedure an edit took out is left in the table, its text replaced.
            let gone = self
                .ed
                .facts()
                .is_some_and(|facts| facts.gone.contains(&ProcId(id as u32)));
            let before = stale.replace(gone);

            if ours(info.lit.header.span) {
                r.proc_lit(&info.lit);
            }

            r.span(&mut info.span);

            if let Some(sig) = &mut info.sig
                && sig_touches(sig, &ours)
            {
                signature(Arc::make_mut(sig), &mut r, &ours);
            }

            stale.set(before);
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts_syntax(facts, &self.pr.procs, &mut r, &ours);
        }

        // What replaced bodies made stays in the compiler's tables.
        stale.set(true);

        namespace_syntax(
            &mut self.ns,
            &mut r,
            &ours,
            ids,
            (!probe).then_some((file, &of)),
        );

        for (expr, _) in &mut self.ct.top_level_runs {
            if ours(expr.span) {
                r.expr(expr);
            }
        }

        for notes in self.pr.proc_decl_notes.values_mut() {
            if notes.iter().any(|n| ours(n.span)) {
                r.notes(notes);
            }
        }

        type_syntax(&mut self.ty, &mut r, &ours, ids);
        self.ty.rebase_private(&mut r, &ours);
        self.pr.rebase_private(&mut r, &ours);

        for warning in &mut self.diag.warnings {
            warning.spans_mut(&mut |span| r.span(span));
        }

        for error in &mut self.diag.deferred_errors {
            error.spans_mut(&mut |span| r.span(span));
        }

        for run in &mut self.meta.perf.runs {
            r.span(&mut run.span);
        }
    }

    /// Tables keyed or valued by spans, outside the syntax.
    fn rebase_tables(&mut self, r: &mut Rebase, ids: &runs::RebaseIds) {
        r.stale.set(true);

        for &id in &ids.entities {
            r.span(&mut self.ns.entities[id].span);
        }

        for &id in &ids.scopes {
            let scope = &mut self.ns.scopes[id];

            for (_, site) in &mut scope.using_sites {
                r.span(site);
            }
        }

        rekey_set(&mut self.pr.interpolated, r);
        rekey_set(&mut self.pr.ifx_operands, r);

        for span in self.pr.first_arguments.values_mut() {
            r.span(span);
        }

        if let Some((span, ..)) = &mut self.pr.last_call_must {
            r.span(span);
        }

        for (_, failure) in self.pr.lenient_failures.values_mut() {
            failure.respan(r);
        }
    }
}

/// Whether a signature holds a span of the rebased file.
fn sig_touches(sig: &Signature, ours: &dyn Fn(Span) -> bool) -> bool {
    sig.params.iter().any(|p| {
        ours(p.span)
            || p.default.as_ref().is_some_and(|d| ours(d.span))
            || p.using_filter
                .as_ref()
                .and_then(filter_span)
                .is_some_and(ours)
            || p.callable
                .as_deref()
                .is_some_and(|c| callable_touches(c, ours))
    }) || sig
        .return_callables
        .iter()
        .flatten()
        .any(|c| callable_touches(c, ours))
}

/// Whether a procedure type's parameters hold a span of the rebased file.
fn callable_touches(params: &ProcTypeParams, ours: &dyn Fn(Span) -> bool) -> bool {
    params.declaration.as_ref().is_some_and(|d| ours(d.span))
        || params.names.iter().flatten().any(|n| ours(n.span))
        || params.defaults.iter().flatten().any(|d| ours(d.span))
        || params
            .returns
            .iter()
            .flatten()
            .any(|c| callable_touches(c, ours))
}

/// Where a `using` filter is written, when it names anything.
pub(crate) fn filter_span(filter: &ast::UsingFilter) -> Option<Span> {
    match filter {
        ast::UsingFilter::None => None,
        ast::UsingFilter::Only(names) | ast::UsingFilter::Except(names) => {
            names.first().map(|n| n.span)
        }
        ast::UsingFilter::Map(pairs) => pairs.first().map(|(from, _)| from.span),
        ast::UsingFilter::Computed {
            expr, ..
        } => Some(expr.span),
    }
}

/// A filter shared between tables: rewritten as a copy of its own.
pub(crate) fn shared_filter(
    filter: &mut Arc<ast::UsingFilter>,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    if filter_span(filter).is_some_and(ours) {
        r.filter(Arc::make_mut(filter));
    }
}

fn using_entry(entry: &mut UsingEntry, r: &mut Relocator, ours: &dyn Fn(Span) -> bool) {
    match entry {
        UsingEntry::Place {
            ..
        }
        | UsingEntry::Type(_) => {}
        UsingEntry::Module(_, filter) => {
            if let Some(filter) = filter {
                shared_filter(filter, r, ours);
            }
        }
        UsingEntry::Filtered(inner, filter) => {
            using_entry(inner, r, ours);
            shared_filter(filter, r, ours);
        }
    }
}

/// The declared names and defaults of a procedure type's parameters.
/// The syntax the namespaces hold of the file: declarations and imports of entities, what
/// scopes and modules import, use and have pending, `#add_context`, pokes and program
/// parameter settings. With `segments`, the edited file and it with its segments, a segment's
/// scopes become the file's.
fn namespace_syntax(
    ns: &mut crate::sema::Namespaces,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
    ids: &runs::RebaseIds,
    segments: Option<(FileId, &HashSet<FileId>)>,
) {
    for &id in &ids.entities {
        match &ns.entities[id].kind {
            EntityKind::Decl {
                decl, ..
            } if ours(decl.span) => r.decl(decl),
            EntityKind::Import(import) if ours(import.span) => r.import(import),
            _ => {}
        }
    }

    for &id in &ids.scopes {
        let scope = &mut ns.scopes[id];

        if let Some((file, of)) = segments
            && scope.file.is_some_and(|f| f != file && of.contains(&f))
        {
            scope.file = Some(file);
        }

        for entry in &mut scope.imports {
            if ours(entry.import.span) {
                r.import(&entry.import);
            }

            if filter_span(&entry.filter).is_some_and(ours) {
                r.filter(&mut entry.filter);
            }
        }

        for pending in &mut scope.pending {
            if ours(pending.stmt.span) {
                r.stmt(&mut pending.stmt);
            }
        }

        for entry in &mut scope.usings {
            using_entry(entry, r, ours);
        }
    }

    for module in &mut ns.modules {
        r.span(&mut module.argument_span);

        for import in &module.argument_imports {
            if ours(import.span) {
                r.import(import);
            }
        }

        for entry in &mut module.exported_usings {
            using_entry(entry, r, ours);
        }

        for using in &mut module.using_modules {
            if let Some(filter) = &mut using.filter {
                shared_filter(filter, r, ours);
            }
        }
    }

    for (decl, _) in &ns.add_contexts {
        if ours(decl.span) {
            r.decl(decl);
        }
    }

    for (expr, ..) in &mut ns.pokes {
        if ours(expr.span) {
            r.expr(expr);
        }
    }

    for (_, _, expr, _) in &mut ns.program_param_settings {
        if ours(expr.span) {
            r.expr(expr);
        }
    }
}

/// The syntax the type tables hold of the file: struct sources and polymorphic structs,
/// member aliases, struct and enum spans, field spans and notes, and nominal origins.
fn type_syntax(
    ty: &mut crate::sema::TypeState,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
    ids: &runs::RebaseIds,
) {
    for source in ty.struct_asts.values_mut() {
        if ours(source.lit.span) {
            r.struct_lit(&source.lit);
        }

        for (decl, _) in &source.extra {
            if ours(decl.span) {
                r.decl(decl);
            }
        }

        for (init, _) in &mut source.inits {
            if let Some(init) = init
                && ours(init.span)
            {
                r.expr(init);
            }
        }

        for (stmt, _) in &mut source.overrides {
            if ours(stmt.span) {
                r.stmt(stmt);
            }
        }
    }

    for poly in &ty.poly_structs {
        if ours(poly.lit.span) {
            r.struct_lit(&poly.lit);
        }
    }

    for aliases in ty.member_aliases.values_mut() {
        for alias in aliases {
            if filter_span(&alias.filter).is_some_and(ours) {
                r.filter(&mut alias.filter);
            }
        }
    }

    let types = &mut ty.types;

    for &id in &ids.structs {
        let info = &mut types.structs[id];

        r.span(&mut info.span);

        if info.fields.iter().any(|f| ours(f.span)) {
            let mut fields = info.fields.to_vec();

            for field in &mut fields {
                r.span(&mut field.span);
                r.notes(&mut field.notes);
            }

            info.fields = fields.into();
        }
    }

    for &id in &ids.enums {
        r.span(&mut types.enums[id].span);
    }

    for (span, _) in ty.nominal_origins.values_mut() {
        r.span(span);
    }
}

/// The syntax a signature holds of the file: its parameters' spans, defaults, `using`
/// filters and procedure-typed parameters and results.
fn signature(sig: &mut Signature, r: &mut Relocator, ours: &dyn Fn(Span) -> bool) {
    for param in &mut sig.params {
        r.span(&mut param.span);

        if let Some(default) = &mut param.default
            && ours(default.span)
        {
            r.expr(default);
        }

        if let Some(filter) = &mut param.using_filter
            && filter_span(filter).is_some_and(ours)
        {
            r.filter(filter);
        }

        if let Some(callable) = &mut param.callable {
            callable_params(callable, r, ours);
        }
    }

    for callable in sig.return_callables.iter_mut().flatten() {
        callable_params(callable, r, ours);
    }
}

/// The syntax the facts hold: the literals of failed bodies and of lifetime bodies, and the
/// headers their call contracts name. A failure kept for a literal the procedure no longer has
/// is never read again (`ide_lenient_failure` compares them): a replaced body's is dropped.
fn facts_syntax(
    facts: &mut super::IdeFacts,
    procs: &[crate::sema::procs::ProcInfo],
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    facts
        .failed_body_lits
        .retain(|id, lit| Arc::ptr_eq(lit, &procs[id.0 as usize].lit));

    for lit in facts.failed_body_lits.values() {
        if ours(lit.header.span) {
            r.proc_lit(lit);
        }
    }

    let holding = facts.lifetime_bodies_holding(|file| {
        ours(Span {
            file,
            ..Span::NONE
        })
    });

    for body in holding
        .iter()
        .filter_map(|id| facts.lifetime_bodies.get(id))
    {
        if ours(body.syntax.header.span) {
            r.proc_lit(&body.syntax);
        }

        for event in body.blocks.iter().flat_map(|b| &b.events) {
            if let super::lifetimes::LifetimeEvent::CallContract {
                declaration, ..
            } = event
                && ours(declaration.span)
            {
                r.header(declaration);
            }
        }
    }
}

pub(crate) fn callable_params(
    params: &mut Arc<ProcTypeParams>,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    if !callable_touches(params, ours) {
        return;
    }

    let params = Arc::make_mut(params);

    if let Some(declaration) = &params.declaration
        && ours(declaration.span)
    {
        r.header(declaration);
    }

    for name in params.names.iter_mut().flatten() {
        r.ident(name);
    }

    for default in params.defaults.iter_mut().flatten() {
        if ours(default.span) {
            r.expr(default);
        }
    }

    for callable in params.returns.iter_mut().flatten() {
        callable_params(callable, r, ours);
    }
}

/// Move `key` (a span or something holding spans); whether it changed.
pub(crate) fn rekey<K: Respan + Copy + PartialEq>(r: &mut Rebase<'_>, key: &mut K) -> bool {
    let old = *key;

    key.respan(r);
    *key != old
}

/// Move the key of a fact family (`Contributions`, `OwnedSet`): whether it moved, `None` when
/// it lies in text replaced since. Retracting a replaced body takes back what the body
/// recorded; a fact another owner recorded there (a query evaluated under `Top`) goes with the
/// text. The values are moved strictly.
pub(crate) fn rekey_fact<K: Respan + Copy + PartialEq>(
    r: &mut Rebase<'_>,
    key: &mut K,
) -> Option<bool> {
    let stale = r.stale.replace(true);

    r.dropped = false;
    let changed = rekey(r, key);

    r.stale.set(stale);

    (!r.dropped).then_some(changed)
}

/// Move the keys and values of `map`; `value` rewrites a value. These tables have no owners
/// to take back what a replaced body recorded: an entry whose key lies in text replaced since
/// is dropped.
pub(crate) fn rekey_map<K: Respan + Copy + Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, V>,
    r: &mut Rebase<'_>,
    mut value: impl FnMut(&mut V, &mut Rebase<'_>),
) {
    let moved: Vec<(K, Option<K>)> = map
        .keys()
        .filter_map(|k| {
            let mut new = *k;

            match rekey_fact(r, &mut new) {
                None => Some((*k, None)),
                Some(true) => Some((*k, Some(new))),
                Some(false) => None,
            }
        })
        .collect();
    let entries: Vec<(K, V)> = moved
        .into_iter()
        .filter_map(|(old, new)| {
            let v = map.remove(&old)?;

            Some((new?, v))
        })
        .collect();

    for (new, v) in entries {
        let clash = map.insert(new, v);

        debug_assert!(clash.is_none(), "two keys became one");
    }

    for v in map.values_mut() {
        value(v, r);
    }
}

/// Move the members of `set`, dropping those in text replaced since (see `rekey_map`).
pub(crate) fn rekey_set<K: Respan + Copy + Eq + std::hash::Hash>(
    set: &mut HashSet<K>,
    r: &mut Rebase<'_>,
) {
    let members: Vec<K> = set.drain().collect();

    for mut k in members {
        if rekey_fact(r, &mut k).is_some() {
            let clash = !set.insert(k);

            debug_assert!(!clash, "two keys became one");
        }
    }
}
