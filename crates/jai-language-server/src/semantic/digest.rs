//! A digest of the facts a compile recorded, for checking that reusing or patching a compile
//! answers as a fresh one does (see `jaic::ide::verify`).
use std::path::Path;

use jaic::ide::verify::{self, Digest, Naming};
use jaic::source::FileId;

use super::Analysis;

impl Analysis {
    /// The digest of the compile that answers for `path`: its facts, and the hover and
    /// definition answers at every name of every file it records facts for.
    pub(crate) fn digest(&mut self, path: &Path, naming: &Naming) -> Digest {
        self.focus(path);
        let files: Vec<FileId> = (0..self.compiler.src.sources.len() as u32)
            .map(FileId)
            .filter(|&f| self.compiler.ide_records_source(f))
            .collect();
        let errors = self.errors.iter().map(|e| e.message.clone()).collect();

        verify::digest(&mut self.compiler, naming, errors, &files)
    }
}
