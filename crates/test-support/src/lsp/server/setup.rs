//! How a server under test is started.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jai_language_server::{Environment, JsonSession, Limits};
use jaic::target::TargetOs;
use serde_json::{Value, json};

use super::{Doc, Server};
use crate::tmp::TempDir;

/// Where documents that are only in the editor live.
const EDITOR_ROOT: &str = "/lsp-test";

/// How a [`Server`] is started.
pub struct Setup {
    environment: Environment,
    project: Option<TempDir>,
    folder: Option<PathBuf>,
    options: Value,
    capabilities: Value,
    defer_compiles: bool,
    publish_at_once: bool,
    check_library_bodies: bool,
    limits: Limits,
}

impl Setup {
    fn new(environment: Environment) -> Self {
        Self {
            environment,
            project: None,
            folder: None,
            options: json!({}),
            capabilities: json!({}),
            defer_compiles: false,
            publish_at_once: false,
            check_library_bodies: false,
            limits: Limits::default(),
        }
    }

    /// Without the runtime support or stack traces: for programs that import nothing.
    #[must_use]
    pub fn lean() -> Self {
        Self::new(crate::lsp::lean_environment())
    }

    /// Against the repository's stdlib.
    #[must_use]
    pub fn stdlib() -> Self {
        Self::new(crate::lsp::environment())
    }

    /// [`Setup::stdlib`] plus a `modules` directory beside the main file, for `os`.
    #[must_use]
    pub fn modules(os: TargetOs) -> Self {
        Self::new(crate::lsp::modules_environment(Some(os)))
    }

    /// A compiler environment the other constructors don't build.
    #[must_use]
    pub fn environment(environment: Environment) -> Self {
        Self::new(environment)
    }

    /// [`Setup::lean`] over an in-memory file system holding `files` (named relative to
    /// `/lsp-test`), with its `modules` directory as the module search path.
    #[must_use]
    pub fn virtual_modules(files: &[(&str, &str)]) -> Self {
        let mut fs = jaic::sema::VirtualFs::default();

        for (name, text) in files {
            fs.insert(format!("{EDITOR_ROOT}/{name}"), text.as_bytes());
        }

        Self::new(Environment {
            services: None,
            fs: std::sync::Arc::new(fs),
            options: std::sync::Arc::new(|_| {
                let mut options = jaic::sema::Options::host();

                options.runtime_support = false;
                options.stack_trace = false;
                options.import_paths = vec![PathBuf::from(EDITOR_ROOT).join("modules")];
                options.preload = None;
                options
            }),
        })
    }

    /// [`Setup::lean`] over an in-memory file system holding `files` (absolute path, text).
    /// `import_paths` are the module search directories. Documents are opened by absolute path.
    #[must_use]
    pub fn in_memory(files: &[(&str, &str)], import_paths: &[&str]) -> Self {
        let mut fs = jaic::sema::VirtualFs::default();

        for (path, text) in files {
            fs.insert(path, text.as_bytes());
        }

        let import_paths: Vec<PathBuf> = import_paths.iter().map(PathBuf::from).collect();

        Self::new(Environment {
            services: None,
            fs: std::sync::Arc::new(fs),
            options: std::sync::Arc::new(move |_| {
                let mut options = jaic::sema::Options::host();

                options.runtime_support = false;
                options.stack_trace = false;
                options.import_paths.clone_from(&import_paths);
                options.preload = None;
                options
            }),
        })
    }

    /// The client's capabilities, merged over what is already set.
    #[must_use]
    pub fn capabilities(mut self, capabilities: Value) -> Self {
        merge(&mut self.capabilities, capabilities);
        self
    }

    /// Writes `files` to a temporary folder and opens it as the workspace. The folder lives as
    /// long as the server.
    #[must_use]
    pub fn project(mut self, files: &[(&str, &str)]) -> Self {
        self.project = Some(crate::lsp::project("project", files));
        self
    }

    /// Opens a folder the test made itself as the workspace, by the path given (which may be a
    /// symbolic link to it). The caller keeps it alive. Not with [`Setup::project`].
    #[must_use]
    pub fn workspace_at(mut self, folder: &Path) -> Self {
        self.folder = Some(folder.to_path_buf());
        self
    }

    /// Requests answer without compiling, as while the user is typing.
    #[must_use]
    pub fn defer_compiles(mut self) -> Self {
        self.defer_compiles = true;
        self
    }

    /// Compiles check every library body, not only the ones something observes.
    #[must_use]
    pub fn check_library_bodies(mut self) -> Self {
        self.check_library_bodies = true;
        self
    }

    /// `initializationOptions.completion.autoImport: false`.
    #[must_use]
    pub fn without_auto_import(mut self) -> Self {
        self.options["completion"]["autoImport"] = json!(false);
        self
    }

    /// A client that takes snippets in completion items.
    #[must_use]
    pub fn snippets(mut self) -> Self {
        self.capabilities["textDocument"]["completion"]["completionItem"]["snippetSupport"] =
            json!(true);
        self
    }

    /// `initializationOptions`, merged over what is already set.
    #[must_use]
    pub fn settings(mut self, settings: Value) -> Self {
        merge(&mut self.options, settings);
        self
    }

    /// The server's budgets, in place of the usual ones.
    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Publish diagnostics after every open and change, without waiting for
    /// [`Server::diagnostics`], so each request finds the text already checked.
    #[must_use]
    pub fn publish_at_once(mut self) -> Self {
        self.publish_at_once = true;
        self
    }

    /// Starts the server and does the `initialize` handshake.
    #[must_use]
    pub fn start(self) -> Server {
        let folder = self
            .folder
            .or_else(|| self.project.as_ref().map(|dir| dir.path().to_path_buf()));
        let root = folder.clone().unwrap_or_else(|| PathBuf::from(EDITOR_ROOT));
        let mut session = JsonSession::new(self.limits, self.environment);

        // Publications wait for `Server::diagnostics`, so a request compiles what it needs.
        session.defer_publications(!self.publish_at_once);
        session.defer_compiles(self.defer_compiles);

        if self.check_library_bodies {
            session.session().defer_library_bodies(false);
        }

        let mut server = Server {
            session,
            root,
            next_id: 0,
            published: BTreeMap::new(),
            logs: Vec::new(),
            initialized_with: Value::Null,
            messages: Vec::new(),
            _project: self.project,
        };
        let folders = folder
            .map(|path| json!([{ "uri": crate::lsp::uri_of(&path).as_str(), "name": "project" }]));

        server.initialized_with = server.request(
            "initialize",
            json!({
                "workspaceFolders": folders,
                "capabilities": self.capabilities,
                "initializationOptions": self.options,
            }),
        );
        server.messages.clear();
        server.notify("initialized", json!({}));
        server
    }

    /// Starts the server with `text` open as `main.jai`.
    #[must_use]
    pub fn open(self, text: &str) -> (Server, Doc) {
        let mut server = self.start();
        let doc = server.open("main.jai", text);

        (server, doc)
    }

    /// Starts the server with `name` of the workspace folder open as it is on disk.
    #[must_use]
    #[track_caller]
    pub fn open_disk(self, name: &str) -> (Server, Doc) {
        let mut server = self.start();
        let doc = server.open_disk(name);

        (server, doc)
    }
}

pub(super) fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from,
    }
}
