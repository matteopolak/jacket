//! Code lenses that run a program: "Run" and "Debug" over the `main` that is its entry.
//!
//! Only a `main` at the top level of a file that is a program's entry gets them: not one in a
//! module, nor in a file another file loads. The lens commands are the client's
//! (`jai.runProgram`, `jai.debugProgram`); their argument says what to build, and how:
//!
//! - `via: "file"`: the file alone, `jaic <file>`;
//! - `via: "project"`: an entry of the folder's `jacket.toml`, built by `jacket` with the
//!   project's settings;
//! - `via: "script"`: a build metaprogram adds the file, so the script is built and its
//!   executable is what runs.
//!
//! `target` is what the compiler is given in each case.
use std::path::Path;

use serde_json::json;

use crate::auto_import::BuiltBy;
use crate::session::Session;
use crate::{CodeLens, Command, DocumentUri, Error};

pub(crate) const RUN_COMMAND: &str = "jai.runProgram";
pub(crate) const DEBUG_COMMAND: &str = "jai.debugProgram";

impl BuiltBy {
    fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Project => "project",
            Self::Script => "script",
        }
    }
}

impl Session {
    /// Turn the "Run" and "Debug" lenses over `main` on or off (`codeLens.run`).
    pub fn set_run_lenses(&mut self, on: bool) {
        self.run_lenses = on;
    }

    /// Whether the "Run" and "Debug" lenses over `main` are on.
    pub fn run_lenses_enabled(&self) -> bool {
        self.run_lenses
    }

    /// A "Run" and a "Debug" lens over the `main` of the document, when it is a program's entry.
    pub(crate) fn run_code_lenses(&self, uri: &DocumentUri) -> Result<Vec<CodeLens>, Error> {
        self.document(uri)?;

        if !self.run_lenses {
            return Ok(Vec::new());
        }

        let Some(span) = self.analysis_for(uri).and_then(|a| a.main_procedure) else {
            return Ok(Vec::new());
        };
        let Some(range) = self.range_of(uri, span) else {
            return Ok(Vec::new());
        };
        let Some(entry) = self.run_entry(uri) else {
            return Ok(Vec::new());
        };
        let path = Path::new(uri.path());
        let argument = json!({
            "uri": uri.as_str(),
            "file": path.to_string_lossy(),
            "via": entry.built_by.name(),
            "target": entry.target.to_string_lossy(),
            "projectRoot": entry.project_dir.to_string_lossy(),
        });

        Ok([("▶ Run", RUN_COMMAND), ("Debug", DEBUG_COMMAND)]
            .into_iter()
            .map(|(title, command)| CodeLens {
                range,
                command: Command {
                    title: title.into(),
                    command: command.into(),
                    arguments: vec![argument.clone()],
                },
            })
            .collect())
    }
}
