//! Scanning many files at once. A walk over a project (the loader graph, workspace symbols)
//! asks for the scan of every file under it, one after the other; the lexing and parsing in
//! each are independent, so they run on the compiler's thread pool (`jaic::pool`).
use std::path::PathBuf;
use std::sync::Arc;

use super::{Index, Sources};
use crate::exports::{self, FileScan};

/// How many files are read before they are scanned, so the texts held at once stay few.
const BATCH: usize = 256;

impl Sources<'_> {
    /// Scans the files of `files` (keys) that `scan_keyed` has no scan of yet, `BATCH` at a
    /// time, and keeps the scans as it does: a later `scan_keyed` finds them. Reading and
    /// recording stay on this thread, in the order of `files`; only the scanning of the texts is
    /// shared out, and each scan depends on its text alone, so what is kept does not depend on
    /// which thread did the work. When newer input stops the work, the files read before it are
    /// still kept.
    pub(super) fn scan_all(&self, index: &mut Index, files: &[PathBuf]) {
        let wanted: Vec<&PathBuf> = files
            .iter()
            .filter(|file| {
                !self.open.contains_key(file.as_path()) && !index.files.contains_key(file.as_path())
            })
            .collect();

        for chunk in wanted.chunks(BATCH) {
            let mut batch = Vec::with_capacity(chunk.len());

            for &file in chunk {
                // Stamped before the read, as `scan_keyed` does.
                let stamp = self.env.fs.stamp(file);

                self.note_stamp(file, stamp);

                if let Some(scan) = self.scanned(file, stamp) {
                    index.keep_scan(file, stamp, scan);
                    continue;
                }

                let text = self.read(file);

                // A read that newer input cut short is not a scan to keep, but the ones before
                // it are.
                if self.stopped() {
                    break;
                }

                batch.push((file, stamp, text));
            }

            let scan_text = |text: &Option<String>| text.as_deref().map(exports::scan);
            let scans: Vec<Option<FileScan>> = if jaic::pool::threads() > 1 && batch.len() > 1 {
                jaic::pool::units(batch.len(), |n| scan_text(&batch[n].2), || {})
            } else {
                batch.iter().map(|(_, _, text)| scan_text(text)).collect()
            };

            for ((file, stamp, _), scan) in batch.into_iter().zip(scans) {
                index.keep_scan(file, stamp, Arc::new(scan.unwrap_or_default()));
            }

            if self.stopped() {
                return;
            }
        }
    }
}
