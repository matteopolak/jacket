//! The workspace's programs as the user sees them: which there are, checking them again, and
//! leaving one unchecked until asked.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::Session;
use crate::semantic::Environment;

impl Session {
    /// The workspace's programs by entry file, each with whether it is unloaded. `None` until
    /// they are known: while the workspace's files are scanned or a document is parsed, or in a
    /// session without modules.
    pub fn programs(&self) -> Option<Vec<(PathBuf, bool)>> {
        let env = self.environment.as_ref()?;

        if self.scanning() || self.parsing() {
            return None;
        }

        let entries = self.workspace_entry_set(env);

        Some(
            entries
                .iter()
                .map(|entry| (entry.clone(), self.unloaded.contains(entry)))
                .collect(),
        )
    }

    /// The programs checked while nobody waits: the workspace's, but those unloaded.
    pub(crate) fn checked_entries(&self, env: &Environment) -> Rc<BTreeSet<PathBuf>> {
        let entries = self.workspace_entry_set(env);

        if self.unloaded.is_empty() {
            return entries;
        }

        Rc::new(entries.difference(&self.unloaded).cloned().collect())
    }

    /// Check the program `entry` again from its files, or every program when `None`; an
    /// unloaded one is checked again too.
    pub fn reload_programs(&mut self, entry: Option<&Path>) {
        let Some(entry) = entry else {
            self.unloaded.clear();
            self.semantic.borrow_mut().forget_paths();
            self.keys.clear();
            self.semantic.borrow_mut().forget_compiles();
            self.set_workspace_folders(self.workspace_folders.clone());

            return;
        };
        let entry = self.entry_key(entry);

        self.unloaded.remove(&entry);
        self.semantic.borrow_mut().forget_program(&entry);
        self.workspace_diagnostics
            .borrow_mut()
            .invalidate_program(&entry);
        self.call_graphs.borrow_mut().clear();
        self.touch();
    }

    /// Stop checking the program `entry` while nobody asks: its compiles go, and so do the
    /// diagnostics of its closed files. Its open files are still checked.
    pub fn unload_program(&mut self, entry: &Path) {
        let entry = self.entry_key(entry);

        self.semantic.borrow_mut().forget_program(&entry);
        self.unloaded.insert(entry);
        self.call_graphs.borrow_mut().clear();
        self.touch();
    }

    /// `entry` as the workspace's entries are keyed.
    fn entry_key(&self, entry: &Path) -> PathBuf {
        match self.environment.as_ref() {
            Some(env) => self.key(env, entry),
            None => entry.to_path_buf(),
        }
    }
}
