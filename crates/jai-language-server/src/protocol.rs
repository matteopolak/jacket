//! Standard JSON parsing belongs at this portable boundary, not in source analysis.
mod handling;
mod helpers;
mod indexing;
mod methods;
mod notifications;
mod params;
mod programs;
mod progress;
mod request_id;
mod requests;
mod steps;
pub use self::steps::current_step;
pub(crate) use self::steps::phase;
mod wire;

use std::collections::VecDeque;

pub use self::helpers::{message_too_large, oversized_replies};
pub use self::request_id::RequestId;
use crate::{MarkupKind, Session, Stage};

/// Why a message got no answer at all: the transport should report it, not reply.
#[derive(Clone, Debug)]
pub enum ProtocolError {
    MessageLimit,
    OutputLimit,
    Serialization(String),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MessageLimit => f.write_str("LSP message byte limit exceeded"),
            Self::OutputLimit => f.write_str("LSP response byte limit exceeded"),
            Self::Serialization(e) => f.write_str(e),
        }
    }
}


impl std::error::Error for ProtocolError {
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    New,
    Running,
    Shutdown,
    Exited(u8),
}

/// A language server over JSON-RPC messages: text in, the answers as text out, with no
/// transport of its own (see [`framing`](crate::framing) for `Content-Length` framing).
///
/// It owns a [`Session`] and the protocol's lifecycle (`initialize`, `shutdown`, `exit`),
/// cancellation and the requests the server makes of the client.
pub struct JsonSession {
    session: Session,
    lifecycle: Lifecycle,
    cancelled: VecDeque<RequestId>,
    completed: VecDeque<RequestId>,
    /// Requests that need what a thread has not finished (a compile on a worker, the scans of
    /// the workspace's files): answered once it is (`compiles_landed`), instead of with a
    /// cancellation the client asks again after at once.
    parked: Vec<(RequestId, String, serde_json::Value)>,
    /// One of `parked` waits for the workspace's files to be scanned (`Session::scanning`).
    waiting_for_scan: bool,
    /// Markdown when the client listed it in `textDocument.hover.contentFormat`.
    hover_kind: MarkupKind,
    /// Markdown when the client listed it in the signature help `documentationFormat`.
    signature_kind: MarkupKind,
    /// The client pulls diagnostics (`textDocument/diagnostic`): none are pushed to it.
    pull_diagnostics: bool,
    /// A pull may carry the reports of the other open documents (`relatedDocumentSupport`).
    related_documents: bool,
    /// The revision and stage whose reports of every open document a pull has carried, so
    /// the pulls after it need not make them again. `None` when the answers may have moved.
    related_sent: Option<(u64, Stage)>,
    /// It can also be told to pull again (`workspace/diagnostic/refresh`).
    refresh_diagnostics: bool,
    refreshes: u64,
    /// The client lets the server register watchers for files (`workspace/didChangeWatchedFiles`).
    watch_files: bool,
    /// Refresh requests sent and not yet answered, by request id, with their method.
    refresh_outstanding: std::collections::BTreeMap<String, &'static str>,
    /// Methods asked for again while one was outstanding: sent once when it is answered.
    refresh_dirty: std::collections::BTreeSet<&'static str>,
    /// The client can be told to ask for code lenses again (`workspace/codeLens/refresh`).
    refresh_code_lenses: bool,
    /// And for inlay hints and semantic tokens (`workspace/inlayHint/refresh`,
    /// `workspace/semanticTokens/refresh`): they are answered without a compile while edits
    /// are typed, and asked for again when one has been made.
    refresh_inlay_hints: bool,
    refresh_semantic_tokens: bool,
    /// The last semantic tokens sent for each document, by result id, so a `delta` request
    /// answers with what changed.
    token_results: std::collections::BTreeMap<String, (u64, Vec<u32>)>,
    /// Background work changed polymorph summaries since lenses were last refreshed.
    lenses_changed: bool,
    /// A request was answered from an older compile while the new one was on a worker: the
    /// client is asked to fetch its decorations again once it lands.
    refresh_when_landed: bool,
    /// An edit since the lints were last found: a pull is answered with the compile's
    /// diagnostics, and the client is asked to pull again once the lints are in.
    lints_stale: bool,
    /// Diagnostics are pushed by `flush_publications`, not with the answer to each edit.
    defer_publications: bool,
    /// An edit since the last flush has diagnostics to publish.
    publications_pending: bool,
    /// The compile's diagnostics were published and the lints (the rest of the check) were not.
    lints_pending: bool,
    index_progress: progress::IndexProgress,
    /// The indexing counts as `jai/programs` reports them, kept apart so they move forward
    /// whether or not the client shows work-done progress.
    status_progress: progress::IndexProgress,
    /// Whether `status_progress` counts the lints of closed files rather than the indexing.
    linting_progress: bool,
    workspace_published: std::collections::BTreeSet<String>,
    /// The `jai-generated:` documents the client has open, which a push client is sent the
    /// diagnostics of.
    open_generated: std::collections::BTreeSet<String>,
    /// Asked once, when the client initializes: is there a newer release than this server?
    update_check: Option<Box<dyn Fn() -> Option<UpdateAvailable>>>,
    /// The message about a newer release, waiting to go out after the `initialize` answer.
    update_message: std::cell::RefCell<Option<serde_json::Value>>,
    /// How long each step of the loop took (`jai/stats`).
    steps: steps::Steps,
    /// The last `jai/programs` notification's parameters, for a client that asked for them
    /// (`initializationOptions.programStatus`); `None` for any other.
    program_status: Option<serde_json::Value>,
    /// When `program_status` was last sent.
    program_status_at: Option<std::time::Instant>,
    /// The `indexing` setting last sent. While set, it decided which programs are checked
    /// rather than the user's choice for the project (see `indexing.rs`).
    indexing_setting: Option<crate::session::Indexing>,
}

/// A newer release than the running server, as `update_check` reports it. Both are versions such
/// as `0.43.0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateAvailable {
    pub latest: String,
    pub current: String,
}

impl UpdateAvailable {
    /// What the user is told: "jacket 0.43.0 is available (you have 0.42.0); run
    /// `jacket upgrade`".
    pub fn message(&self) -> String {
        jacket_config::update::notice_text(&self.latest, &self.current)
    }
}


#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::methods::{Notification, Request};
    use crate::SemanticTokenKind;

    #[test]
    fn token_types_are_listed_in_wire_order() {
        for (index, kind) in SemanticTokenKind::ALL.iter().enumerate() {
            assert_eq!(*kind as usize, index, "{kind:?} is out of legend order");
        }

        let names: BTreeSet<&str> = SemanticTokenKind::ALL.iter().map(|k| k.name()).collect();

        assert_eq!(names.len(), SemanticTokenKind::ALL.len());
    }

    #[test]
    fn method_tables_have_no_duplicates() {
        let requests: BTreeSet<&str> = Request::METHODS.iter().map(|(name, _)| *name).collect();

        assert_eq!(requests.len(), Request::METHODS.len());
        let notifications: BTreeSet<&str> = Notification::METHODS
            .iter()
            .map(|(name, _)| *name)
            .collect();

        assert_eq!(notifications.len(), Notification::METHODS.len());
        assert!(requests.is_disjoint(&notifications));
    }

    fn lean_environment() -> crate::Environment {
        crate::Environment {
            services: None,
            fs: std::sync::Arc::new(jaic::sema::NativeFs),
            options: std::sync::Arc::new(|_| {
                let mut options = jaic::sema::Options::host();

                options.runtime_support = false;
                options.stack_trace = false;
                options
            }),
        }
    }

    #[test]
    fn duplicate_workspace_folders_are_kept_once() {
        let mut session = super::JsonSession::new(crate::Limits::default(), lean_environment());
        let init = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "workspaceFolders": [
                { "uri": "file:///w", "name": "w" },
                { "uri": "file://localhost/w", "name": "w2" },
            ] },
        });

        session.handle_json(&init.to_string()).unwrap();
        assert_eq!(session.session().workspace_folders.len(), 1);
    }
}
