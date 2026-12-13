//! The `jai/programs` notification: whether the server is checking, the workspace's programs
//! and which are checked while nobody asks (`indexing`), for a client to show (the VS Code
//! status bar).
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{JsonSession, ProtocolError};

/// How long a change of `memory` alone waits before it is sent again.
const MEMORY_INTERVAL: Duration = Duration::from_secs(3);

impl JsonSession {
    /// A `jai/programs` notification when what it says changed since the last, for a client
    /// that asked for them: `{ checking, programs: [{ uri, unloaded }], indexing, memory,
    /// memoryLimit, stdlib }`; `stdlib` is the folder the server reads the standard library from, as a URI, left out when it is not a folder; `memory` is the server's resident bytes and `memoryLimit` its cap, each
    /// left out when unknown; `progress` is `{ finished, total, percentage }` of the indexing
    /// under way, left out otherwise. A change of `memory` alone is sent at most every three seconds.
    /// While the programs are being worked out the last list stands.
    pub fn program_status(&mut self) -> Result<Vec<String>, ProtocolError> {
        let Some(last) = &self.program_status else {
            return Ok(Vec::new());
        };
        let checking = self.publications_pending
            || self.lints_pending
            || self.session.indexing_pending()
            || self.session.compile_pending()
            || self.session.compiles_waiting();
        let programs = match self.session.programs() {
            Some(programs) => Value::from(
                programs
                    .into_iter()
                    .filter_map(|(entry, unloaded)| {
                        let uri = self.session.client_uri(&entry)?;

                        Some(json!({ "uri": uri.as_str(), "unloaded": unloaded }))
                    })
                    .collect::<Vec<_>>(),
            ),
            None => last.get("programs").cloned().unwrap_or_else(|| json!([])),
        };
        let mut now = json!({
            "checking": checking,
            "programs": programs,
            "indexing": self.session.indexing().name(),
        });

        if self.session.indexing_pending() {
            let (finished, total) = self.session.indexing_counts();

            if let Some(progress) = self.status_progress.status(finished, total) {
                now["progress"] = progress;
            }
        } else {
            self.status_progress.restart();

            // Work-done progress forgets the counts when it ends; without it, nothing else does.
            if !self.index_progress.supported {
                self.session.reset_indexing_counts();
            }
        }

        let stdlib = jaic::default_stdlib_dir();

        if stdlib.is_dir()
            && let Some(uri) = self.session.client_uri(&stdlib)
        {
            now["stdlib"] = json!(uri.as_str());
        }

        let mut last_other = last.clone();

        if let Some(last) = last_other.as_object_mut() {
            last.remove("memory");
            last.remove("memoryLimit");
        }

        let memory_due = self
            .program_status_at
            .is_none_or(|at| at.elapsed() >= MEMORY_INTERVAL);
        let memory = crate::resident::resident_bytes();

        if let Some(memory) = memory.filter(|_| memory_due || last_other != now) {
            now["memory"] = json!(memory);
        } else if let Some(memory) = last.get("memory") {
            now["memory"] = memory.clone();
        }

        if let Some(limit) = jaic::memory_limit::limit() {
            now["memoryLimit"] = json!(limit);
        }

        if *last == now {
            return Ok(Vec::new());
        }

        self.program_status_at = Some(Instant::now());
        self.program_status = Some(now.clone());
        self.encode_unprompted([json!({
            "jsonrpc": "2.0",
            "method": "jai/programs",
            "params": now,
        })])
    }
}
