//! Notification handlers, publications and configuration.
use std::path::PathBuf;

use serde_json::{Value, json};

use super::JsonSession;
use super::helpers::{decode, domain, fail, file_document, folder_path, is_file_uri, uri};
use super::methods::{ErrorCode, Failure, Notification};
use super::params::{ChangeParams, OpenParams};
use super::wire::Message;
use crate::{Diagnostic, DocumentUri, Error, Stage};

impl JsonSession {
    pub(super) fn notification(
        &mut self,
        notification: Option<Notification>,
        params: Value,
    ) -> Result<Vec<Message>, Failure> {
        self.ensure_running()?;
        // Unknown notifications are ignored as required by JSON-RPC/LSP.
        let Some(notification) = notification else {
            return Ok(vec![]);
        };

        match notification {
            // `$/cancelRequest` and `exit` are handled before the lifecycle is checked.
            Notification::Initialized => {
                self.index_progress.initialized = true;
                self.session.enable_workspace_diagnostics();
                let mut messages = self.watch_registration();

                messages.extend(self.indexing_on_start());
                Ok(json_messages(messages))
            }
            Notification::Cancel | Notification::Exit => Ok(vec![]),
            Notification::DidOpen => self.did_open(params),
            Notification::DidChange => self.did_change(params),
            Notification::DidSave => {
                let Some(target) = file_document(params)? else {
                    return Ok(vec![]);
                };

                self.session.save(&target).map_err(domain)?;
                Ok(self.edited(crate::lints::is_config(&target)))
            }
            Notification::DidClose => self.did_close(params),
            Notification::DidChangeConfiguration => Ok(self.did_change_configuration(&params)),
            Notification::SetTrusted => {
                let Some(on) = params["trusted"].as_bool() else {
                    return Err(fail(
                        ErrorCode::InvalidParams,
                        "jai/setTrusted needs a boolean `trusted`",
                    ));
                };

                self.session.set_trusted(on);
                let mut messages = self.edited(true);

                if !self.pull_diagnostics {
                    messages.extend(self.workspace_diagnostics_ready());
                }

                Ok(messages)
            }
            Notification::ReloadPrograms => {
                let entry = match &params["uri"] {
                    Value::Null => None,
                    uri => Some(folder_path(uri).ok_or_else(|| {
                        fail(
                            ErrorCode::InvalidParams,
                            "jai/reloadPrograms needs a file `uri` or none",
                        )
                    })?),
                };

                self.session.reload_programs(entry.as_deref());
                Ok(self.edited(true))
            }
            Notification::UnloadProgram => {
                let Some(entry) = folder_path(&params["uri"]) else {
                    return Err(fail(
                        ErrorCode::InvalidParams,
                        "jai/unloadProgram needs a file `uri`",
                    ));
                };

                self.session.unload_program(&entry);
                Ok(self.edited(true))
            }
            Notification::SetIndexing => {
                let Some(indexing) = params["indexing"]
                    .as_str()
                    .and_then(crate::session::Indexing::parse)
                else {
                    return Err(fail(
                        ErrorCode::InvalidParams,
                        "jai/setIndexing needs `indexing`: \"all\", \"programs\" or \"open\"",
                    ));
                };

                self.choose_indexing(indexing);
                Ok(vec![])
            }
            Notification::DidChangeWorkspaceFolders => {
                self.did_change_workspace_folders(&params["event"]);
                Ok(vec![])
            }
            Notification::DidChangeWatchedFiles => {
                // Files changed on disk: 1 created, 2 changed, 3 deleted.
                for change in params["changes"].as_array().into_iter().flatten() {
                    if let Some(path) = folder_path(&change["uri"]) {
                        let changed = change["type"].as_u64() == Some(2);

                        self.session.saved_file_changed(&path, !changed);
                    }
                }

                Ok(json_messages(self.refresh()))
            }
        }
    }

    /// The publications after an edit, and a pull request when a settings file changed.
    pub(super) fn edited(&mut self, settings_touched: bool) -> Vec<Message> {
        let mut messages = self.publications();

        if settings_touched {
            messages.extend(json_messages(self.refresh()));
        }

        messages
    }

    fn did_open(&mut self, params: Value) -> Result<Vec<Message>, Failure> {
        let OpenParams {
            text_document: item,
        } = decode(params)?;
        let settings = item
            .uri
            .ends_with(&format!("/{}", jacket_config::FILE_NAME));

        if item.uri.starts_with("jai-generated:") {
            self.open_generated.insert(item.uri);

            return Ok(if self.pull_diagnostics {
                Vec::new()
            } else {
                self.generated_publications()
            });
        }

        if !is_file_uri(&item.uri) {
            // Untitled buffers and other schemes have no path to analyse.
            return Ok(vec![]);
        }

        let jai_file = item.uri.ends_with(".jai") || item.language_id.eq_ignore_ascii_case("jai");

        if !jai_file && !settings {
            return Err(fail(
                ErrorCode::InvalidParams,
                "Only Jai documents are supported",
            ));
        }

        let size = item.text.len();
        let target = uri(&item.uri)?;

        if let Err(error) = self.session.open(target, item.version, item.text) {
            // Never drop a document without telling the user.
            if let Error::Limit(what) = &error {
                self.session.notify(format!(
                    "jailsp did not open {} ({:.1} MiB): {what}. Its diagnostics, hover and completion are off.",
                    item.uri,
                    size as f64 / (1024.0 * 1024.0)
                ));
            }

            return Err(domain(error));
        }

        Ok(self.edited(settings))
    }

    fn did_change(&mut self, params: Value) -> Result<Vec<Message>, Failure> {
        let p: ChangeParams = decode(params)?;

        if !is_file_uri(&p.text_document.uri) {
            return Ok(vec![]);
        }

        let target = uri(&p.text_document.uri)?;
        let settings = crate::lints::is_config(&target);
        let changed = self
            .session
            .change(&target, p.text_document.version, &p.content_changes);

        if let Err(error) = changed {
            // A version the document is already past is a repeat; any other failure leaves the
            // client's text ahead of ours, so drop ours and wait for the file to be opened again.
            if matches!(error, Error::StaleVersion | Error::MissingDocument) {
                return Err(domain(error));
            }

            self.session.notify(format!(
                "jailsp could not apply an edit to {} ({error}) and closed it: its diagnostics, hover and completion are off until it is opened again.",
                p.text_document.uri
            ));
            let message = format!("textDocument/didChange failed: {error}");
            let _ = self.session.close(&target);
            let mut messages = vec![super::helpers::log_error(&message).into()];

            messages.extend(self.edited(settings));

            if !self.pull_diagnostics {
                messages.push(self.closed_publication(&target));
            }

            return Ok(messages);
        }

        if settings {
            // Typing changes what the file says is wrong with it, not what the Jai files show:
            // that waits for the save.
            if self.pull_diagnostics {
                return Ok(vec![]);
            }

            return Ok(Self::publication_messages(
                self.session
                    .config_publication(&target)
                    .into_iter()
                    .collect(),
            ));
        }

        Ok(self.edited(false))
    }

    fn did_close(&mut self, params: Value) -> Result<Vec<Message>, Failure> {
        if let Some(generated) = params["textDocument"]["uri"]
            .as_str()
            .filter(|uri| uri.starts_with("jai-generated:"))
        {
            let was_open = self.open_generated.remove(generated);

            return Ok(if was_open && !self.pull_diagnostics {
                vec![Message::Publish((generated.to_owned(), None, Vec::new()))]
            } else {
                Vec::new()
            });
        }

        let Some(closed) = file_document(params)? else {
            return Ok(vec![]);
        };

        self.session.close(&closed).map_err(domain)?;

        if self.pull_diagnostics {
            return Ok(
                if crate::lints::is_config(&closed)
                    || self.session.closed_workspace_diagnostics(&closed).is_some()
                {
                    json_messages(self.refresh())
                } else {
                    Vec::new()
                },
            );
        }

        let mut publications = self.publications();

        publications.push(self.closed_publication(&closed));
        Ok(publications)
    }

    fn closed_publication(&self, target: &crate::DocumentUri) -> Message {
        let diagnostics = self
            .session
            .closed_workspace_diagnostics(target)
            .unwrap_or_default();

        Message::Publish((target.as_str().to_owned(), None, diagnostics))
    }

    fn did_change_configuration(&mut self, params: &Value) -> Vec<Message> {
        let settings = &params["settings"]["jai"];
        let trusted = self.session.trusted();
        let lenses = (
            self.session.test_lenses_enabled(),
            self.session.run_lenses_enabled(),
        );
        let limits = self.session.check_limits;

        self.configure(settings);

        if let Some(on) = settings["trusted"].as_bool() {
            self.session.set_trusted(on);
        }

        // Trust decides what the compile may run, so every document's diagnostics change.
        let mut messages =
            if trusted == self.session.trusted() && limits == self.session.check_limits {
                Vec::new()
            } else {
                self.publications()
            };

        messages.extend(json_messages(self.refresh()));

        if trusted != self.session.trusted() && !self.pull_diagnostics {
            messages.extend(self.workspace_diagnostics_ready());
        }

        if lenses
            != (
                self.session.test_lenses_enabled(),
                self.session.run_lenses_enabled(),
            )
        {
            messages.extend(self.code_lens_refresh().map(Message::Json));
        }

        messages
    }

    fn did_change_workspace_folders(&mut self, event: &Value) {
        let folders = |key: &str| -> Vec<PathBuf> {
            event[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| folder_path(&f["uri"]))
                .collect()
        };
        let removed = folders("removed");
        let mut kept: Vec<PathBuf> = self
            .session
            .workspace_folders
            .iter()
            .filter(|f| !removed.contains(f))
            .cloned()
            .collect();

        kept.extend(folders("added"));
        self.session.set_workspace_folders(kept);
    }

    /// How much of the check a pull is answered with: without the lints until those of the last
    /// edit are found, which the idle step then does and asks the client to pull again. The
    /// compile's errors are not held back by the slower lints, as when they are pushed.
    pub(super) fn pull_stage(&mut self) -> Stage {
        if !self.lints_stale {
            return Stage::Live;
        }

        self.lints_pending = true;
        Stage::Compile
    }

    /// The version and diagnostics of `target` for a pull (none for a document that is not open).
    pub(super) fn pulled(
        &self,
        target: &DocumentUri,
        stage: Stage,
    ) -> Result<(Option<i32>, Vec<Diagnostic>), Failure> {
        let version = self.session.version(target).ok();

        match self.session.diagnostics_at(target, stage) {
            Ok(diagnostics) => Ok((version, diagnostics)),
            // A document that is not open has nothing to show.
            Err(Error::MissingDocument) => Ok((version, Vec::new())),
            Err(error) => Err(domain(error)),
        }
    }

    /// The registration of the files the server follows on disk (sources and settings), for a
    /// client that lets it: without notifications a file changed behind the server's back is
    /// only noticed by what re-reads it.
    fn watch_registration(&self) -> Vec<Value> {
        if !self.watch_files {
            return Vec::new();
        }

        vec![json!({
            "jsonrpc": "2.0",
            "id": "jai-watch-files",
            "method": "client/registerCapability",
            "params": {"registrations": [{
                "id": "jai-watch-files",
                "method": "workspace/didChangeWatchedFiles",
                "registerOptions": {"watchers": [
                    {"globPattern": "**/*.jai"},
                    {"globPattern": format!("**/{}", jacket_config::FILE_NAME)},
                ]},
            }]},
        })]
    }

    /// A request for the client to pull again, when it supports being asked: settings files
    /// changed the diagnostics of documents that did not.
    pub(super) fn refresh(&mut self) -> Vec<Value> {
        if !self.refresh_diagnostics {
            return Vec::new();
        }

        self.refresh_request("workspace/diagnostic/refresh")
            .into_iter()
            .collect()
    }

    fn publications(&mut self) -> Vec<Message> {
        if self.pull_diagnostics {
            // Nothing is pushed: the client fetches what an edit changed once the check of it
            // is in, in the open file and the others.
            self.refresh_when_landed = true;
            self.lints_stale = true;

            return Vec::new();
        }

        if self.defer_publications {
            self.publications_pending = true;
            return Vec::new();
        }

        self.session.land_parses(true);
        self.publications_now()
    }

    pub(super) fn publications_now(&self) -> Vec<Message> {
        let mut messages = Self::publication_messages(self.session.publications());

        messages.extend(self.generated_publications());
        messages
    }

    /// The diagnostics of each open `jai-generated:` document, as its program last checked it.
    fn generated_publications(&self) -> Vec<Message> {
        self.open_generated
            .iter()
            .filter_map(|uri| {
                let diagnostics = self.session.generated_diagnostics(uri)?;

                Some(Message::Publish((uri.clone(), None, diagnostics)))
            })
            .collect()
    }

    pub(super) fn publication_messages(
        publications: Vec<(String, i32, Vec<crate::model::Diagnostic>)>,
    ) -> Vec<Message> {
        publications
            .into_iter()
            .map(|(uri, version, diagnostics)| Message::Publish((uri, Some(version), diagnostics)))
            .collect()
    }

    /// Publish what changed when the program `root`'s snapshot did (its lints came), or ask a
    /// pulling client to fetch it.
    pub(super) fn program_diagnostics_ready(&mut self, root: &std::path::Path) -> Vec<Message> {
        if self.pull_diagnostics {
            return json_messages(self.refresh());
        }

        self.session
            .program_reports(root)
            .into_iter()
            .map(|report| {
                self.workspace_published.insert(report.0.clone());
                Message::Publish(report)
            })
            .collect()
    }

    /// Publish one completed workspace snapshot, or ask a pulling client to fetch it.
    pub(super) fn workspace_diagnostics_ready(&mut self) -> Vec<Message> {
        if self.pull_diagnostics {
            return json_messages(self.refresh());
        }

        let Some(reports) = self.session.workspace_reports() else {
            return Vec::new();
        };
        let current = reports.iter().map(|(uri, ..)| uri.clone()).collect();
        let mut messages: Vec<_> = reports.into_iter().map(Message::Publish).collect();

        for removed in self.workspace_published.difference(&current) {
            if uri(removed).is_ok_and(|u| self.session.version(&u).is_err()) {
                messages.push(Message::Publish((removed.clone(), None, Vec::new())));
            }
        }

        self.workspace_published = current;
        messages
    }

    /// Apply the settings in `settings` (`initializationOptions`, or the `jai` section of
    /// `workspace/didChangeConfiguration`): `{ "completion": { "autoImport": false,
    /// "callSnippets": "fillArguments" }, "formatter": { "path": "/opt/jacket/jaifmt" }, "compileTime": { "evaluationBudget": 100000000,
    /// "checkTimeLimit": 0 } }`. A setting the client leaves out keeps its default.
    pub(super) fn configure(&mut self, settings: &Value) {
        if let Some(on) = settings["completion"]["autoImport"].as_bool() {
            self.session.set_auto_import(on);
        }

        self.configure_indexing(settings);

        if let Some(on) = settings["tests"]["codeLens"].as_bool() {
            self.session.set_test_lenses(on);
        }

        if let Some(on) = settings["codeLens"]["run"].as_bool() {
            self.session.set_run_lenses(on);
        }

        if let Some(path) = settings["formatter"]["path"].as_str() {
            let path = (!path.is_empty()).then(|| PathBuf::from(path));

            self.session.set_formatter_path(path);
        }

        if let Some(lines) = settings["inlayHints"]["closingBraceMinLines"].as_u64() {
            self.session.set_closing_brace_min_lines(lines as usize);
        }

        let compile_time = &settings["compileTime"];

        if let Some(blocks) = compile_time["evaluationBudget"].as_u64() {
            self.session.set_evaluation_budget(blocks);
        }

        if let Some(seconds) = compile_time["checkTimeLimit"].as_f64() {
            self.session.set_check_time_limit(seconds);
        }

        if let Some(blocks) = compile_time["costLensSteps"].as_u64() {
            self.session.set_cost_lens_steps(blocks);
        }

        if let Some(on) = compile_time["runInEditor"].as_bool() {
            self.session.set_run_in_editor(on);
        }

        if let Some(on) = compile_time["limitNotices"].as_bool() {
            self.session.set_limit_notices(on);
        }

        if let Some(mode) = settings["completion"]["callSnippets"]
            .as_str()
            .and_then(crate::call_snippets::CallSnippets::parse)
        {
            self.session.set_call_snippets(mode);
        }
    }
}

/// Messages made as JSON values.
pub(super) fn json_messages(values: Vec<Value>) -> Vec<Message> {
    values.into_iter().map(Message::Json).collect()
}
