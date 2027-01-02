//! Constructing a session and routing incoming messages.
use std::collections::VecDeque;

use serde_json::{Value, json};

use super::helpers::{fail, failure, log_error, valid_id};
use super::methods::{
    ErrorCode, Failure, Incoming, Notification, OUTPUT_LIMIT, Reply, Request, debug_panic, incoming,
};
use super::notifications::json_messages;
use super::params::CancelParams;
use super::wire::Message;
use super::{JsonSession, Lifecycle, ProtocolError, RequestId, UpdateAvailable};
use crate::{Error, Limits, MarkupKind, Session, Stage};

impl JsonSession {
    /// A server that type-checks the open documents against `environment` (see
    /// `Session::new`).
    pub fn new(limits: Limits, environment: crate::Environment) -> Self {
        Self::with_session(Session::new(limits, environment))
    }

    fn with_session(session: Session) -> Self {
        Self {
            session,
            lifecycle: Lifecycle::New,
            cancelled: VecDeque::new(),
            completed: VecDeque::new(),
            parked: Vec::new(),
            waiting_for_scan: false,
            hover_kind: MarkupKind::PlainText,
            signature_kind: MarkupKind::PlainText,
            pull_diagnostics: false,
            related_documents: false,
            related_sent: None,
            defer_publications: false,
            publications_pending: false,
            lints_pending: false,
            index_progress: super::progress::IndexProgress::default(),
            status_progress: super::progress::IndexProgress::default(),
            linting_progress: false,
            workspace_published: std::collections::BTreeSet::new(),
            open_generated: std::collections::BTreeSet::new(),
            update_check: None,
            update_message: std::cell::RefCell::new(None),
            refresh_diagnostics: false,
            refreshes: 0,
            watch_files: false,
            refresh_outstanding: std::collections::BTreeMap::new(),
            refresh_dirty: std::collections::BTreeSet::new(),
            refresh_code_lenses: false,
            refresh_inlay_hints: false,
            refresh_semantic_tokens: false,
            lenses_changed: false,
            refresh_when_landed: false,
            lints_stale: false,
            token_results: std::collections::BTreeMap::new(),
            steps: super::steps::Steps::default(),
            program_status: None,
            program_status_at: None,
            indexing_setting: None,
        }
    }

    /// Tells the client about a newer release, once, when it initializes: `check` returns the
    /// release when the cache knows one (and starts a lookup when the cache is old). A client that
    /// sets `initializationOptions.handlesUpdates` gets the `jai/updateAvailable` notification
    /// and words it itself; any other gets `window/showMessage`. See `docs/tools/update-notice.md`.
    pub fn set_update_check(&mut self, check: Box<dyn Fn() -> Option<UpdateAvailable>>) {
        self.update_check = Some(check);
    }

    /// The message that tells the client of a newer release, for a client that has initialized.
    pub(super) fn queue_update_message(&self, options: &Value) {
        let Some(found) = self.update_check.as_ref().and_then(|check| check()) else {
            return;
        };
        let message = found.message();
        let wire = if options["handlesUpdates"].as_bool() == Some(true) {
            json!({
                "jsonrpc": "2.0",
                "method": "jai/updateAvailable",
                "params": { "latest": found.latest, "current": found.current, "message": message },
            })
        } else {
            json!({
                "jsonrpc": "2.0",
                "method": "window/showMessage",
                "params": { "type": 3, "message": message },
            })
        };

        *self.update_message.borrow_mut() = Some(wire);
    }

    /// The document session behind the protocol.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The process exit code once `exit` has arrived, else `None`.
    pub fn exit_status(&self) -> Option<u8> {
        if let Lifecycle::Exited(code) = self.lifecycle {
            Some(code)
        } else {
            None
        }
    }

    /// Hold back `publishDiagnostics` after `didOpen`, `didChange` and the like until
    /// `flush_publications`, so a transport can answer requests that are already waiting and
    /// publish once typing pauses (see `pacing::quiet_before`). Off by default:
    /// `handle_json` then returns the publications with each notification's answer.
    pub fn defer_publications(&mut self, on: bool) {
        self.defer_publications = on;
    }

    /// Withhold (`false`) or allow running the workspace's compile-time code; see
    /// `Session::set_trusted`. A server for an untrusted workspace calls this before serving.
    pub fn set_trusted(&mut self, trusted: bool) {
        self.session.set_trusted(trusted);
    }

    /// `Session::record_compile_log`.
    pub fn record_compile_log(&mut self, on: bool) {
        self.session.record_compile_log(on);
    }

    /// (compiles so far, compiles alive); see `Session::compile_counts`.
    pub fn compile_counts(&self) -> (usize, usize) {
        self.session.compile_counts()
    }

    /// Compile on worker threads (see `Session::compile_on_workers`); the transport calls
    /// `compiles_landed` after each `wake`.
    pub fn compile_on_workers(&mut self, wake: std::sync::Arc<dyn Fn() + Send + Sync>) {
        self.session.compile_on_workers(wake);
    }

    /// Whether workers are compiling something not kept yet: work that waits for it is not
    /// tried again until `compiles_landed`.
    pub fn compiles_waiting(&self) -> bool {
        self.session.compiles_waiting()
    }

    /// Whether background work waits for a worker: a compile it asked for is not kept yet, or
    /// the lints of the program before are being made. It is tried again when a worker is done.
    pub fn background_waits_for_workers(&self) -> bool {
        self.session.compiles_waiting() || self.session.lints_in_hand()
    }

    /// An open document's parse is being made on a thread: requests and the work of the
    /// loop wait for it, and the thread's wake says when it is made.
    pub fn parsing(&self) -> bool {
        self.session.parsing()
    }

    /// Takes in the documents' parses made so far (with `wait`, all of them); whether any was.
    fn land_parses(&mut self, wait: bool) -> bool {
        self.guarded("parse", |this| Ok(this.session.land_parses(wait)))
            .unwrap_or(true)
    }

    /// The workspace's files are being scanned on a thread of their own: what reads the project
    /// waits for it, and the thread's wake says when it is done.
    pub fn scanning(&self) -> bool {
        self.session.scanning()
    }

    /// Keeps what the workers compiled and the documents' parses, and answers the requests
    /// that waited for them, or for the workspace's files to be scanned.
    pub fn compiles_landed(&mut self) -> Result<Vec<String>, ProtocolError> {
        let parsed = super::phase("parses", || self.land_parses(false));
        let collected = super::phase("compiles", || {
            self.guarded("background compile", |this| {
                Ok(this.session.collect_compiles())
            })
        });
        let collected = match collected {
            Ok(collected) => collected,
            Err(failed) => return self.background_compile_failed(&failed),
        };
        let scanned = self.waiting_for_scan && !self.session.scanning();
        // A message that read the documents meanwhile took the parse in itself, which left
        // the requests parked for it with nothing else to wake them.
        let unblocked = !self.parked.is_empty() && !self.session.parsing();

        if !parsed && !collected && !scanned && !unblocked {
            return Ok(Vec::new());
        }

        self.waiting_for_scan &= !scanned;

        // What landed may change what the documents report.
        if parsed || collected || scanned {
            self.related_sent = None;
        }

        let mut out = Vec::new();

        // A pull waits for the lints, which a request that only needs the analysis takes the
        // analysis back from while they are made. Answered after those, a pull and such a
        // request do not take it from each other for ever.
        let mut parked = std::mem::take(&mut self.parked);

        parked.sort_by_key(|(_, method, _)| {
            Request::parse(method).is_some_and(Request::pulls_diagnostics)
        });

        super::phase("parked requests", || {
            for (id, method, params) in parked {
                out.extend(self.handle_request(id, &method, params)?);
            }

            Ok::<(), ProtocolError>(())
        })?;

        if collected && self.refresh_when_landed && !self.session.compiles_waiting() {
            self.refresh_when_landed = false;
            let mut refreshes = self.compile_refreshes();

            refreshes.extend(self.code_lens_refresh());
            out.extend(self.encode_unprompted(refreshes)?);
        }

        self.unpin_unless_waited_on();
        Ok(out)
    }

    /// A compile or lint job panicked. Asked for again it would panic again, so nothing waits
    /// for one any more: the parked requests get the error, and diagnostics come with the
    /// next edit.
    fn background_compile_failed(
        &mut self,
        (code, message): &Failure,
    ) -> Result<Vec<String>, ProtocolError> {
        self.publications_pending = false;
        self.lints_pending = false;
        self.refresh_when_landed = false;
        self.waiting_for_scan = false;
        let mut out = vec![log_error(message)];

        for (id, ..) in std::mem::take(&mut self.parked) {
            self.remember(id.clone());
            out.push(failure(json!(id), *code, message));
        }

        self.encode_unprompted(out)
    }

    /// The compiles kept for what waits on the workers may go once nothing does.
    fn unpin_unless_waited_on(&self) {
        if self.parked.is_empty() && !self.publications_pending && !self.lints_pending {
            self.session.unpin_compiles();
        }
    }

    /// False when input interrupted the scan: retry on the next idle turn.
    pub fn warm_up_unless_interrupted(&self) -> bool {
        self.session.warm_auto_import_unless_interrupted()
    }

    /// Work done off this thread left the warm-up more to do (see
    /// `Session::stdlib_read_landed`).
    pub fn warm_up_wanted(&self) -> bool {
        self.session.stdlib_read_landed() || self.session.workspace_scan_landed()
    }

    /// A debug build panics in the next compile or lint job a worker starts: for tests of
    /// what a panic there does.
    ///
    /// ```
    /// # fn before_the_next_job(json: &mut jai_language_server::JsonSession) {
    /// json.debug_panic_in_next_background_job();
    /// # }
    /// ```
    #[doc(hidden)]
    pub fn debug_panic_in_next_background_job(&mut self) {
        self.session.debug_panic_next_job();
    }

    /// Answer completion without compiling to rank names by expected type; a transport then
    /// calls `warm_pending` once input is quiet (see `Session::defer_compiles`).
    pub fn defer_compiles(&mut self, on: bool) {
        self.session.defer_compiles(on);
    }

    /// A completion went unranked; `warm_pending` has a compile to do for the next.
    pub fn compile_pending(&self) -> bool {
        self.session.compile_pending()
    }

    /// The compile a request lacked (one compile, stopped by newer input), then the requests
    /// that ask a client to fetch again what was answered without it.
    pub fn warm_pending(&mut self) -> Result<Vec<String>, ProtocolError> {
        let messages = match self.session.warm_pending() {
            Some(true) => self.compile_refreshes(),
            _ => Vec::new(),
        };
        self.encode_unprompted(messages)
    }

    /// Requests for the client to fetch inlay hints and semantic tokens again, for the ones it
    /// supports: what was answered while edits were typed lacked the type checker.
    pub(super) fn compile_refreshes(&mut self) -> Vec<Value> {
        let mut out = Vec::new();

        for (wanted, method) in [
            (self.refresh_inlay_hints, "workspace/inlayHint/refresh"),
            (self.refresh_diagnostics, "workspace/diagnostic/refresh"),
            (
                self.refresh_semantic_tokens,
                "workspace/semanticTokens/refresh",
            ),
        ] {
            if wanted {
                out.extend(self.refresh_request(method));
            }
        }

        out
    }

    /// Whether indexing is over (see `Session::indexing_finished`): a harness waits for it, and
    /// the work-done progress ends at the same point.
    pub fn indexing_finished(&self) -> bool {
        self.session.indexing_finished()
    }

    /// Project checks still pending, independently of lens summaries and publications.
    pub fn indexing_pending(&self) -> bool {
        self.session.indexing_pending()
    }

    /// Whether `background_work` has something to do: nothing while the workspace's files are
    /// scanned on a thread, as it would read the project.
    pub fn has_background_work(&self) -> bool {
        !self.session.scanning()
            && !self.session.parsing()
            && (self.session.has_background_work() || self.session.closed_lints_pending())
    }

    /// Whether a lens request left a program's polymorph summary to make (see
    /// `Session::polymorphs_waiting`): a transport does it before the lints and the ranking.
    pub fn polymorphs_waiting(&self) -> bool {
        self.session.polymorphs_waiting()
    }

    /// Whether `background_work` has something to do beyond the lints of closed files: the
    /// indexing and the compiles a request left, which a transport does at once. The lints
    /// of closed files may wait for the input to pause, as a step that cannot be stopped
    /// makes the next request of a burst wait for it.
    pub fn has_urgent_background_work(&self) -> bool {
        !self.session.scanning() && !self.session.parsing() && self.session.has_background_work()
    }

    /// One piece of work a request left for later (see `Session::background_work`), for a
    /// transport to do while no input waits. Once none is left, a client that supports it is
    /// asked to fetch the code lenses it changed again.
    pub fn background_work(&mut self) -> Result<Vec<String>, ProtocolError> {
        if !self.session.has_background_work() {
            return self.lint_closed_files();
        }

        let indexing = self.session.indexing_pending();

        let changed = self.guarded("background work", |this| Ok(this.session.background_work()));
        let mut messages = match changed {
            Ok(changed) => {
                self.lenses_changed |= changed;

                // Indexing finds which programs the documents are in: the reports are made
                // again once it has found them all, not after each of its steps.
                if indexing && !self.session.indexing_pending() {
                    self.related_sent = None;
                }

                if indexing && changed && !self.session.indexing_pending() {
                    let mut messages = json_messages(self.compile_refreshes());

                    messages.extend(self.workspace_diagnostics_ready());
                    messages
                } else {
                    Vec::new()
                }
            }
            Err((_, message)) => vec![log_error(&message).into()],
        };

        if self.lenses_changed && !self.session.has_background_work() {
            self.lenses_changed = false;
            messages.extend(self.code_lens_refresh().map(Message::Json));
        }

        self.encode_unprompted(messages)
    }

    /// The lints of one program's closed files, last of the work nobody waits for: then its
    /// files' diagnostics go out again.
    fn lint_closed_files(&mut self) -> Result<Vec<String>, ProtocolError> {
        let messages = match self.guarded("closed-file lints", |this| {
            Ok(this.session.lint_closed_files())
        }) {
            Ok(roots) => roots
                .iter()
                .flat_map(|root| self.program_diagnostics_ready(root))
                .collect(),
            Err((_, message)) => vec![log_error(&message).into()],
        };

        self.encode_unprompted(messages)
    }

    /// Whether the client can be asked to fetch the answers to `method` again. Only then is a
    /// decoration answered from an older compile: it would stay as it is.
    fn asks_again(&self, method: &str) -> bool {
        match Request::parse(method) {
            Some(Request::InlayHint) => self.refresh_inlay_hints,
            Some(
                Request::SemanticTokens
                | Request::SemanticTokensRange
                | Request::SemanticTokensDelta,
            ) => self.refresh_semantic_tokens,
            Some(Request::CodeLens) => self.refresh_code_lenses,
            _ => true,
        }
    }

    /// The request to fetch the code lenses again, when the client supports being asked.
    pub(super) fn code_lens_refresh(&mut self) -> Option<Value> {
        if !self.refresh_code_lenses {
            return None;
        }

        self.refresh_request("workspace/codeLens/refresh")
    }

    /// A request for the client to fetch again, unless one for `method` is still unanswered:
    /// then it is remembered and sent once when the answer arrives, so a client busy with a
    /// refresh neither gets a pile of them nor misses the change that came meanwhile.
    pub(super) fn refresh_request(&mut self, method: &'static str) -> Option<Value> {
        if self.refresh_outstanding.values().any(|m| *m == method) {
            self.refresh_dirty.insert(method);
            return None;
        }

        self.refreshes += 1;
        let id = format!("jai-refresh-{}", self.refreshes);

        self.refresh_outstanding.insert(id.clone(), method);
        Some(json!({"jsonrpc": "2.0", "id": id, "method": method}))
    }

    /// The client answered one of our refresh requests: send the one that was asked for
    /// meanwhile, if any.
    fn refresh_answered(&mut self, input: &str) -> Vec<Value> {
        if self.refresh_outstanding.is_empty() {
            return Vec::new();
        }

        let Ok(value) = serde_json::from_str::<Value>(input) else {
            return Vec::new();
        };

        if value.get("method").is_some() {
            return Vec::new();
        }

        let Some(method) = value["id"]
            .as_str()
            .and_then(|id| self.refresh_outstanding.remove(id))
        else {
            return Vec::new();
        };

        if self.refresh_dirty.remove(method) && self.lifecycle == Lifecycle::Running {
            return self.refresh_request(method).into_iter().collect();
        }

        Vec::new()
    }

    /// A compile-time service answer is pending: poll `service_arrivals` now and then.
    pub fn services_waiting(&self) -> bool {
        self.session.services_waiting()
    }

    /// Keeps the stdlib's auto-import index in `dir` between runs (see
    /// `Session::set_index_store`).
    pub fn set_index_store(&mut self, dir: Option<std::path::PathBuf>) {
        self.session.set_index_store(dir);
    }

    /// Where the hints on a `jacket.toml`'s dependencies come from.
    pub fn set_dependency_source(
        &mut self,
        source: std::rc::Rc<dyn crate::manifest::dependencies::Source>,
    ) {
        self.session.set_dependency_source(source);
    }

    /// A dependency lookup is still running: poll `dependency_arrivals` now and then.
    pub fn dependency_lookups_waiting(&self) -> bool {
        self.session.dependency_lookups_waiting()
    }

    /// Asks the client for its inlay hints again when a dependency lookup finished.
    pub fn dependency_arrivals(&mut self) -> Result<Vec<String>, ProtocolError> {
        if !self.session.take_dependency_arrivals() || !self.refresh_inlay_hints {
            return Ok(Vec::new());
        }

        let messages: Vec<_> = self
            .refresh_request("workspace/inlayHint/refresh")
            .into_iter()
            .collect();
        self.encode_unprompted(messages)
    }

    /// Checks the open files again when pending service answers came in (publishing, or asking
    /// a pulling client to pull).
    pub fn service_arrivals(&mut self) -> Result<Vec<String>, ProtocolError> {
        if !self.session.take_service_arrivals() {
            return Ok(Vec::new());
        }

        let messages = self.edited(true);
        self.encode_unprompted(messages)
    }

    /// Moves each time the inputs of a check may have changed: an edit, a file opened, closed
    /// or changed on disk, new settings.
    pub fn revision(&self) -> u64 {
        self.session.semantic_revision()
    }

    /// An edit is waiting for `flush_publications`.
    pub fn publications_pending(&self) -> bool {
        self.publications_pending
    }

    /// The diagnostics of every open document as they are now (one compile at most), for the
    /// edits since the last flush. Empty for a client that pulls.
    pub fn flush_publications(&mut self) -> Result<Vec<String>, ProtocolError> {
        self.lints_pending = false;

        if !std::mem::take(&mut self.publications_pending) {
            return Ok(Vec::new());
        }

        let messages = self.publications_now();
        self.encode_unprompted(messages)
    }

    /// Like `flush_publications`, but a check that is stopped because input arrived (the
    /// transport calls `jaic::interrupt::request(true)` when it reads some) publishes nothing
    /// and leaves the edits pending, so the transport answers what came in and flushes again
    /// once input is quiet.
    pub fn flush_publications_unless_interrupted(&mut self) -> Result<Vec<String>, ProtocolError> {
        if !self.publications_pending {
            return Ok(Vec::new());
        }

        // The compiler's diagnostics go out as soon as the compile is done; the lints follow
        // from `flush_lints_unless_interrupted` when input is quiet.
        let Some((publications, complete)) =
            super::phase("diagnostics", || self.session.staged(Stage::Compile))
        else {
            return Ok(Vec::new());
        };

        // A document left out for a compile still on a worker is published once it lands.
        self.publications_pending = !complete && self.session.compiles_waiting();
        self.unpin_unless_waited_on();
        self.lints_pending = true;
        let mut messages = Self::publication_messages(publications);

        // Asked with the last publication, once the compile on a worker is in: the client
        // answers at once, and asking while it runs would only bring this step back to ask
        // again.
        if !self.publications_pending {
            messages.extend(json_messages(self.compile_refreshes()));
        }

        super::phase("encode", || self.encode_unprompted(messages))
    }

    /// The compile's diagnostics were published and the lints were not.
    pub fn lints_pending(&self) -> bool {
        self.lints_pending && !self.publications_pending
    }

    /// The whole check, lints included, of what `flush_publications_unless_interrupted`
    /// published without them. Stopped by input like it is: nothing is published and the
    /// lints stay pending. An edit that came in meanwhile supersedes it (its own publication
    /// runs first and sets the lints pending again).
    pub fn flush_lints_unless_interrupted(&mut self) -> Result<Vec<String>, ProtocolError> {
        if !self.lints_pending() {
            return Ok(Vec::new());
        }

        let Some((publications, complete)) = self.session.staged(Stage::Live) else {
            return Ok(Vec::new());
        };

        self.lints_pending = !complete && self.session.compiles_waiting();
        self.unpin_unless_waited_on();

        if self.pull_diagnostics {
            // The lints are found and kept: the client's next pull has them at once.
            self.lints_stale &= !complete;
            let refresh = if complete {
                self.refresh()
            } else {
                Vec::new()
            };

            return self.encode_unprompted(json_messages(refresh));
        }

        self.encode_unprompted(Self::publication_messages(publications))
    }

    /// Answers one JSON-RPC message with the messages to send back, each already serialized.
    ///
    /// A malformed message gets an error reply, not an `Err`. Fails when `input` is over
    /// [`Limits::message_bytes`], and when the replies together are over [`Limits::output_bytes`].
    pub fn handle_json(&mut self, input: &str) -> Result<Vec<String>, ProtocolError> {
        if input.len() > self.session.limits().message_bytes {
            return Err(ProtocolError::MessageLimit);
        }

        let started = jaic::platform::Stopwatch::start();

        super::steps::enter_step("request");
        self.progress_reply(input);

        let (step, out) = match incoming(input) {
            Err(error) => ("invalid message".to_owned(), self.encode(vec![error], None)),
            // The client's answer to a request of ours (a refresh).
            Ok(None) => {
                let again = self.refresh_answered(input);

                self.indexing_answered(input);
                ("response".to_owned(), self.encode_unprompted(again))
            }
            Ok(Some(Incoming {
                id: Some(id),
                method,
                params,
            })) => {
                let out = self.handle_request(id, &method, params);
                (method, out)
            }
            Ok(Some(Incoming {
                id: None,
                method,
                params,
            })) => {
                let out = self.handle_notification(&method, params);
                (method, out)
            }
        };

        super::steps::enter_step("idle");
        self.steps.record(&step, started.elapsed());
        self.record_phases(&step);
        out
    }

    /// Handle messages that arrived together, one answer list per message in order, up to the
    /// one that ends the session. Cancellations among them are noted first, so a request
    /// queued behind the work in front of it can still be cancelled.
    pub fn handle_batch(&mut self, inputs: &[String]) -> Result<Vec<Vec<String>>, ProtocolError> {
        self.note_cancellations(inputs);
        let mut answers = Vec::with_capacity(inputs.len());

        for input in inputs {
            answers.push(self.handle_json(input)?);

            if self.exit_status().is_some() {
                break;
            }
        }

        Ok(answers)
    }

    /// Register queued cancellations before serving requests individually. Native transports
    /// use this before `handle_json` so each reply can be flushed without waiting for the batch.
    pub fn note_cancellations(&mut self, inputs: &[String]) {
        for input in inputs {
            self.note_cancellation(input);
        }
    }

    fn note_cancellation(&mut self, input: &str) {
        if input.len() > self.session.limits().message_bytes || !input.contains("$/cancelRequest") {
            return;
        }

        if let Ok(Some(Incoming {
            id: None,
            method,
            params,
        })) = incoming(input)
            && Notification::parse(&method) == Some(Notification::Cancel)
            && let Ok(params) = serde_json::from_value::<CancelParams>(params)
        {
            let _ = self.cancel_request(params.id);
        }
    }

    fn handle_request(
        &mut self,
        id: RequestId,
        method: &str,
        params: Value,
    ) -> Result<Vec<String>, ProtocolError> {
        let identifier = json!(id);

        if let Some(at) = self.cancelled.iter().position(|cancelled| *cancelled == id) {
            self.cancelled.remove(at);
            self.remember(id);
            let cancelled = failure(identifier, ErrorCode::RequestCancelled, "Request cancelled");

            return self.encode(vec![cancelled], None);
        }

        // A document's parse is on its thread: answered once it is in.
        if self.session.parsing() {
            self.parked.push((id, method.to_owned(), params));

            return Ok(Vec::new());
        }

        // The document's outline is being made on a thread: answered once it is in.
        if Request::parse(method) == Some(Request::DocumentSymbol) && self.session.outlining() {
            self.parked.push((id, method.to_owned(), params));

            return Ok(Vec::new());
        }

        // It reads the project while the workspace's files are scanned on a thread: answered
        // once they are.
        if self.session.scanning() && Request::parse(method).is_some_and(Request::reads_the_project)
        {
            self.parked.push((id, method.to_owned(), params));
            self.waiting_for_scan = true;

            return Ok(Vec::new());
        }

        let kept = params.clone();
        let handed = self.session.handed_over();
        let mut result = self.answer(method, params);

        // The analysis it needed was lent for lints and came back for it at once: answered
        // again from it.
        if self.session.handed_over() != handed && !self.session.compiles_awaited() {
            self.session.take_answered_older();
            result = self.answer(method, kept.clone());
        }

        // An older compile answered: the client fetches again once the new one is in.
        if self.session.take_answered_older() && self.asks_again(method) {
            self.refresh_when_landed = true;
        }
        // It needed a compile a worker now has: answered again once that is done.
        else if self.session.handed_over() != handed && self.session.compiles_awaited() {
            self.parked.push((id, method.to_owned(), kept));
            return Ok(Vec::new());
        }

        self.remember(id);
        let (mut output, tail) = match result {
            Ok(Reply::Value(result)) => (
                vec![json!({ "jsonrpc": "2.0", "id": identifier, "result": result })],
                None,
            ),
            Ok(Reply::Raw(raw)) => (
                vec![],
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{identifier},\"result\":{raw}}}"
                )),
            ),
            Err((code, message)) => (vec![failure(identifier.clone(), code, &message)], None),
        };

        output.extend(self.shown_messages());

        match self.encode(output, tail) {
            // A response over the output cap is that request's error, not the end of the session.
            Err(ProtocolError::OutputLimit) => self.encode(
                vec![failure(identifier, ErrorCode::RequestFailed, OUTPUT_LIMIT)],
                None,
            ),
            other => other,
        }
    }

    fn handle_notification(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<Vec<String>, ProtocolError> {
        let notification = Notification::parse(method);

        match notification {
            Some(Notification::Cancel) => {
                let result = serde_json::from_value::<CancelParams>(params)
                    .map_err(|_| Error::InvalidEdit("invalid cancellation parameters"))
                    .and_then(|params| {
                        self.cancel_request(params.id.clone())?;
                        Ok(params.id)
                    });
                let answer = match result {
                    // A parked pull has no answer yet: the cancellation is it.
                    Ok(id) => self.unpark(&id).map(|id| {
                        failure(json!(id), ErrorCode::RequestCancelled, "Request cancelled")
                    }),
                    Err(e) => Some(log_error(&e.to_string())),
                };

                return self.encode(answer, None);
            }
            Some(Notification::Exit) => {
                let code = u8::from(self.lifecycle != Lifecycle::Shutdown);

                self.lifecycle = Lifecycle::Exited(code);

                return Ok(vec![]);
            }
            _ => {}
        }

        // What else the client says reads the documents: their parses come in first.
        if !matches!(
            notification,
            Some(Notification::DidOpen | Notification::DidChange | Notification::DidClose)
        ) {
            self.land_parses(true);
        }

        let result = self.guarded(method, |this| {
            debug_panic(method);
            this.notification(notification, params)
        });
        let mut output = match result {
            Ok(messages) => messages,
            // Nothing is logged before `initialize`.
            Err(_) if self.lifecycle == Lifecycle::New => vec![],
            Err((_, message)) => vec![log_error(&message).into()],
        };

        output.extend(json_messages(self.shown_messages()));

        match self.encode(output, None) {
            Err(ProtocolError::OutputLimit) => self.encode(vec![log_error(OUTPUT_LIMIT)], None),
            other => other,
        }
    }

    /// The answer to the request `method`, as a request is answered (see `set_answering`).
    fn answer(&mut self, method: &str, params: Value) -> Result<Reply, Failure> {
        let was = self.session.set_answering(true);
        let patient = self.session.set_patient(matches!(
            method,
            "textDocument/diagnostic" | "workspace/diagnostic"
        ));
        let result = self.guarded(method, |this| {
            debug_panic(method);
            this.request(method, params)
        });

        self.session.set_answering(was);
        self.session.set_patient(patient);
        result
    }

    /// Run `handler`. A panic in it is that message's error; the server and its documents live on.
    fn guarded<T>(
        &mut self,
        method: &str,
        handler: impl FnOnce(&mut Self) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(self))).unwrap_or_else(
            |payload| {
                let what = payload
                    .downcast_ref::<&str>()
                    .map(std::string::ToString::to_string)
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".into());

                eprintln!("jailsp: internal error in `{method}`: {what}");
                self.session.reset_caches();
                Err(fail(
                    ErrorCode::InternalError,
                    format!("Internal error in `{method}`: {what}"),
                ))
            },
        )
    }

    /// The session's messages for the user, as `window/showMessage` warnings, and its log lines
    /// as `window/logMessage` infos.
    fn shown_messages(&self) -> Vec<Value> {
        let logs = self.session.take_logs().into_iter().map(|message| {
            json!({
                "jsonrpc": "2.0",
                "method": "window/logMessage",
                "params": { "type": 3, "message": message },
            })
        });

        self.session
            .take_messages()
            .into_iter()
            .map(|message| {
                json!({
                    "jsonrpc": "2.0",
                    "method": "window/showMessage",
                    "params": { "type": 2, "message": message },
                })
            })
            .chain(logs)
            .chain(self.session.take_limit_notices())
            .chain(self.update_message.borrow_mut().take())
            .collect()
    }

    /// Marks the request `id` cancelled, so it is answered with `RequestCancelled` when it
    /// arrives. Does nothing for one already answered. Fails when `id` is not a valid request id.
    pub fn cancel_request(&mut self, id: RequestId) -> Result<(), Error> {
        if !valid_id(&id) {
            return Err(Error::InvalidEdit("invalid cancellation id"));
        }

        if self.completed.contains(&id) {
            return Ok(());
        }

        if self.cancelled.contains(&id) {
            return Ok(());
        }

        // A cancellation whose request never comes would sit here for good: the oldest goes.
        let limit = self.session.limits().cancelled_requests;

        if limit == 0 {
            return Ok(());
        }

        if self.cancelled.len() >= limit {
            self.cancelled.pop_front();
        }

        self.cancelled.push_back(id);
        Ok(())
    }

    /// Takes `id` out of the parked pulls, answered as cancelled.
    fn unpark(&mut self, id: &RequestId) -> Option<RequestId> {
        let at = self.parked.iter().position(|(parked, ..)| parked == id)?;
        let (id, ..) = self.parked.remove(at);

        self.cancelled.retain(|c| *c != id);
        self.remember(id.clone());
        Some(id)
    }

    fn remember(&mut self, id: RequestId) {
        let limit = self.session.limits().cancelled_requests;

        if limit == 0 {
            return;
        }

        if self.completed.len() >= limit {
            self.completed.pop_front();
        }

        self.completed.push_back(id);
    }

    /// `messages` that no request asked for. Over the output cap they are replaced by a log line:
    /// there is no request to fail, and the server keeps running.
    pub(super) fn encode_unprompted(
        &mut self,
        messages: impl IntoIterator<Item = impl Into<Message>>,
    ) -> Result<Vec<String>, ProtocolError> {
        let mut messages: Vec<Message> = messages.into_iter().map(Into::into).collect();

        // A step that compiled sends the limits it ran into with what it found: the client
        // may not send anything for a long while.
        messages.extend(json_messages(self.session.take_limit_notices()));

        match self.encode(messages, None) {
            Err(ProtocolError::OutputLimit) => self.encode(vec![log_error(OUTPUT_LIMIT)], None),
            other => other,
        }
    }

    /// The messages as JSON text, then `tail` (already text: the response to a large request).
    fn encode(
        &mut self,
        messages: impl IntoIterator<Item = impl Into<Message>>,
        tail: Option<String>,
    ) -> Result<Vec<String>, ProtocolError> {
        let mut out = vec![];
        let mut bytes = 0usize;
        // Whatever this message handled or this step did may have stored a snapshot.
        let outdated = if self.session.outdated_reports() {
            self.workspace_diagnostics_ready()
        } else {
            Vec::new()
        };
        let texts = messages
            .into_iter()
            .map(Into::into)
            .chain(outdated)
            .map(|message: Message| {
                message
                    .text()
                    .map_err(|e| ProtocolError::Serialization(e.to_string()))
            })
            .chain(tail.map(Ok));

        for text in texts {
            let text = text?;

            bytes = bytes
                .checked_add(text.len())
                .filter(|n| *n <= self.session.limits().output_bytes)
                .ok_or(ProtocolError::OutputLimit)?;
            out.push(text);
        }

        Ok(out)
    }

    pub(super) fn ensure_running(&self) -> Result<(), Failure> {
        match self.lifecycle {
            Lifecycle::Running => Ok(()),
            Lifecycle::New => Err(fail(
                ErrorCode::ServerNotInitialized,
                "Server is not initialized",
            )),
            Lifecycle::Shutdown | Lifecycle::Exited(_) => {
                Err(fail(ErrorCode::InvalidRequest, "Server has shut down"))
            }
        }
    }
}
