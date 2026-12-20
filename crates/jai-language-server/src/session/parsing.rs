//! An open document's text lexed, parsed and outlined on a thread of its own, so the editor's
//! loop never does it: each keystroke in a 25k-line file cost the loop 77 ms. While a document
//! waits for its parse, what would read it waits too (`Session::parsing`); the thread calls its
//! wake once a parse is made, and `Session::land_parses` takes it in.
//!
//! Once the editor has asked for a document's outline, each parse's is also made ahead on a
//! thread beside it, written as the protocol sends it: a 25k-line file's took the loop 21 ms.
//!
//! Without the thread (tests, the browser build) the same [`parse`] runs where the edit is.
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};

use jaic::parser::Syntax;

use crate::analysis::{Analysis, Section, Span, SymbolRow};
use crate::auto_import::Wake;
use crate::exports::FileScan;
use crate::position::LineIndex;
use crate::{DocumentSymbol, DocumentUri, Limits};

/// How the protocol writes an outline.
pub(crate) type Encode = fn(&[DocumentSymbol]) -> String;

/// What a document's text gives on its own: its syntax, the lexical damage an edit left, and
/// the outline made from them.
pub(crate) struct Parse {
    pub(crate) syntax: Syntax,
    /// The syntax of the text with its damage masked, when there is damage.
    pub(crate) ide_syntax: Option<Syntax>,
    pub(crate) damage: Vec<Span>,
    pub(crate) analysis: Analysis,
    /// Made ahead on the thread, as the requests would make them next on the loop.
    pub(crate) sites: Option<Vec<jaic::docs::Site>>,
    pub(crate) scan: Option<Arc<FileScan>>,
    /// The parse the body replaced in a kept compile is read from, with the key of the text,
    /// when the text has a syntax error: the body being typed is then read with recovery.
    pub(crate) recovered: Option<((u64, usize), jaic::ide::EditParse)>,
}

/// Set by the checkers: every lexing made from an edit is compared with a lexing of the whole
/// text, and a difference panics.
static VERIFY_RELEX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes every lexing made from an edit be compared with a lexing of the whole text, panicking
/// on a difference. For the checkers: it costs a second lexing per edit.
pub fn verify_relexing(on: bool) {
    VERIFY_RELEX.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The text before `text` and its damage: an edit's damage is worked out from them. `None`
/// for a text just opened, which has none.
pub(crate) type Before<'a> = Option<(&'a str, &'a [Span])>;

/// What the lexing of the text before gives the lexing of the text after (`Syntax::edited`),
/// when it is known.
pub(crate) type Previous<'a> = Option<&'a jaic::lexer::Lexed>;

/// Parses `text`, opened as `uri`. With `ahead`, also what the requests ask of it on the
/// loop's next turns (doc comment links, the names it exports).
pub(crate) fn parse(
    uri: &DocumentUri,
    text: &str,
    key: (u64, usize),
    before: Before<'_>,
    previous: Previous<'_>,
    limits: Limits,
    ahead: bool,
) -> Parse {
    let syntax = match (before, previous) {
        (Some((old, _)), Some(lexed)) => {
            let made = Syntax::edited(jaic::source::FileId(0), text, lexed, old);

            if VERIFY_RELEX.load(std::sync::atomic::Ordering::Relaxed) {
                let whole = Syntax::new(jaic::source::FileId(0), text);

                if let Some(why) = made.lexed.difference(&whole.lexed) {
                    panic!("a lexing made from the edit differs from a full one: {why}");
                }
            }

            made
        }
        _ => Syntax::new(jaic::source::FileId(0), text),
    };
    let damage = before.map_or_else(Vec::new, |(old, damage)| {
        crate::lexical_recovery::update(old, text, &syntax.lexed, damage)
    });
    let masked = crate::lexical_recovery::mask(text, &damage);
    let ide_syntax = masked
        .as_deref()
        .map(|masked| Syntax::new(jaic::source::FileId(0), masked));
    // What is made ahead needs only the syntax: it is made beside the outline, which takes as
    // long, rather than after it.
    let broken = !ide_syntax
        .as_ref()
        .unwrap_or(&syntax)
        .parse
        .diagnostics
        .is_empty();
    let (mut analysis, ahead, edit_parse) = std::thread::scope(|scope| {
        // Beside the outline, which takes as long: the document waits for both.
        let edit_parse = broken
            .then(|| {
                std::thread::Builder::new()
                    .name("jailsp-edit-parse".into())
                    .stack_size(1 << 30)
                    .spawn_scoped(scope, || {
                        let read = masked.as_deref().unwrap_or(text);

                        (
                            masked.as_deref().map_or(key, crate::semantic::text_key),
                            jaic::ide::EditParse::of(read),
                        )
                    })
                    .ok()
            })
            .flatten();
        let ahead = ahead
            .then(|| {
                std::thread::Builder::new()
                    .name("jailsp-ahead".into())
                    .stack_size(1 << 30)
                    .spawn_scoped(scope, || {
                        (
                            jaic::docs::sites_of(text, &syntax.lexed),
                            Arc::new(crate::exports::scan_syntax(text, &syntax)),
                        )
                    })
                    .ok()
            })
            .flatten();
        // What is analysed is the masked text when there is damage: it has a key of its own.
        let built_key = masked.as_deref().map_or(key, crate::semantic::text_key);
        let analysis = Analysis::build(
            masked.as_deref().unwrap_or(text),
            built_key,
            ide_syntax.as_ref().unwrap_or(&syntax),
            uri,
            limits,
        );
        let ahead = ahead.map(|made| {
            made.join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });

        let edit_parse = edit_parse.map(|made| {
            made.join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });

        (analysis, ahead, edit_parse)
    });
    let (sites, scan) = ahead.unzip();

    analysis.key = key;

    Parse {
        syntax,
        ide_syntax,
        damage,
        analysis,
        sites,
        scan,
        recovered: edit_parse,
    }
}

/// A document's last text parsed, its damage and its lexing: what its next edit starts from.
type Last = (Arc<str>, Vec<Span>, Arc<jaic::lexer::Lexed>);

/// The parses of the open documents, made on a thread once [`Parses::use_thread`] is called.
#[derive(Default)]
pub(crate) struct Parses {
    thread: Option<Arc<Shared>>,
}

struct Shared {
    state: Mutex<State>,
    /// Signalled when a job is queued (for the thread) and when one is done (for `finish`).
    changed: Condvar,
    wake: Wake,
    limits: Limits,
    /// Set once the editor asks for an outline: from then on each parse's is made ahead.
    encode: OnceLock<Encode>,
}

#[derive(Default)]
struct State {
    /// The newest text of each document still to parse.
    queue: BTreeMap<DocumentUri, Job>,
    /// The parses made and not taken yet: `None` when the parse failed.
    done: Vec<(DocumentUri, i32, Option<Parse>)>,
    /// What the loop is done with and is costly to free: freed here once the queue is parsed.
    trash: Vec<Box<dyn Send>>,
    /// A job is being parsed.
    busy: bool,
    /// The newest parse of each document whose outline is still to make.
    outlines: BTreeMap<DocumentUri, Outline>,
    /// The outlines made and not taken yet, with the key of the text each is of.
    outlined: Vec<(DocumentUri, (u64, usize), Arc<str>)>,
    /// An outline is being made.
    outlining: bool,
    /// The session is gone: the thread ends.
    stopped: bool,
}

struct Job {
    version: i32,
    /// `None`: forget the document, which was closed.
    text: Option<Arc<str>>,
    /// The key of `text` (`Document::key`).
    key: (u64, usize),
    base: Base,
}

/// What a parse's outline is made from.
struct Outline {
    text: Arc<str>,
    key: (u64, usize),
    rows: Vec<SymbolRow>,
    sections: Vec<Section>,
}

/// What a job's damage is worked out from.
#[derive(Clone)]
enum Base {
    /// The text was just opened: no damage.
    Opened,
    /// The text the thread parsed last for the document.
    Last,
    /// This text, with this damage (the text opened, when an edit came before its parse).
    Text(Arc<str>, Vec<Span>),
}

impl Parses {
    /// Parses on a thread from now on, calling `wake` once each parse is made.
    pub(crate) fn use_thread(&mut self, wake: Wake, limits: Limits) {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            wake,
            limits,
            encode: OnceLock::new(),
        });
        let run = shared.clone();
        // The parser recurses on the text's nesting: the compiler's stack, as a worker has.
        let spawned = std::thread::Builder::new()
            .name("jailsp-parse".into())
            .stack_size(1 << 30)
            .spawn(move || run.serve());

        if spawned.is_ok() {
            self.thread = Some(shared);
        }
    }

    /// Makes each parse's outline ahead from now on, with `encode`.
    pub(crate) fn outline_ahead(&self, encode: Encode) {
        let Some(shared) = &self.thread else {
            return;
        };

        if shared.encode.set(encode).is_ok() {
            let run = shared.clone();
            let _ = std::thread::Builder::new()
                .name("jailsp-outline".into())
                .spawn(move || run.outline(encode));
        }
    }

    /// An outline is queued or being made: a request for one waits for `take_outlines`.
    pub(crate) fn outlining(&self) -> bool {
        self.thread.as_ref().is_some_and(|shared| {
            let state = shared.lock();

            state.outlining || !state.outlines.is_empty()
        })
    }

    /// The outlines made since the last call, with the key of the text each is of.
    pub(crate) fn take_outlines(&self) -> Vec<(DocumentUri, (u64, usize), Arc<str>)> {
        self.thread
            .as_ref()
            .map(|shared| std::mem::take(&mut shared.lock().outlined))
            .unwrap_or_default()
    }

    pub(crate) fn on_thread(&self) -> bool {
        self.thread.is_some()
    }

    /// Parses `text`, just opened as `uri`.
    pub(crate) fn opened(
        &self,
        uri: &DocumentUri,
        version: i32,
        text: Arc<str>,
        key: (u64, usize),
    ) {
        self.queue(uri, version, Some(text), key, Base::Opened);
    }

    /// Parses `text`, `uri`'s after an edit.
    pub(crate) fn edited(
        &self,
        uri: &DocumentUri,
        version: i32,
        text: Arc<str>,
        key: (u64, usize),
    ) {
        self.queue(uri, version, Some(text), key, Base::Last);
    }

    /// Forgets `uri`, closed: a parse of it still queued is not made.
    pub(crate) fn closed(&self, uri: &DocumentUri) {
        self.queue(uri, 0, None, (0, 0), Base::Opened);
    }

    fn queue(
        &self,
        uri: &DocumentUri,
        version: i32,
        text: Option<Arc<str>>,
        key: (u64, usize),
        base: Base,
    ) {
        let Some(shared) = &self.thread else {
            return;
        };
        let mut state = shared.lock();

        state.outlines.remove(uri);
        // An edit whose text before it was not parsed yet starts from where that one did.
        let base = match (state.queue.remove(uri), base) {
            (Some(earlier), Base::Last) if text.is_some() => match earlier {
                Job {
                    text: Some(opened),
                    base: Base::Opened,
                    ..
                } => Base::Text(opened, Vec::new()),
                Job {
                    text: Some(_),
                    base,
                    ..
                } => base,
                // Closed and opened again before the thread saw either.
                Job {
                    text: None, ..
                } => Base::Opened,
            },
            (_, base) => base,
        };

        state.queue.insert(
            uri.clone(),
            Job {
                version,
                text,
                key,
                base,
            },
        );
        shared.changed.notify_all();
    }

    /// Frees `value` on the thread (here without one): a large document's syntax takes the
    /// loop a keystroke's worth of time to free.
    pub(crate) fn free(&self, value: impl Send + 'static) {
        if let Some(shared) = &self.thread {
            shared.lock().trash.push(Box::new(value));
            shared.changed.notify_all();
        }
    }

    /// The parses made since the last call, with the version of the text each is of. With
    /// `wait`, once every parse queued is made.
    pub(crate) fn take(&self, wait: bool) -> Vec<(DocumentUri, i32, Option<Parse>)> {
        let Some(shared) = &self.thread else {
            return Vec::new();
        };
        let mut state = shared.lock();

        while wait && (state.busy || !state.queue.is_empty()) {
            state = shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }

        std::mem::take(&mut state.done)
    }
}

impl Drop for Parses {
    fn drop(&mut self) {
        if let Some(shared) = &self.thread {
            shared.lock().stopped = true;
            shared.changed.notify_all();
        }
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn serve(&self) {
        // Each document's last text parsed and its damage, which its next edit starts from.
        let mut last: BTreeMap<DocumentUri, Last> = BTreeMap::new();

        loop {
            let (uri, job) = {
                let mut state = self.lock();

                loop {
                    if state.stopped {
                        return;
                    }

                    if let Some(next) = state.queue.pop_first() {
                        state.busy = true;
                        break next;
                    }

                    if !state.trash.is_empty() {
                        let trash = std::mem::take(&mut state.trash);

                        drop(state);
                        drop(trash);
                        state = self.lock();

                        continue;
                    }

                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            let Some(text) = job.text else {
                last.remove(&uri);
                self.done(None, None);

                continue;
            };
            let before = match &job.base {
                Base::Opened => None,
                Base::Last => last.get(&uri).map(|(t, d, _)| (t.clone(), d.clone())),
                Base::Text(t, d) => Some((t.clone(), d.clone())),
            };
            // The lexing of the text the edit starts from, when that is the one parsed last.
            let previous = match &job.base {
                Base::Last => last.get(&uri).map(|(_, _, lexed)| lexed.clone()),
                _ => None,
            };
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let before = before.as_ref().map(|(t, d)| (&**t, d.as_slice()));

                parse(
                    &uri,
                    &text,
                    job.key,
                    before,
                    previous.as_deref(),
                    self.limits,
                    true,
                )
            }))
            .ok();

            let outline = if let Some(parse) = &made {
                last.insert(
                    uri.clone(),
                    (
                        text.clone(),
                        parse.damage.clone(),
                        parse.syntax.lexed.clone(),
                    ),
                );
                self.encode.get().map(|_| Outline {
                    text,
                    key: parse.analysis.key,
                    rows: parse.analysis.rows.clone(),
                    sections: parse.analysis.outline.clone(),
                })
            } else {
                last.remove(&uri);
                None
            };

            self.done(Some((uri, job.version, made)), outline);
            (self.wake)();
        }
    }

    fn done(&self, made: Option<(DocumentUri, i32, Option<Parse>)>, outline: Option<Outline>) {
        let mut state = self.lock();

        if let (Some((uri, ..)), Some(outline)) = (&made, outline) {
            state.outlines.insert(uri.clone(), outline);
        }

        state.done.extend(made);
        state.busy = false;
        self.changed.notify_all();
    }

    /// Makes the outlines the parses queue, newest per document, until the session is gone.
    fn outline(&self, encode: Encode) {
        loop {
            let (uri, outline) = {
                let mut state = self.lock();

                loop {
                    if state.stopped {
                        return;
                    }

                    // One whose document has a newer text to parse would be thrown away.
                    if let Some(next) = state.outlines.pop_first()
                        && !state.queue.contains_key(&next.0)
                    {
                        state.outlining = true;
                        break next;
                    }

                    if state.outlines.is_empty() {
                        state = self
                            .changed
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                }
            };
            let made = std::panic::catch_unwind(|| {
                let index = LineIndex::new(&outline.text);
                let symbols = super::symbols::outline(
                    &outline.text,
                    &index,
                    &outline.rows,
                    &outline.sections,
                );

                symbols
                    .ok()
                    .map(|symbols| Arc::<str>::from(encode(&symbols)))
            });
            let mut state = self.lock();

            if let Ok(Some(text)) = made {
                state.outlined.push((uri, outline.key, text));
            }

            state.outlining = false;
            drop(state);
            (self.wake)();
        }
    }
}
