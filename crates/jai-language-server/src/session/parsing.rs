//! An open document's text lexed, parsed and outlined on a thread of its own, so the editor's
//! loop never does it: each keystroke in a 25k-line file cost the loop 77 ms. While a document
//! waits for its parse, what would read it waits too (`Session::parsing`); the thread calls its
//! wake once a parse is made, and `Session::land_parses` takes it in.
//!
//! Without the thread (tests, the browser build) the same [`parse`] runs where the edit is.
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use jaic::parser::Syntax;

use crate::analysis::{Analysis, Span};
use crate::auto_import::Wake;
use crate::exports::FileScan;
use crate::{DocumentUri, Limits};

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
}

/// The text before `text` and its damage: an edit's damage is worked out from them. `None`
/// for a text just opened, which has none.
pub(crate) type Before<'a> = Option<(&'a str, &'a [Span])>;

/// Parses `text`, opened as `uri`. With `ahead`, also what the requests ask of it on the
/// loop's next turns (doc comment links, the names it exports).
pub(crate) fn parse(
    uri: &DocumentUri,
    text: &str,
    before: Before<'_>,
    limits: Limits,
    ahead: bool,
) -> Parse {
    let syntax = Syntax::new(jaic::source::FileId(0), text);
    let damage = before.map_or_else(Vec::new, |(old, damage)| {
        crate::lexical_recovery::update(old, text, &syntax.lexed, damage)
    });
    let masked = crate::lexical_recovery::mask(text, &damage);
    let ide_syntax = masked
        .as_deref()
        .map(|masked| Syntax::new(jaic::source::FileId(0), masked));
    let mut analysis = Analysis::build(
        masked.as_deref().unwrap_or(text),
        ide_syntax.as_ref().unwrap_or(&syntax),
        uri,
        limits,
    );

    analysis.key = crate::semantic::text_key(text);
    let (sites, scan) = if ahead {
        (
            Some(jaic::docs::sites_of(text, &syntax.lexed)),
            Some(Arc::new(crate::exports::scan_syntax(text, &syntax))),
        )
    } else {
        (None, None)
    };

    Parse {
        syntax,
        ide_syntax,
        damage,
        analysis,
        sites,
        scan,
    }
}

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
    /// The session is gone: the thread ends.
    stopped: bool,
}

struct Job {
    version: i32,
    /// `None`: forget the document, which was closed.
    text: Option<Arc<str>>,
    base: Base,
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

    pub(crate) fn on_thread(&self) -> bool {
        self.thread.is_some()
    }

    /// Parses `text`, just opened as `uri`.
    pub(crate) fn opened(&self, uri: &DocumentUri, version: i32, text: Arc<str>) {
        self.queue(uri, version, Some(text), Base::Opened);
    }

    /// Parses `text`, `uri`'s after an edit.
    pub(crate) fn edited(&self, uri: &DocumentUri, version: i32, text: Arc<str>) {
        self.queue(uri, version, Some(text), Base::Last);
    }

    /// Forgets `uri`, closed: a parse of it still queued is not made.
    pub(crate) fn closed(&self, uri: &DocumentUri) {
        self.queue(uri, 0, None, Base::Opened);
    }

    fn queue(&self, uri: &DocumentUri, version: i32, text: Option<Arc<str>>, base: Base) {
        let Some(shared) = &self.thread else {
            return;
        };
        let mut state = shared.lock();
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
        let mut last: BTreeMap<DocumentUri, (Arc<str>, Vec<Span>)> = BTreeMap::new();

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
                self.done(None);

                continue;
            };
            let before = match &job.base {
                Base::Opened => None,
                Base::Last => last.get(&uri).map(|(t, d)| (t.clone(), d.clone())),
                Base::Text(t, d) => Some((t.clone(), d.clone())),
            };
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let before = before.as_ref().map(|(t, d)| (&**t, d.as_slice()));

                parse(&uri, &text, before, self.limits, true)
            }))
            .ok();

            match &made {
                Some(parse) => {
                    last.insert(uri.clone(), (text, parse.damage.clone()));
                }
                None => {
                    last.remove(&uri);
                }
            }

            self.done(Some((uri, job.version, made)));
            (self.wake)();
        }
    }

    fn done(&self, made: Option<(DocumentUri, i32, Option<Parse>)>) {
        let mut state = self.lock();

        state.done.extend(made);
        state.busy = false;
        self.changed.notify_all();
    }
}
