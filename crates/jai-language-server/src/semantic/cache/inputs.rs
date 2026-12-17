//! The inputs a compile is keyed by: the texts it read, and when an analysis still answers for new ones.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::target::TargetOs;

use crate::semantic::{Analysis, Buffers};

/// A compile's open texts by canonical path, with the keys they are known by.
pub(super) struct Inputs {
    pub(super) quick: u64,
    pub(super) key: u64,
    pub(super) files: BTreeMap<PathBuf, Arc<[u8]>>,
}

/// Whether `analysis` answers for `files` as well as for the texts it was compiled from: every
/// changed buffer is unrelated, and opened or closed inputs still have their checked bytes. A
/// buffer is related when the compile read it, or when it stands for a file that is not on disk
/// and the compile listed a folder it lies in: a buffer over a file on disk changes no listing.
pub(super) fn unaffected(
    analysis: &Analysis,
    files: &BTreeMap<PathBuf, Arc<[u8]>>,
    base: &dyn jaic::sema::FileSystem,
) -> bool {
    let reads = analysis.reads.borrow();
    let same = |old: &Arc<[u8]>, new: &Arc<[u8]>| Arc::ptr_eq(old, new) || old == new;
    let related =
        |path: &Path| reads.reads_content(path) || reads.concerns(path) && !base.is_file(path);

    analysis.files.iter().all(|(path, old)| {
        !related(path)
            || match files.get(path) {
                Some(new) => same(old, new),
                None => base
                    .read(path)
                    .is_some_and(|bytes| bytes.as_slice() == old.as_ref()),
            }
    }) && files.iter().all(|(path, text)| {
        analysis.files.contains_key(path)
            || !related(path)
            || std::iter::once(&analysis.compiler)
                .chain(analysis.others.iter().map(|p| &p.compiler))
                .any(|compiler| {
                    crate::semantic::compile::find_file(compiler, path).is_some_and(|file| {
                        compiler.ide_records_source(file)
                            && compiler.src.sources.get(file).text.as_bytes() == text.as_ref()
                    })
                })
    })
}

/// The hashes of texts already hashed, by the address of the text: a text that is handed out
/// again is not read through again. Each entry holds its text, so its address is not reused
/// by another text as long as it is kept.
#[derive(Default)]
pub(super) struct TextHashes {
    texts: jaic::fxhash::HashMap<usize, (Arc<[u8]>, u64)>,
    /// The bytes of the texts held.
    bytes: usize,
}

impl TextHashes {
    /// Most bytes of text kept: each edit of a large file gives another text, so a count alone
    /// would hold hundreds of copies of it.
    const BYTES: usize = 8 << 20;
    /// Most texts kept.
    const LIMIT: usize = 32;

    fn of(&mut self, text: &Arc<[u8]>) -> u64 {
        let at = Arc::as_ptr(text).cast::<u8>() as usize;

        if let Some((_, hash)) = self.texts.get(&at) {
            return *hash;
        }

        let hash = crate::semantic::text_hash(text);

        self.note(text, hash);
        hash
    }

    /// Records that `text` hashes to `hash` (`semantic::text_hash`), as an open document's
    /// text does by its key from the moment it arrives.
    pub(super) fn note(&mut self, text: &Arc<[u8]>, hash: u64) {
        if self.texts.len() >= Self::LIMIT || self.bytes + text.len() > Self::BYTES {
            self.texts.clear();
            self.bytes = 0;
        }

        if self
            .texts
            .insert(
                Arc::as_ptr(text).cast::<u8>() as usize,
                (Arc::clone(text), hash),
            )
            .is_none()
        {
            self.bytes += text.len();
        }
    }
}

/// The key of a compile's inputs: its program, folders and target, and the hash of each text.
pub(super) fn hash(
    root: &Path,
    dirs: &[PathBuf],
    files: &BTreeMap<PathBuf, Arc<[u8]>>,
    os: Option<TargetOs>,
    hashes: &mut TextHashes,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = jaic::fxhash::FxHasher::default();

    format!("{os:?}").hash(&mut h);
    root.hash(&mut h);
    dirs.hash(&mut h);

    for (path, text) in files {
        path.hash(&mut h);
        text.len().hash(&mut h);
        hashes.of(text).hash(&mut h);
    }

    h.finish()
}

/// A key for inputs by the map of texts they share rather than its contents: equal only for
/// the very same map (or one at the same address, which `Analysis::quick` keeps alive).
pub(super) fn quick_key(
    root: &Path,
    dirs: &[PathBuf],
    files: &Buffers,
    os: Option<TargetOs>,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = jaic::fxhash::FxHasher::default();

    os.map(|os| os as u8).hash(&mut h);
    h.write(root.as_os_str().as_encoded_bytes());

    for dir in dirs {
        h.write(dir.as_os_str().as_encoded_bytes());
    }

    (Arc::as_ptr(files) as usize).hash(&mut h);
    h.finish()
}
