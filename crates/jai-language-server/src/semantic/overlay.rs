//! A file system that overlays open buffers on disk.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::FileSystem;
use jaic::sema::SharedFs;
use jaic::shared::Shared;

/// Every path a compile asked its file system about, by canonical key: files read or tested,
/// folders tested. Compile-time code reads through the same file system, so what `#run` read
/// is here too. A buffer that is none of these, and lies in none of these folders, cannot
/// change the compile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reads {
    files: BTreeMap<PathBuf, FileRead>,
    dirs: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FileRead {
    content: bool,
    /// Compile-time code opened it (`#run read_entire_file`).
    by_code: bool,
    /// What the text read says (`meaning_stamp`), when it was read.
    stamp: Option<u64>,
    exists: Option<bool>,
}

impl Reads {
    /// What a compile that listed `dir` read.
    #[cfg(test)]
    pub(crate) fn listing(dir: &Path) -> Self {
        Self {
            files: BTreeMap::new(),
            dirs: BTreeSet::from([dir.to_path_buf()]),
        }
    }

    /// The folders the compile listed.
    pub(crate) fn listed_dirs(&self) -> impl Iterator<Item = &Path> {
        self.dirs.iter().map(PathBuf::as_path)
    }

    /// The files whose text the compile read.
    pub(crate) fn content_read(&self) -> impl Iterator<Item = &Path> {
        self.files
            .iter()
            .filter(|(_, read)| read.content)
            .map(|(path, _)| path.as_path())
    }

    /// Whether the compile read this file's text: editing it can change the compile, where a
    /// file the compile only tested for or sits beside (in a folder it listed) cannot.
    pub(crate) fn reads_content(&self, path: &Path) -> bool {
        self.files.get(path).is_some_and(|read| read.content)
    }

    /// Whether compile-time code read this file's text: what it made of it can depend on any
    /// byte, comments included.
    pub(crate) fn read_by_code(&self, path: &Path) -> bool {
        self.files.get(path).is_some_and(|read| read.by_code)
    }

    /// Whether `other` read the same files and listed the same folders, whatever the files said.
    pub(crate) fn same_reads(&self, other: &Self) -> bool {
        // Both maps are in path order: the same files are the same keys, in the same places.
        // Paths are compared as text, not component by component.
        self.dirs.len() == other.dirs.len()
            && self.files.len() == other.files.len()
            && self
                .dirs
                .iter()
                .zip(&other.dirs)
                .all(|(a, b)| a.as_os_str() == b.as_os_str())
            && self.files.iter().zip(&other.files).all(|((a, x), (b, y))| {
                a.as_os_str() == b.as_os_str() && x.content == y.content && x.exists == y.exists
            })
    }

    /// What the text of `path` said when the compile read it (`meaning_stamp`).
    pub(crate) fn stamp_of(&self, path: &Path) -> Option<u64> {
        self.files.get(path).and_then(|read| read.stamp)
    }

    /// Whether a file appearing, going away or changing at `path` could change the compile:
    /// a folder the compile listed may have gained or lost the entry it looked for.
    pub(crate) fn concerns(&self, path: &Path) -> bool {
        self.files.contains_key(path) || path.ancestors().any(|dir| self.dirs.contains(dir))
    }
}

/// A hash of what `bytes`, the text of `path`, says to a compile: for a settings file the
/// comments and blank lines say nothing, so an edit of them leaves it as it was.
pub(crate) fn meaning_stamp(path: &Path, bytes: &[u8]) -> u64 {
    if path.extension().is_none_or(|e| e != "toml") {
        return super::text_hash(bytes);
    }

    let text = String::from_utf8_lossy(bytes);
    let meaning: String = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .flat_map(|line| [line, "\n"])
        .collect();

    super::text_hash(meaning.as_bytes())
}

/// What tells a compile's file system that the standard library is as it was: a number every
/// change under the library replaces (`touched`), from one count for the whole process, so two
/// states never share one.
#[derive(Debug)]
pub(crate) struct StdlibWatch {
    epoch: std::sync::atomic::AtomicU64,
    roots: std::sync::Mutex<Vec<PathBuf>>,
}

static EPOCHS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Default for StdlibWatch {
    fn default() -> Self {
        let roots = std::sync::Mutex::default();

        // Where a mutex is boxed on first use (macOS), the first lock makes that block; made
        // here, it is not a compile's, whose region is gone while the watch lives on.
        drop(roots.lock());

        Self {
            epoch: std::sync::atomic::AtomicU64::new(Self::next()),
            roots,
        }
    }
}

impl StdlibWatch {
    fn next() -> u64 {
        EPOCHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    /// A compile uses the library at `root` (a canonical key).
    pub(super) fn watch(&self, root: PathBuf) {
        if let Ok(mut roots) = self.roots.lock()
            && !roots.contains(&root)
        {
            // The list outlives every compile: its entries are not a compile's blocks.
            let kept = crate::region::outside(|| root.clone());

            crate::region::outside(|| roots.push(kept));
        }
    }

    /// Something at `path` (a canonical key) changed, appeared or went away: the library is
    /// in another state when that is under it.
    pub(crate) fn touched(&self, path: &Path) {
        let under = self
            .roots
            .lock()
            .is_ok_and(|roots| roots.iter().any(|root| path.starts_with(root)));

        if under {
            self.epoch
                .store(Self::next(), std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The number a compile's file system answers for the library now.
    #[cfg(test)]
    pub(super) fn current(&self) -> u64 {
        self.epoch.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The library's folders may all be different (every compile was dropped).
    pub(crate) fn reset(&self) {
        self.epoch
            .store(Self::next(), std::sync::atomic::Ordering::Relaxed);
    }
}

/// Open documents over the environment's file system.
pub(super) struct OverlayFs {
    pub(super) stdlib: Arc<StdlibWatch>,
    pub(super) base: SharedFs,
    /// Where relative paths start (the root file's folder): the server's own working directory
    /// is wherever the editor started it, and a build metaprogram names its files and module
    /// folders relative to itself.
    pub(super) dir: PathBuf,
    pub(super) files: BTreeMap<PathBuf, Arc<[u8]>>,
    /// `canonical` answers so far: a compile asks about the same paths over and over, and so
    /// does the next one (the session's, see `Cache::forget_paths`).
    pub(super) canonical: Arc<jaic::paths::CanonCache>,
    /// What was asked so far; shared with the analysis, since queries after the compile can
    /// load more.
    pub(super) reads: Shared<Reads>,
    /// This is the file system compile-time code sees, not the compiler's own.
    pub(super) for_code: bool,
}

impl OverlayFs {
    fn at<'a>(&self, path: &'a Path) -> std::borrow::Cow<'a, Path> {
        if path.is_relative() {
            self.dir.join(path).into()
        } else {
            path.into()
        }
    }

    fn canonical_of(&self, path: &Path) -> PathBuf {
        self.canonical.identity(&*self.base, &self.at(path))
    }
}

impl FileSystem for OverlayFs {
    fn stdlib_epoch(&self) -> Option<u64> {
        Some(self.stdlib.epoch.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn untracked(&self) -> Option<SharedFs> {
        Some(Arc::new(OverlayFs {
            stdlib: self.stdlib.clone(),
            base: self.base.untracked().unwrap_or_else(|| self.base.clone()),
            dir: self.dir.clone(),
            files: self.files.clone(),
            canonical: self.canonical.clone(),
            reads: Shared::default(),
            for_code: self.for_code,
        }))
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        let key = self.canonical_of(path);
        let found = self.files.get(&key);

        let bytes = match found {
            Some(bytes) => Some(bytes.to_vec()),
            None => self.base.read(&self.at(path)),
        };
        let mut reads = self.reads.borrow_mut();
        let read = reads.files.entry(key.clone()).or_default();

        read.content = true;
        read.by_code |= self.for_code;
        read.stamp = bytes.as_deref().map(|bytes| meaning_stamp(&key, bytes));
        bytes
    }

    fn is_file(&self, path: &Path) -> bool {
        let key = self.canonical_of(path);
        let open = self.files.contains_key(&key);
        let exists = open || self.base.is_file(&self.at(path));
        let mut reads = self.reads.borrow_mut();
        let read = reads.files.entry(key).or_default();

        read.exists = Some(read.exists.is_none_or(|old| old) && exists);
        exists
    }

    fn is_dir(&self, path: &Path) -> bool {
        let p = self.canonical_of(path);

        self.reads.borrow_mut().dirs.insert(p.clone());
        self.files.keys().any(|k| k.starts_with(&p) && *k != p) || self.base.is_dir(&self.at(path))
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        self.canonical_of(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        let dir = self.canonical_of(path);

        self.reads.borrow_mut().dirs.insert(dir.clone());
        let mut entries: BTreeMap<_, _> = self.base.list_dir(&self.at(path)).into_iter().collect();

        for file in self.files.keys() {
            if let Ok(relative) = file.strip_prefix(&dir) {
                let mut parts = relative.components();

                if let Some(first) = parts.next() {
                    let directory = parts.next().is_some();

                    entries
                        .entry(first.as_os_str().to_string_lossy().into_owned())
                        .and_modify(|old| *old |= directory)
                        .or_insert(directory);
                }
            }
        }

        entries.into_iter().collect()
    }

    fn stamp(&self, path: &Path) -> Option<u64> {
        let key = self.canonical_of(path);
        let open = self
            .files
            .get(&key)
            .map(|bytes| jaic::sema::content_stamp(bytes));

        // What is stamped counts as read: the compile it belongs to depends on it.
        self.reads
            .borrow_mut()
            .files
            .entry(key)
            .or_default()
            .content = true;

        match open {
            Some(stamp) => Some(stamp),
            None => self.base.stamp(&self.at(path)),
        }
    }
}
