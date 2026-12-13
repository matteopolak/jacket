//! The `jai/programs` notification: whether the server is checking, the workspace's programs
//! and which are checked while nobody asks (`indexing`), for a client to show (the VS Code
//! status bar).
use serde_json::{Value, json};

use super::{JsonSession, ProtocolError};

impl JsonSession {
    /// A `jai/programs` notification when what it says changed since the last, for a client
    /// that asked for them: `{ checking, programs: [{ uri, unloaded }], indexing }`. While the programs
    /// are being worked out the last list stands.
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
        let now = json!({
            "checking": checking,
            "programs": programs,
            "indexing": self.session.indexing().name(),
        });

        if *last == now {
            return Ok(Vec::new());
        }

        self.program_status = Some(now.clone());
        self.encode_unprompted([json!({
            "jsonrpc": "2.0",
            "method": "jai/programs",
            "params": now,
        })])
    }
}
