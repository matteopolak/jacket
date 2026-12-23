//! The cache of fetched sources and built libraries, shared by every project.
//!
//! ```text
//! <root>/sources/<name>/<version>/<sha256>/
//! <root>/builds/<name>/<version>/<target>/<key>/Extensions/Bindings/<Module>/{module.jai, ...}
//! ```
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::Resolved;

/// The cache folder.
pub struct Cache {
    pub(super) root: PathBuf,
}

/// A source that is in the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// The folder holding the source.
    pub tree: PathBuf,
    /// The hash of the archive it was unpacked from.
    pub sha256: String,
}

impl Cache {
    #[must_use]
    pub fn new(root: PathBuf) -> Cache {
        Cache {
            root,
        }
    }

    /// `jacket/recipes` in the user's cache folder.
    pub fn user() -> Result<Cache, String> {
        jacket_config::user_cache_dir().map(|dir| Cache::new(dir.join("jacket").join("recipes")))
    }

    /// Where the unpacked source of the archive with the hash `sha256` is. A folder named by its
    /// content is written once and never changed or removed, so it is safe to read at any time.
    fn source_tree(&self, resolved: &Resolved, sha256: &str) -> PathBuf {
        self.root
            .join("sources")
            .join(&resolved.name)
            .join(&resolved.version)
            .join(sha256)
    }

    /// The source of `resolved` that [`Cache::fetch`] left, without using the network. `expected`
    /// is the hash a project recorded, for a version the recipe does not pin.
    pub fn fetched(&self, resolved: &Resolved, expected: Option<&str>) -> Result<Fetched, String> {
        let sha256 = hash_of(resolved, expected)?.ok_or_else(|| not_fetched(resolved))?;
        let tree = self.source_tree(resolved, sha256);

        if !tree.is_dir() {
            return Err(not_fetched(resolved));
        }

        Ok(Fetched {
            tree,
            sha256: sha256.to_string(),
        })
    }

    /// Downloads and unpacks the source of `resolved`, unless the cache has it. The archive must
    /// have the hash the recipe pins, else `expected` (what a project recorded); with neither, the
    /// hash is returned for the caller to record. Safe to call from several processes at once:
    /// each works in a folder of its own and renames its result into place.
    pub fn fetch(&self, resolved: &Resolved, expected: Option<&str>) -> Result<Fetched, String> {
        let expected = hash_of(resolved, expected)?;

        if expected.is_some()
            && let Ok(fetched) = self.fetched(resolved, expected)
        {
            return Ok(fetched);
        }

        if resolved.url.is_empty() {
            return Err(format!(
                "the {} recipe has no `url` for {}: it takes only the versions it lists",
                resolved.name, resolved.version
            ));
        }

        let dir = self.root.join("sources").join(&resolved.name);
        let staging = Staging::new(&dir, &resolved.version)?;
        let archive = staging.path().join("archive");
        let command = "jacket dep";
        let sha256 = crate::net::download(&resolved.url, expected, &archive, command)?;
        let unpack = staging.path().join("unpack");

        std::fs::create_dir(&unpack).map_err(|e| format!("{}: {e}", unpack.display()))?;
        crate::net::untar(&archive, &unpack, command)?;
        let root = unpack.join(&resolved.root);

        if !root.is_dir() {
            return Err(format!(
                "{} has no folder `{}`",
                resolved.url, resolved.root
            ));
        }

        let tree = self.source_tree(resolved, &sha256);

        publish(&root, &tree)?;

        Ok(Fetched {
            tree,
            sha256,
        })
    }
}

/// The hash the source of `resolved` must have: the recipe's pin, else `expected`.
fn hash_of<'a>(
    resolved: &'a Resolved,
    expected: Option<&'a str>,
) -> Result<Option<&'a str>, String> {
    let pinned = resolved.sha256.as_deref();

    if let (Some(pinned), Some(expected)) = (pinned, expected)
        && pinned != expected
    {
        return Err(format!(
            "the {} recipe pins {} to the sha256 {pinned}, not {expected}",
            resolved.name, resolved.version
        ));
    }

    Ok(pinned.or(expected))
}

fn not_fetched(resolved: &Resolved) -> String {
    format!(
        "the source of {} {} is not fetched\nnote: run `jacket dep sync`",
        resolved.name, resolved.version
    )
}

/// A folder of one process's own, in which a cache entry is made before it is renamed into place.
/// It is removed, with whatever was not renamed away, when dropped.
pub(super) struct Staging(PathBuf);

impl Staging {
    /// A new folder in `parent` for making `name`.
    pub(super) fn new(parent: &Path, name: &str) -> Result<Staging, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);

        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("{name}.tmp-{}-{next}", std::process::id()));

        // Left by an earlier process that had this id and was killed.
        remove(&dir)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;

        Ok(Staging(dir))
    }

    pub(super) fn path(&self) -> &Path {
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
pub(super) fn publish(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", to.display());

    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }

    match std::fs::rename(from, to) {
        Err(e) if !to.is_dir() => Err(failed(e)),
        _ => Ok(()),
    }
}

/// Removes the folder `dir` of the cache, when it is there.
pub(super) fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}
