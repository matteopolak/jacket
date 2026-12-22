//! Which of a project's programs are checked while nobody asks about them (`Indexing`): the
//! `indexing` setting, else the user's choice for the project, asked the first time it is
//! opened and kept in the server's folder (the one beside the stdlib index), one line per
//! project: `all`, `programs` or `open`, a tab, the workspace folder.
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::JsonSession;
use crate::session::Indexing;

/// The id of the question `window/showMessageRequest` asks.
const QUESTION: &str = "jai-indexing";

/// What the question offers, by its titles, the default first.
const CHOICES: [(&str, Indexing); 3] = [
    ("Programs only", Indexing::Programs),
    ("All programs and tests", Indexing::All),
    ("Open files only", Indexing::Open),
];

impl JsonSession {
    /// The `indexing` setting: it decides, and the question is not asked. Clients send it with
    /// every change of any setting, so only a change of its own counts: the user may have chosen
    /// otherwise since. Removing it (an empty string) goes back to the user's choice.
    pub(super) fn configure_indexing(&mut self, settings: &Value) {
        let Some(text) = settings["indexing"].as_str() else {
            return;
        };
        let setting = Indexing::parse(text);

        if (setting.is_none() && !text.is_empty()) || setting == self.indexing_setting {
            return;
        }

        self.indexing_setting = setting;
        let indexing = setting.unwrap_or_else(|| {
            self.indexing_folder()
                .and_then(|folder| self.kept_choices().get(&folder).copied())
                .unwrap_or_default()
        });

        self.session.set_indexing(indexing);
    }

    /// Once the client is initialized: the choice kept for the workspace, else the question,
    /// with only what the open files need checked until it is answered. Without a folder to
    /// keep the answer in nothing is asked, and every program but the tests is checked.
    pub(super) fn indexing_on_start(&mut self) -> Vec<Value> {
        let Some(folder) = self.indexing_folder() else {
            return Vec::new();
        };

        if self.indexing_setting.is_some() || self.choices_file().is_none() {
            return Vec::new();
        }

        if let Some(indexing) = self.kept_choices().get(&folder) {
            self.session.set_indexing(*indexing);
            return Vec::new();
        }

        self.session.set_indexing(Indexing::Open);

        let actions: Vec<_> = CHOICES
            .iter()
            .map(|(title, _)| json!({ "title": title }))
            .collect();

        vec![json!({
            "jsonrpc": "2.0",
            "id": QUESTION,
            "method": "window/showMessageRequest",
            "params": {
                "type": 3,
                "message": "What should jacket check in the background? With open files only, files you \
                    have not opened show no errors or lints. Change it later with the `indexing` \
                    setting or the status bar.",
                "actions": actions,
            },
        })]
    }

    /// The client's answer to the question in `input`, if it is one: the choice is applied and
    /// kept. Dismissing it keeps only open files checked, and asks again next time.
    pub(super) fn indexing_answered(&mut self, input: &str) {
        let Ok(answer) = serde_json::from_str::<Value>(input) else {
            return;
        };

        if answer["id"] != QUESTION {
            return;
        }

        let title = answer["result"]["title"].as_str();

        if let Some((_, indexing)) = CHOICES.iter().find(|(t, _)| Some(*t) == title) {
            self.choose_indexing(*indexing);
        }
    }

    /// `jai/setIndexing`: the user chose again.
    pub(super) fn choose_indexing(&mut self, indexing: Indexing) {
        self.session.set_indexing(indexing);

        if let Some(folder) = self.indexing_folder() {
            self.keep_choice(&folder, indexing);
        }
    }

    /// The folder a choice is kept for: the first workspace folder.
    fn indexing_folder(&self) -> Option<PathBuf> {
        self.session.workspace_folders.first().cloned()
    }

    fn choices_file(&self) -> Option<PathBuf> {
        self.session
            .index_store
            .as_ref()
            .map(|dir| dir.join("indexing"))
    }

    fn kept_choices(&self) -> std::collections::BTreeMap<PathBuf, Indexing> {
        let text = self
            .choices_file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();

        text.lines()
            .filter_map(|line| {
                let (name, folder) = line.split_once('\t')?;

                Some((PathBuf::from(folder), Indexing::parse(name)?))
            })
            .collect()
    }

    /// Kept for `folder`; a folder that cannot be written keeps nothing (asked again next time).
    fn keep_choice(&self, folder: &Path, indexing: Indexing) {
        let Some(file) = self.choices_file() else {
            return;
        };
        let mut choices = self.kept_choices();

        choices.insert(folder.to_path_buf(), indexing);
        let text: String = choices
            .iter()
            .map(|(folder, indexing)| format!("{}\t{}\n", indexing.name(), folder.display()))
            .collect();

        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }

        let _ = std::fs::write(file, text);
    }
}
