//! Request handlers.
use std::path::PathBuf;

use serde_json::{Value, json};

use super::helpers::{array, at, decode, document, domain, fail, folder_path, internal, uri};
use super::methods::{ErrorCode, Failure, Reply, Request, ServerCommand};
use super::params::{
    CodeActionParams, CommandParams, DiagnosticParams, DocumentIdentifier, HierarchyParams,
    OnTypeParams, RangeParams, ReferenceParams, RenameParams, SelectionParams,
    WorkspaceDiagnosticParams, WorkspaceSymbolParams,
};
use super::wire::{
    capabilities, code_action_wire, code_lens_wire, document_report, edit_wire, encode_symbols,
    expansion_wire, folding_wire, hierarchy_call_wire, hierarchy_item_wire, hover_kind, hover_wire,
    inlay_wire, locations_wire, selection_wire, semantic_tokens_wire, signature_kind,
    signature_wire, symbol_information_wire, token_edit, workspace_edit_wire,
};
use super::{JsonSession, Lifecycle};
use crate::completion_wire::CompletionWire;
use crate::{DocumentUri, Stage};

impl JsonSession {
    pub(super) fn request(&mut self, method: &str, params: Value) -> Result<Reply, Failure> {
        let request = Request::parse(method);

        if request != Some(Request::Initialize) {
            self.ensure_running()?;
        }

        let request = request
            .filter(|r| self.pull_diagnostics || !r.pulls_diagnostics())
            .ok_or_else(|| fail(ErrorCode::MethodNotFound, "Method not supported"))?;

        if !request.serves_config()
            && let Some(target) = params["textDocument"]["uri"].as_str()
            && uri(target).is_ok_and(|target| crate::lints::is_config(&target))
        {
            return Ok(Reply::Value(Value::Null));
        }

        let result = match request {
            Request::Initialize => self.initialize(params)?,
            Request::Shutdown => {
                self.lifecycle = Lifecycle::Shutdown;
                Value::Null
            }
            Request::SemanticTokens => return self.semantic_tokens(params),
            Request::SemanticTokensRange => return self.semantic_tokens_range(params),
            Request::SemanticTokensDelta => return self.semantic_tokens_delta(params),
            Request::DocumentSymbol => return self.document_symbols(params),
            Request::Hover => {
                let (document, position) = at(params)?;
                let hover = self.session.hover_as(&document, position, self.hover_kind);

                hover
                    .map_err(domain)?
                    .as_ref()
                    .map_or(Value::Null, hover_wire)
            }
            Request::Completion => {
                let (document, position) = at(params)?;
                let list = self
                    .session
                    .completion(&document, position)
                    .map_err(domain)?;
                let text = serde_json::to_string(&CompletionWire(&list)).map_err(internal)?;

                return Ok(Reply::Raw(text));
            }
            Request::CompletionResolve => self.resolve_completion(params),
            Request::Definition => {
                let (document, position) = at(params)?;

                locations_wire(
                    &self
                        .session
                        .definition(&document, position)
                        .map_err(domain)?,
                )
            }
            Request::TypeDefinition => {
                let (document, position) = at(params)?;
                let found = self.session.type_definition(&document, position);

                locations_wire(&found.map_err(domain)?)
            }
            Request::LinkedEditingRange => {
                let (document, position) = at(params)?;
                let ranges = self
                    .session
                    .linked_editing_ranges(&document, position)
                    .map_err(domain)?;

                if ranges.is_empty() {
                    Value::Null
                } else {
                    json!({ "ranges": ranges, "wordPattern": "[A-Za-z_][A-Za-z0-9_]*" })
                }
            }
            Request::PrepareTypeHierarchy => {
                let (document, position) = at(params)?;
                let items = self.session.prepare_type_hierarchy(&document, position);

                match items.map_err(domain)? {
                    items if items.is_empty() => Value::Null,
                    items => array(&items, hierarchy_item_wire),
                }
            }
            Request::Supertypes => {
                let p: HierarchyParams = decode(params)?;
                let items = self.session.supertypes(&p.item.into_type());

                array(&items.map_err(domain)?, hierarchy_item_wire)
            }
            Request::Subtypes => {
                let p: HierarchyParams = decode(params)?;
                let items = self.session.subtypes(&p.item.into_type());

                array(&items.map_err(domain)?, hierarchy_item_wire)
            }
            Request::Declaration => {
                let (document, position) = at(params)?;
                let found = self.session.declaration(&document, position);

                locations_wire(&found.map_err(domain)?)
            }
            Request::Implementation => {
                let (document, position) = at(params)?;
                let found = self.session.implementation(&document, position);

                locations_wire(&found.map_err(domain)?)
            }
            Request::Formatting => {
                let edits = self.session.format(&document(params)?, None);
                array(&edits.map_err(domain)?, edit_wire)
            }
            Request::RangeFormatting => {
                let p: RangeParams = decode(params)?;
                let edits = self
                    .session
                    .format(&uri(&p.text_document.uri)?, Some(p.range));

                array(&edits.map_err(domain)?, edit_wire)
            }
            Request::OnTypeFormatting => self.format_on_type(params)?,
            Request::References => {
                let p: ReferenceParams = decode(params)?;
                let declaration = p.context.is_none_or(|c| c.include_declaration);
                let document = uri(&p.text_document.uri)?;
                let found = self.session.references(&document, p.position, declaration);

                locations_wire(&found.map_err(domain)?)
            }
            Request::PrepareRename => {
                let (document, position) = at(params)?;
                let range = self.session.prepare_rename(&document, position);

                range
                    .map_err(domain)?
                    .map_or(Value::Null, |range| json!(range))
            }
            Request::Rename => {
                let p: RenameParams = decode(params)?;
                let document = uri(&p.text_document.uri)?;
                let edits = self.session.rename(&document, p.position, &p.new_name);

                edits
                    .map_err(domain)?
                    .map_or(Value::Null, workspace_edit_wire)
            }
            Request::DocumentHighlight => {
                let (document, position) = at(params)?;
                let ranges = self.session.document_highlights(&document, position);

                array(
                    ranges.map_err(domain)?,
                    |range| json!({ "range": range, "kind": 1 }),
                )
            }
            Request::WorkspaceSymbol => {
                let p: WorkspaceSymbolParams = decode(params)?;

                array(
                    &self.session.workspace_symbols(&p.query),
                    symbol_information_wire,
                )
            }
            Request::DocumentLink => {
                let links = self.session.document_links(&document(params)?);

                array(
                    links.map_err(domain)?,
                    |(range, target)| json!({ "range": range, "target": target }),
                )
            }
            Request::FoldingRange => {
                let ranges = self.session.folding_ranges(&document(params)?);
                array(&ranges.map_err(domain)?, folding_wire)
            }
            Request::InlayHint => {
                let p: RangeParams = decode(params)?;
                let hints = self
                    .session
                    .inlay_hints(&uri(&p.text_document.uri)?, p.range);

                array(&hints.map_err(domain)?, inlay_wire)
            }
            Request::SignatureHelp => {
                let (document, position) = at(params)?;
                let kind = self.signature_kind;
                let help = self.session.signature_help_as(&document, position, kind);

                help.map_err(domain)?
                    .as_ref()
                    .map_or(Value::Null, |help| signature_wire(help, kind))
            }
            Request::CodeAction => self.code_actions(params)?,
            Request::PrepareCallHierarchy => {
                let (document, position) = at(params)?;
                let items = self.session.prepare_call_hierarchy(&document, position);

                match items.map_err(domain)? {
                    items if items.is_empty() => Value::Null,
                    items => array(&items, hierarchy_item_wire),
                }
            }
            Request::IncomingCalls => {
                let p: HierarchyParams = decode(params)?;
                let calls = self.session.incoming_calls(&p.item.into_item());

                array(&calls.map_err(domain)?, |c| hierarchy_call_wire(c, "from"))
            }
            Request::OutgoingCalls => {
                let p: HierarchyParams = decode(params)?;
                let calls = self.session.outgoing_calls(&p.item.into_item());

                array(&calls.map_err(domain)?, |c| hierarchy_call_wire(c, "to"))
            }
            Request::SelectionRange => {
                let p: SelectionParams = decode(params)?;
                let ranges = self
                    .session
                    .selection_ranges(&uri(&p.text_document.uri)?, &p.positions);

                array(&ranges.map_err(domain)?, selection_wire)
            }
            Request::CodeLens => {
                let lenses = self.session.code_lenses(&document(params)?);
                array(&lenses.map_err(domain)?, code_lens_wire)
            }
            Request::ExecuteCommand => self.execute_command(params)?,
            Request::Expansion => {
                let (document, position) = at(params)?;
                let expansion = self.session.expansion(&document, position);

                expansion
                    .map_err(domain)?
                    .as_ref()
                    .map_or(Value::Null, expansion_wire)
            }
            Request::DocumentDiagnostic => {
                let p: DiagnosticParams = decode(params)?;

                if p.text_document.uri.starts_with("jai-generated:") {
                    let diagnostics = self
                        .session
                        .generated_diagnostics(&p.text_document.uri)
                        .unwrap_or_default();

                    return Ok(Reply::Value(document_report(
                        &p.text_document.uri,
                        false,
                        None,
                        &diagnostics,
                        p.previous_result_id.as_deref(),
                    )));
                }

                let target = uri(&p.text_document.uri)?;
                let stage = self.pull_stage();
                let (version, diagnostics) = self.pulled(&target, stage)?;

                // The other open documents ride along, and a client reads them only from a full
                // report, so a pull that carries them is never answered `unchanged`.
                let related = self.related_reports(&target, stage);
                let previous = if related.is_some() {
                    None
                } else {
                    p.previous_result_id.as_deref()
                };
                let mut report =
                    document_report(target.as_str(), false, version, &diagnostics, previous);

                if let Some(related) = related {
                    report["relatedDocuments"] = related;
                }

                report
            }
            Request::WorkspaceDiagnostic => self.workspace_diagnostics(params)?,
            Request::Source => self.source(params)?,
            Request::Stats => self.stats(),
        };

        Ok(Reply::Value(result))
    }

    fn initialize(&mut self, params: Value) -> Result<Value, Failure> {
        if self.lifecycle != Lifecycle::New {
            return Err(fail(
                ErrorCode::InvalidRequest,
                "Server is already initialized",
            ));
        }

        if !params.is_object() && !params.is_null() {
            return Err(fail(
                ErrorCode::InvalidParams,
                "Initialize parameters must be an object",
            ));
        }

        self.lifecycle = Lifecycle::Running;
        self.index_progress.supported = params
            .pointer("/capabilities/window/workDoneProgress")
            .and_then(Value::as_bool)
            == Some(true);
        self.hover_kind = hover_kind(&params);
        self.signature_kind = signature_kind(&params);
        self.pull_diagnostics = params
            .pointer("/capabilities/textDocument/diagnostic")
            .is_some_and(Value::is_object);
        self.related_documents = self.pull_diagnostics
            && params
                .pointer("/capabilities/textDocument/diagnostic/relatedDocumentSupport")
                .and_then(Value::as_bool)
                == Some(true);
        // Helix writes the capability `workspace.diagnostic`, the specification `diagnostics`.
        self.refresh_diagnostics = self.pull_diagnostics
            && ["diagnostics", "diagnostic"].iter().any(|name| {
                params
                    .pointer(&format!("/capabilities/workspace/{name}/refreshSupport"))
                    .and_then(Value::as_bool)
                    == Some(true)
            });
        self.watch_files = params
            .pointer("/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration")
            .and_then(Value::as_bool)
            == Some(true);
        self.refresh_code_lenses = params
            .pointer("/capabilities/workspace/codeLens/refreshSupport")
            .and_then(Value::as_bool)
            == Some(true);
        let refreshes =
            |pointer: &str| params.pointer(pointer).and_then(Value::as_bool) == Some(true);

        self.refresh_inlay_hints = refreshes("/capabilities/workspace/inlayHint/refreshSupport");
        self.refresh_semantic_tokens =
            refreshes("/capabilities/workspace/semanticTokens/refreshSupport");
        self.session.set_snippet_support(
            params
                .pointer("/capabilities/textDocument/completion/completionItem/snippetSupport")
                .and_then(Value::as_bool)
                == Some(true),
        );
        self.session.set_snippet_edits(refreshes(
            "/capabilities/workspace/workspaceEdit/snippetEditSupport",
        ));
        self.program_status = (params["initializationOptions"]["programStatus"].as_bool()
            == Some(true))
        .then_some(Value::Null);

        // What the compiler counts is read for the progress a client shows.
        if self.index_progress.supported || self.program_status.is_some() {
            jaic::progress::observe(true);
        }

        self.configure(&params["initializationOptions"]);
        self.queue_update_message(&params["initializationOptions"]);

        // A server started untrusted (`--untrusted`) stays so unless the client grants
        // trust later; initialization options can only withhold it.
        if params["initializationOptions"]["trusted"].as_bool() == Some(false) {
            self.session.set_trusted(false);
        }

        let folders: Vec<PathBuf> = match params["workspaceFolders"].as_array() {
            Some(folders) => folders
                .iter()
                .filter_map(|f| folder_path(&f["uri"]))
                .collect(),
            None => folder_path(&params["rootUri"]).into_iter().collect(),
        };

        self.session.set_workspace_folders(folders);
        Ok(json!({
            "capabilities": capabilities(self.pull_diagnostics),
            "serverInfo": {
                "name": "jai-language-server",
                "version": env!("CARGO_PKG_VERSION"),
            },
        }))
    }

    /// The whole document's tokens, remembered under a new result id for `delta` requests.
    fn semantic_tokens(&mut self, params: Value) -> Result<Reply, Failure> {
        let document = document(params)?;
        let tokens = self.session.semantic_tokens(&document).map_err(domain)?;
        let data = semantic_tokens_wire(&tokens);

        drop(tokens);
        let id = self.remember_tokens(&document, &data);
        let data = serde_json::to_string(&data).map_err(internal)?;

        Ok(Reply::Raw(format!(
            "{{\"resultId\":\"{id}\",\"data\":{data}}}"
        )))
    }

    /// The tokens that start inside a range, encoded from the start of the document.
    fn semantic_tokens_range(&mut self, params: Value) -> Result<Reply, Failure> {
        let p: RangeParams = decode(params)?;
        let document = uri(&p.text_document.uri)?;
        let tokens = self
            .session
            .semantic_tokens_in(&document, p.range)
            .map_err(domain)?;
        let data = serde_json::to_string(&semantic_tokens_wire(&tokens)).map_err(internal)?;

        Ok(Reply::Raw(format!("{{\"data\":{data}}}")))
    }

    /// What changed since the tokens `previousResultId` named, as one edit of the integer
    /// array; the whole array when that result is not the last one sent.
    fn semantic_tokens_delta(&mut self, params: Value) -> Result<Reply, Failure> {
        let previous = params["previousResultId"].as_str().map(str::to_owned);
        let document = document(params)?;
        let tokens = self.session.semantic_tokens(&document).map_err(domain)?;
        let data = semantic_tokens_wire(&tokens);

        drop(tokens);
        let old = self.token_results.get(document.as_str()).cloned();
        let id = self.remember_tokens(&document, &data);
        let text = match old {
            Some((old_id, old_data))
                if previous.as_deref() == Some(old_id.to_string().as_str()) =>
            {
                let (start, delete, insert) = token_edit(&old_data, &data);
                let insert = serde_json::to_string(insert).map_err(internal)?;

                format!(
                    "{{\"resultId\":\"{id}\",\"edits\":[{{\"start\":{start},\"deleteCount\":{delete},\"data\":{insert}}}]}}"
                )
            }
            _ => {
                let data = serde_json::to_string(&data).map_err(internal)?;
                format!("{{\"resultId\":\"{id}\",\"data\":{data}}}")
            }
        };

        Ok(Reply::Raw(text))
    }

    /// Remembers the tokens sent for `document` under their id, which comes from the tokens
    /// themselves: asking again, or answering a request twice, names the same tokens the same.
    fn remember_tokens(&mut self, document: &DocumentUri, data: &[u32]) -> u64 {
        let id = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, word| {
            (hash ^ u64::from(*word)).wrapping_mul(0x100_0000_01b3)
        });

        // Closed documents are not forgotten one by one; the table is just kept small.
        if self.token_results.len() > 64 {
            self.token_results.clear();
        }

        self.token_results
            .insert(document.as_str().to_owned(), (id, data.to_vec()));
        id
    }

    fn document_symbols(&mut self, params: Value) -> Result<Reply, Failure> {
        let text = self
            .session
            .document_symbols_text(&document(params)?, encode_symbols)
            .map_err(domain)?;

        Ok(Reply::Raw(text.to_string()))
    }

    /// The edits that format what a typed character finished.
    fn format_on_type(&self, params: Value) -> Result<Value, Failure> {
        let p: OnTypeParams = decode(params)?;
        let edits = self
            .session
            .format_on_type(&uri(&p.text_document.uri)?, p.position, &p.ch);

        Ok(array(&edits.map_err(domain)?, edit_wire))
    }

    /// The documentation of an item whose list left it out.
    fn resolve_completion(&self, mut item: Value) -> Value {
        let data = item.get("data").and_then(|d| {
            Some(crate::CompletionData {
                document: d.get("document")?.as_str()?.to_owned(),
                path: d.get("path")?.as_str()?.to_owned(),
                offset: d.get("offset")?.as_u64()? as usize,
                declaration: d
                    .get("declaration")
                    .and_then(Value::as_u64)
                    .map(|at| at as usize),
            })
        });

        if let Some(doc) = data
            .as_ref()
            .and_then(|d| self.session.completion_documentation(d))
        {
            item["documentation"] = json!({ "kind": "markdown", "value": doc });
        }

        item
    }

    fn code_actions(&mut self, params: Value) -> Result<Value, Failure> {
        let p: CodeActionParams = decode(params)?;
        let context = p.context.unwrap_or_default();
        let context = crate::lints::ActionContext {
            only: context.only,
            diagnostics: context
                .diagnostics
                .into_iter()
                .filter(|d| matches!(d.source.as_deref(), Some("jailint" | "jaic")))
                .filter(|d| d.data.as_ref().is_none_or(|data| data["related"] != true))
                .filter_map(|d| Some((d.code?.as_str()?.to_string(), d.range)))
                .collect(),
        };
        let actions = self
            .session
            .code_actions_in(&uri(&p.text_document.uri)?, p.range, &context);

        Ok(array(&actions.map_err(domain)?, code_action_wire))
    }

    fn execute_command(&mut self, params: Value) -> Result<Value, Failure> {
        let p: CommandParams = decode(params)?;
        let Some(target) = p.arguments.first() else {
            return Err(fail(
                ErrorCode::InvalidParams,
                "The command needs a {uri, position} argument",
            ));
        };
        let document = uri(&target.uri)?;

        match ServerCommand::parse(&p.command) {
            Some(ServerCommand::Expansion | ServerCommand::ExpansionBeside) => {
                let expansion = self.session.expansion(&document, target.position);

                Ok(expansion
                    .map_err(domain)?
                    .as_ref()
                    .map_or(Value::Null, expansion_wire))
            }
            Some(ServerCommand::Polymorphs) => {
                Ok(json!(self.session.polymorphs(&document, target.position)))
            }
            Some(ServerCommand::CompileTimeCosts) => Ok(Value::Array(
                self.session
                    .compile_time_costs(&document)
                    .iter()
                    .map(crate::compile_costs::CostRow::wire)
                    .collect(),
            )),
            None => Err(fail(ErrorCode::InvalidParams, "Unknown command")),
        }
    }

    /// The reports of the open documents other than `target`, for a client that applies them
    /// (`relatedDocumentSupport`). An edit in one file changes the errors of the files that load
    /// it, and a client that pulls only the file it edited, like Neovim for its open buffers,
    /// learns that from here. `None` when there are none or the client does not take them.
    ///
    /// Making them costs a look at every open document, and a client that pulls each one after
    /// opening them would pay that once per pull: they are made again only when something may
    /// have changed them since a pull last carried them all.
    fn related_reports(&mut self, target: &DocumentUri, stage: Stage) -> Option<Value> {
        let now = (self.session.semantic_revision(), stage);

        if !self.related_documents || self.related_sent == Some(now) {
            return None;
        }

        let started = self.session.compile_work().started;
        let (reports, complete) = self.session.publications_at(stage);

        // A compile made on the way may change a report made before it.
        if complete && self.session.compile_work().started == started {
            self.related_sent = Some(now);
        }

        let related: serde_json::Map<String, Value> = reports
            .into_iter()
            .filter(|(other, ..)| other != target.as_str())
            .map(|(other, _, diagnostics)| {
                let report = document_report(&other, false, None, &diagnostics, None);

                (other, report)
            })
            .collect();

        (!related.is_empty()).then_some(Value::Object(related))
    }

    fn workspace_diagnostics(&mut self, params: Value) -> Result<Value, Failure> {
        let p: WorkspaceDiagnosticParams = decode(params)?;
        let reports = self.session.workspace_reports().unwrap_or_else(|| {
            self.session
                .publications()
                .into_iter()
                .map(|(u, v, d)| (u, Some(v), d))
                .collect()
        });
        let mut items: Vec<Value> = reports
            .into_iter()
            .map(|(target, version, diagnostics)| {
                let previous = p
                    .previous_result_ids
                    .iter()
                    .find(|r| r.uri == target)
                    .map(|r| r.value.as_str());
                document_report(&target, true, version, &diagnostics, previous)
            })
            .collect();

        if !self.session.indexing_pending() {
            for previous in p.previous_result_ids {
                if !items.iter().any(|item| item["uri"] == previous.uri)
                    && uri(&previous.uri).is_ok_and(|u| self.session.version(&u).is_err())
                {
                    items.push(document_report(
                        &previous.uri,
                        true,
                        None,
                        &[],
                        Some(&previous.value),
                    ));
                }
            }
        }

        Ok(json!({ "items": items }))
    }

    /// What the session's compiles cost so far, for benchmarks: they compare it before and after
    /// a change, so the counts do not depend on the machine.
    fn stats(&self) -> Value {
        let work = self.session.compile_work();

        serde_json::json!({
            "compiles": work.started,
            "interrupted": work.interrupted,
            "kept": work.kept,
            "compileSeconds": work.seconds,
            "interruptedSeconds": work.interrupted_seconds,
            "lintSeconds": work.lint_seconds,
            "compilesBesideLints": work.beside_lints,
            "bodies": work.bodies,
            "declarations": work.declarations,
            "declarationFallbacks": work
                .fallbacks
                .seen()
                .map(|(reason, count)| (reason.name().to_string(), count.into()))
                .collect::<serde_json::Map<_, _>>(),
            "steps": self.steps.json(),
        })
    }

    /// The text of a definition's file the client has not opened (a module or stdlib file), so a
    /// browser editor can show it read-only; of a `jai-expansion:` document, or of a `jai-generated:` one.
    fn source(&mut self, params: Value) -> Result<Value, Failure> {
        let p: DocumentIdentifier = decode(params)?;
        let text = if p.uri.starts_with(crate::features::EXPANSION_SCHEME) {
            self.session.expansion_source(&p.uri)
        } else if p.uri.starts_with("jai-generated:") {
            self.session.generated_source(&p.uri)
        } else {
            self.session.source(&uri(&p.uri)?)
        };

        Ok(text.map_or(Value::Null, Value::String))
    }
}
