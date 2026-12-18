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
    /// memoryResident, memoryLimit, stdlib }`; `stdlib` is the folder the server reads the standard library from, as a URI, left out when it is not a folder; `memory` is the memory the server holds (its footprint: resident, compressed or swapped) and `memoryResident` what of it is in RAM now; `memoryLimit` is the cap `memory` counts against, each
    /// left out when unknown; `progress` is `{ finished, total, percentage }` of the indexing
    /// under way, left out otherwise. A change of `memory` or `memoryResident` alone is sent at most every three seconds. `checking` stays true until no background work is queued or running, the lints of closed files included, and `progress` counts programs through them.
    /// While the programs are being worked out the last list stands.
    pub fn program_status(&mut self) -> Result<Vec<String>, ProtocolError> {
        let Some(last) = &self.program_status else {
            return Ok(Vec::new());
        };
        // The lints of the programs' closed files are the last of the background work: busy
        // until the last program's are made, with no idle between one program and the next.
        let (linted, programs_total) = self.session.closed_lint_counts();
        let linting = linted < programs_total;
        let checking = self.session.scanning()
            || self.session.parsing()
            || self.publications_pending
            || self.lints_pending
            || self.session.indexing_pending()
            || self.session.compile_pending()
            || self.session.compiles_waiting()
            || linting
            || self.session.has_background_work()
            || self.session.closed_lints_pending();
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

        let working = self.session.indexing_pending() || linting;
        // Short work shows no percentage: the item waits until it has run for a while.
        let due = self
            .status_progress
            .due(working, working && self.session.index_is_cold());

        if self.session.indexing_pending() {
            let counts = self.session.indexing_counts();
            let diagnostics = self.session.indexing_diagnostics();

            if let Some(progress) = self.status_progress.status(counts, diagnostics)
                && due
            {
                now["progress"] = progress;
            }
        } else if linting {
            // The lint phase counts programs again, from none.
            if !self.linting_progress {
                self.status_progress.restart();
                self.linting_progress = true;
            }

            if let Some(progress) = self.status_progress.status((linted, programs_total), true)
                && due
            {
                now["progress"] = progress;
            }
        } else {
            self.linting_progress = false;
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
            last.remove("memoryResident");
            last.remove("memoryLimit");
        }

        let memory_due = self
            .program_status_at
            .is_none_or(|at| at.elapsed() >= MEMORY_INTERVAL);
        let memory = crate::memory::read();

        if let Some(memory) = memory.filter(|_| memory_due || last_other != now) {
            now["memory"] = json!(memory.footprint);
            now["memoryResident"] = json!(memory.resident);
        } else {
            for key in ["memory", "memoryResident"] {
                if let Some(old) = last.get(key) {
                    now[key] = old.clone();
                }
            }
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
