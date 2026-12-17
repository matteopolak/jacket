//! The server under test: a `JsonSession` over a workspace folder with the client's side of the
//! work-done handshake, and the idle loop that settles it.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use jai_language_server::{CompileRecord, DocumentUri, JsonSession, Limits};
use serde_json::{Value, json};

use crate::typing_files::native_environment;

pub(super) fn uri_of(path: &Path) -> String {
    DocumentUri::from_path(path)
        .expect("uri")
        .as_str()
        .to_string()
}

/// The progress the client saw during one stretch of indexing.
#[derive(Default)]
pub(super) struct Progress {
    pub(super) values: Vec<Value>,
    /// Steps taken by the idle loop.
    pub(super) steps: usize,
    /// Longest gap between advances of the counts, seconds, with the compile seconds in it.
    pub(super) gaps: Vec<(f64, f64, usize)>,
}

/// A server over a workspace folder, with the client's side of the work-done handshake.
pub(super) struct Server {
    pub(super) json: JsonSession,
    pub(super) next_id: u64,
    pub(super) workers: bool,
}

impl Server {
    pub(super) fn start(folder: &Path, stdlib: &Path, trusted: bool, workers: bool) -> Self {
        let mut json =
            JsonSession::new(Limits::default(), native_environment(stdlib.to_path_buf()));

        json.set_trusted(trusted);
        json.record_compile_log(true);

        if workers {
            json.compile_on_workers(Arc::new(|| {}));
        }

        let mut server = Self {
            json,
            next_id: 10,
            workers,
        };

        server.send(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"window": {"workDoneProgress": true},
                             "textDocument": {"diagnostic": {}}},
            "initializationOptions": {"programStatus": true},
            "workspaceFolders": [{"uri": uri_of(folder), "name": "w"}]}}),
        );
        server.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
        server
    }

    pub(super) fn send(&mut self, message: &Value) -> Vec<Value> {
        self.json
            .handle_json(&message.to_string())
            .unwrap_or_else(|e| panic!("{e:?}"))
            .iter()
            .map(|m| serde_json::from_str(m).expect("json"))
            .collect()
    }

    pub(super) fn notify(&mut self, method: &str, params: Value) -> Vec<Value> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    pub(super) fn open(&mut self, path: &Path, version: i32, text: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri_of(path), "languageId": "jai",
                                    "version": version, "text": text}}),
        )
    }

    pub(super) fn change(&mut self, path: &Path, version: i32, text: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri_of(path), "version": version},
                   "contentChanges": [{"text": text}]}),
        )
    }

    pub(super) fn watched(&mut self, path: &Path, kind: u32) -> Vec<Value> {
        self.notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri_of(path), "type": kind}]}),
        )
    }

    pub(super) fn log(&self) -> Vec<CompileRecord> {
        self.json.session().compile_log()
    }

    /// The files each program has read so far, lazy reads after the compile included.
    pub(super) fn files_read(&self) -> Vec<jai_language_server::ProgramReads> {
        self.json.session().files_read()
    }

    pub(super) fn roots(&self) -> Option<Vec<PathBuf>> {
        Some(
            self.json
                .session()
                .programs()?
                .into_iter()
                .map(|(p, _)| p)
                .collect(),
        )
    }

    /// Runs the transport's idle loop until nothing is pending, answering the progress handshake.
    /// `Err` names a stuck state.
    pub(super) fn settle(&mut self, cap: usize) -> Result<Progress, String> {
        let mut progress = Progress::default();
        let mut idle = 0;
        let mut last_counts = (0, 0);
        let mut last_at = Instant::now();
        let mut last_log = self.log().len();

        // With workers the loop also spins while they compile.
        let cap = if self.workers {
            cap * 100
        } else {
            cap
        };

        for _ in 0..cap {
            let landed = self.json.compiles_landed().map_err(|e| format!("{e:?}"))?;
            let waiting =
                self.json.compiles_waiting() || self.json.scanning() || self.json.parsing();

            for message in landed {
                let message: Value = serde_json::from_str(&message).expect("json");

                if message["method"] == "$/progress" {
                    progress.values.push(message["params"]["value"].clone());
                }
            }

            let working = self.json.indexing_pending();
            let (awaiting, out) = self
                .json
                .indexing_progress(working)
                .map_err(|e| format!("{e:?}"))?;

            for message in out {
                let message: Value = serde_json::from_str(&message).expect("json");

                if message["method"] == "window/workDoneProgress/create" {
                    self.send(&json!({"jsonrpc": "2.0", "id": message["id"], "result": null}));
                } else if message["method"] == "$/progress" {
                    progress.values.push(message["params"]["value"].clone());
                }
            }

            if awaiting {
                continue;
            }

            let work = self.json.has_background_work();

            if !working && !work && !waiting {
                return Ok(progress);
            }

            if !work && waiting {
                // The workers are compiling: the loop has nothing else to do but wait for them.
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }

            if !work {
                idle += 1;

                if idle > 3 {
                    return Err("indexing is pending but there is no work to do".into());
                }

                continue;
            }

            idle = 0;
            progress.steps += 1;
            self.json.background_work().map_err(|e| format!("{e:?}"))?;
            let counts = self.json.session().indexing_counts();

            if counts != last_counts {
                let now = self.log();
                let spent: f64 = now[last_log.min(now.len())..]
                    .iter()
                    .map(|r| r.seconds)
                    .sum();

                progress.gaps.push((
                    last_at.elapsed().as_secs_f64(),
                    spent,
                    now.len().saturating_sub(last_log),
                ));
                last_counts = counts;
                last_at = Instant::now();
                last_log = now.len();
            }
        }

        Err(format!("indexing did not finish in {cap} steps"))
    }

    /// Every file's errors, as `workspace/diagnostic` reports them.
    pub(super) fn errors(&mut self) -> BTreeMap<String, Vec<String>> {
        self.next_id += 1;
        let reply = self.send(&json!({"jsonrpc": "2.0", "id": self.next_id,
            "method": "workspace/diagnostic", "params": {"previousResultIds": []}}));
        let mut out = BTreeMap::new();

        for item in reply
            .iter()
            .filter_map(|r| r["result"]["items"].as_array())
            .flatten()
        {
            let mut errors: Vec<String> = item["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| d["severity"] == 1)
                .map(|d| format!("{} {}", d["range"]["start"], d["message"]))
                .collect();

            errors.sort();

            if !errors.is_empty() {
                out.insert(item["uri"].as_str().unwrap_or("").to_string(), errors);
            }
        }

        out
    }
}
