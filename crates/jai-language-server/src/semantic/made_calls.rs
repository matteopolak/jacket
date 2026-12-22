//! The calls an analysis resolved, for call hierarchy.
use std::path::Path;
use std::sync::Arc;

use jaic::source::FileId;

use super::Analysis;
use crate::hierarchy::FileCalls;

impl Analysis {
    /// The calls the type checker resolved in the open file `path`, for call hierarchy, as made
    /// beside the compile; none once an edit was checked in place. The editor may name the file
    /// by another spelling of the buffer's path (as `file` allows).
    pub(crate) fn made_calls(&self, path: &Path) -> Option<Arc<FileCalls>> {
        if self.is_edited() {
            return None;
        }

        let made = self.calls.get(path).or_else(|| {
            let fs = &self.compiler.src.fs;
            let want = fs.canonical(path);

            self.calls
                .iter()
                .find_map(|(open, calls)| (fs.canonical(open) == want).then_some(calls))
        });

        made.cloned()
    }

    /// `made_calls`, made here when there are none: for a request, as an edit's check does not
    /// wait for them.
    pub(crate) fn calls(&self, path: &Path) -> Option<Arc<FileCalls>> {
        self.made_calls(path)
            .or_else(|| crate::hierarchy::edited_calls(self, self.file(path)?).map(Arc::new))
    }

    /// The text now of `file`, when bodies or declarations were replaced in it since the check.
    pub(crate) fn edited_text(&self, file: FileId) -> Option<Arc<str>> {
        self.edits.of(file).map(|edits| edits.text.clone())
    }
}
