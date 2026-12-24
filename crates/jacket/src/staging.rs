//! Folders of the shared caches, made where no other process writes and renamed into place.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A name of this process's own for making `path`: no other process or thread gets it.
pub fn own_name(path: &Path) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    // Appended, not swapped: `llvm-18.1` would otherwise become `llvm-18.tmp-...`.
    let mut name = OsString::from(path);

    name.push(format!(".tmp-{}-{next}", std::process::id()));
    PathBuf::from(name)
}

/// A folder of one process's own, in which a cache entry is made before it is renamed into place.
/// It is removed, with whatever was not renamed away, when dropped.
pub struct Staging(PathBuf);

impl Staging {
    /// A new folder in `parent` for making `name`.
    pub fn new(parent: &Path, name: &str) -> Result<Staging, String> {
        let dir = own_name(&parent.join(name));

        // Left by an earlier process that had this id and was killed.
        remove(&dir)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;

        Ok(Staging(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A folder that cannot be removed only takes space; the result is already in place.
        let _ = remove(&self.0);
    }
}

/// Renames the finished folder `from` to `to`. Another process may have put the same entry there
/// meanwhile; theirs is as good, and it is left alone.
pub fn publish(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", to.display());

    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }

    match std::fs::rename(from, to) {
        Err(e) if !to.is_dir() => Err(failed(e)),
        _ => Ok(()),
    }
}

/// [`publish`] in place of what `to` holds. That is renamed away first and removed after, so `to`
/// is never a half-removed folder.
pub fn replace(from: &Path, to: &Path) -> Result<(), String> {
    let parent = to
        .parent()
        .ok_or_else(|| format!("{} has no folder", to.display()))?;
    let old = Staging::new(parent, "old")?;

    match std::fs::rename(to, old.path().join("entry")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{}: {e}", to.display()));
        }
        _ => {}
    }

    publish(from, to)
}

/// Removes the folder `dir` of a cache, when it is there.
pub fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}
