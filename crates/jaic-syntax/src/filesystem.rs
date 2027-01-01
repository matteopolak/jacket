//! The file system the compiler reads sources through.
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use crate::fxhash::HashMap;
use crate::paths::normalize;
use crate::shared::Lock;

/// A file system a compile keeps: shared by its parts, and `Send` so the compile can move to
/// another thread.
pub type SharedFs = Arc<dyn FileSystem + Send + Sync>;

/// Source access. Native builds read the filesystem; the browser supplies a
/// virtual file system containing the workspace, prelude and stdlib.
pub trait FileSystem {
    /// The bytes of the file at `path`, or `None` when it cannot be read.
    fn read(&self, path: &Path) -> Option<Vec<u8>>;

    /// Whether `path` is a file.
    fn is_file(&self, path: &Path) -> bool;

    /// Whether `path` is a directory.
    fn is_dir(&self, path: &Path) -> bool;

    /// `path` with `.` and `..` components resolved by text alone; the default, for file systems that cannot ask better.
    fn canonical(&self, path: &Path) -> PathBuf {
        normalize(path)
    }

    /// The real path of `path` when this file system could work it out, which is the only
    /// answer worth remembering: a file that does not exist yet may exist later. A file system
    /// with nothing but lexical answers always has one.
    fn canonical_exact(&self, path: &Path) -> Option<PathBuf> {
        Some(self.canonical(path))
    }

    /// The names of the regular files directly inside `dir`, as spelled on disk (links and
    /// folders left out), or `None` when this file system cannot list a folder cheaply. A file
    /// found here is its own real path inside the real path of `dir`, which saves resolving it.
    fn plain_files(&self, _dir: &Path) -> Option<Vec<std::ffi::OsString>> {
        None
    }

    /// Whether this is the real filesystem, which worker threads may read directly.
    fn is_native(&self) -> bool {
        false
    }

    /// Names (and whether each is a directory) directly inside `path`; used by the sandbox host.
    fn list_dir(&self, _path: &Path) -> Vec<(String, bool)> {
        Vec::new()
    }

    /// A fingerprint of the file or folder at `path` that changes whenever what [`Self::read`] or
    /// [`Self::list_dir`] would answer for it changes, or `None` when this file system cannot say
    /// cheaply. What was worked out from a set of paths is reused while their stamps stay equal
    /// (see `sema::stdlib_index`); without stamps it is worked out again for every compile.
    fn stamp(&self, _path: &Path) -> Option<u64> {
        None
    }

    /// A number that is the same for as long as nothing under the standard library changed and
    /// differs between two states of it, in every file system of the process, or `None` when
    /// this one cannot say (the library's index is then checked by [`Self::stamp`] of each of
    /// its files). A server that sees every change of the library names one, so a compile does
    /// not count every library file as read to reuse the index.
    fn stdlib_epoch(&self) -> Option<u64> {
        None
    }

    /// The same files without recording what is asked of it, for work that is not part of one
    /// compile's inputs (building the library's index), or `None` when nothing is recorded.
    fn untracked(&self) -> Option<std::sync::Arc<dyn FileSystem + Send + Sync>> {
        None
    }
}

/// A [`FileSystem::stamp`] of `bytes`.
pub fn content_stamp(bytes: &[u8]) -> u64 {
    use std::hash::Hasher;
    let mut hasher = crate::fxhash::FxHasher::default();

    hasher.write(bytes);
    hasher.write_usize(bytes.len());
    hasher.finish()
}

/// How recently a file must have changed for its times not to prove it is unchanged: longer
/// than the coarsest timestamp granularity in use (two seconds on FAT) and any kernel tick.
const RACY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

/// Whether `meta` was changed so recently (or claims a time in the future) that another write
/// could still leave its times as they are.
fn is_racy(meta: &std::fs::Metadata) -> bool {
    let now = std::time::SystemTime::now();
    let newest = meta.modified().ok();

    #[cfg(unix)]
    let newest = {
        use std::os::unix::fs::MetadataExt;

        let changed = u64::try_from(meta.ctime()).ok().map(|secs| {
            std::time::UNIX_EPOCH
                + std::time::Duration::new(secs, u32::try_from(meta.ctime_nsec()).unwrap_or(0))
        });

        newest.max(changed)
    };

    newest.is_none_or(|time| {
        now.duration_since(time).is_ok_and(|age| age < RACY_WINDOW) || time > now
    })
}

/// The operating system's files, read directly. Paths are canonicalized with [`crate::canonicalize`].
pub struct NativeFs;

impl FileSystem for NativeFs {
    fn is_native(&self) -> bool {
        true
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        self.canonical_exact(path)
            .unwrap_or_else(|| normalize(path))
    }

    fn canonical_exact(&self, path: &Path) -> Option<PathBuf> {
        crate::paths::real_or_absolute(path, crate::paths::canonicalize(path))
    }

    fn plain_files(&self, dir: &Path) -> Option<Vec<std::ffi::OsString>> {
        let names = std::fs::read_dir(dir)
            .ok()?
            .filter_map(std::result::Result::ok)
            .filter(|e| e.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|e| e.file_name())
            .collect();

        Some(names)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        let Ok(entries) = std::fs::read_dir(path) else {
            return Vec::new();
        };

        entries
            .filter_map(std::result::Result::ok)
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    e.path().is_dir(),
                )
            })
            .collect()
    }

    /// Size, modification time and, where the platform has one, the time its metadata last
    /// changed and its inode: an edit that keeps the size and restores the modification time
    /// (a checkout or sync that preserves times) still moves them. A file changed within
    /// [`RACY_WINDOW`] also has its contents hashed, because two writes inside one clock tick
    /// share the same times (git's "racy" rule). A path that does not exist has a stamp of its
    /// own.
    fn stamp(&self, path: &Path) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let mut hasher = crate::fxhash::FxHasher::default();

        match std::fs::metadata(path) {
            Ok(meta) => {
                meta.len().hash(&mut hasher);
                meta.is_dir().hash(&mut hasher);
                meta.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .hash(&mut hasher);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;

                    (meta.ctime(), meta.ctime_nsec(), meta.ino()).hash(&mut hasher);
                }

                if !meta.is_dir() && is_racy(&meta) {
                    std::fs::read(path)
                        .ok()
                        .map(|bytes| content_stamp(&bytes))
                        .hash(&mut hasher);
                }
            }
            Err(_) => u64::MAX.hash(&mut hasher),
        }

        Some(hasher.finish())
    }
}

#[derive(Default)]
/// Files held in memory, for the browser playground and tests. Paths are normalized on insert
/// and on every lookup.
pub struct VirtualFs {
    files: HashMap<PathBuf, Arc<[u8]>>,
    /// Every directory holding a file, however deep, with the names directly inside it (and
    /// whether each holds more): `is_dir` is asked for each path the compiler canonicalizes and
    /// `list_dir` for each module folder, and a scan of `files` for each is quadratic in the
    /// library size.
    dirs: HashMap<PathBuf, std::collections::BTreeMap<String, bool>>,
    /// `stamp`s of files, worked out when first asked for.
    stamps: Lock<HashMap<PathBuf, u64>>,
    /// Where relative paths start, as a process's working directory does.
    working_directory: PathBuf,
}

impl VirtualFs {
    /// Makes `dir` where relative paths start.
    pub fn set_working_directory(&mut self, dir: impl Into<PathBuf>) {
        self.working_directory = dir.into();
        self.stamps.get_mut().clear();
    }

    /// `path` as the key the files and folders are held by.
    fn key(&self, path: &Path) -> PathBuf {
        normalize(&self.working_directory.join(path))
    }

    /// Adds or replaces the file at `path`, creating the directory entries above it, and clears the
    /// stamps worked out so far.
    pub fn insert(&mut self, path: impl Into<PathBuf>, bytes: impl Into<Arc<[u8]>>) {
        let path = normalize(&path.into());
        let parts: Vec<_> = path.components().collect();
        let mut dir = PathBuf::new();

        for (i, part) in parts.iter().enumerate() {
            if matches!(
                part,
                std::path::Component::RootDir | std::path::Component::Prefix(_)
            ) {
                dir.push(part);
                continue;
            }

            let name = part.as_os_str().to_string_lossy().into_owned();
            let nested = i + 1 < parts.len();
            let entry = self
                .dirs
                .entry(dir.clone())
                .or_default()
                .entry(name)
                .or_insert(false);

            *entry |= nested;
            dir.push(part);
        }

        self.stamps.get_mut().clear();
        self.files.insert(path, bytes.into());
    }

    /// The files by normalized path.
    pub fn files(&self) -> &HashMap<PathBuf, Arc<[u8]>> {
        &self.files
    }
}

impl FileSystem for VirtualFs {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.files.get(&self.key(path)).map(|b| b.to_vec())
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(&self.key(path))
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains_key(&self.key(path))
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        self.dirs
            .get(&self.key(path))
            .map_or_default(|names| names.iter().map(|(n, d)| (n.clone(), *d)).collect())
    }

    /// The contents of a file, the names inside a folder.
    fn stamp(&self, path: &Path) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let path = self.key(path);

        if let Some(stamp) = self.stamps.borrow().get(&path) {
            return Some(*stamp);
        }

        let stamp = if let Some(bytes) = self.files.get(&path) {
            content_stamp(bytes)
        } else if let Some(names) = self.dirs.get(&path) {
            let mut hasher = crate::fxhash::FxHasher::default();

            names.hash(&mut hasher);
            hasher.finish()
        } else {
            u64::MAX
        };

        self.stamps.borrow_mut().insert(path, stamp);
        Some(stamp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit that keeps the size and puts the modification time back (a checkout or sync that
    /// preserves times) still changes the stamp.
    #[test]
    fn native_stamp_changes_when_an_edit_keeps_size_and_time() {
        let dir = std::env::temp_dir().join(format!("jaic-stamp-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jai");

        std::fs::write(&path, "x :: 1;").unwrap();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let before = NativeFs.stamp(&path);

        // No pause: a write inside the first write's clock tick has the same times.
        std::fs::write(&path, "x :: 2;").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();

        assert_ne!(NativeFs.stamp(&path), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file changed long ago is stamped from its metadata alone; a recent one also from its
    /// contents.
    #[test]
    fn racy_window_covers_only_recent_changes() {
        let dir = std::env::temp_dir().join(format!("jaic-racy-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jai");

        std::fs::write(&path, "x :: 1;").unwrap();
        assert!(is_racy(&std::fs::metadata(&path).unwrap()));

        let old = std::time::SystemTime::now() - RACY_WINDOW * 10;

        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        // The change time is still now on Unix, so only the modification time is checked here.
        #[cfg(not(unix))]
        assert!(!is_racy(&std::fs::metadata(&path).unwrap()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn virtual_listing_names_files_and_folders_directly_inside() {
        let mut fs = VirtualFs::default();

        fs.insert("/lib/a.jai", b"".to_vec());
        fs.insert("/lib/b/module.jai", b"".to_vec());
        fs.insert("/lib/b/deep/c.jai", b"".to_vec());
        fs.insert("/lib/b.jai", b"".to_vec());
        fs.insert("/other/x.jai", b"".to_vec());
        assert_eq!(
            fs.list_dir(Path::new("/lib")),
            [
                ("a.jai".into(), false),
                ("b".into(), true),
                ("b.jai".into(), false)
            ]
        );
        assert_eq!(
            fs.list_dir(Path::new("/lib/b/../b/")),
            [("deep".into(), true), ("module.jai".into(), false)]
        );
        assert_eq!(
            fs.list_dir(Path::new("/")),
            [("lib".into(), true), ("other".into(), true)]
        );
        assert!(fs.list_dir(Path::new("/lib/a.jai")).is_empty());
        assert!(fs.is_dir(Path::new("/lib/b/deep")));
        assert!(!fs.is_dir(Path::new("/lib/a.jai")));
    }
}
