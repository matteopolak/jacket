//! The cache of fetched sources and built libraries, shared by every project.
//!
//! ```text
//! <root>/sources/<name>/<version>/<sha256>/
//! <root>/builds/<name>/<version>/<target>/<key>/Extensions/Bindings/<Module>/{module.jai, ...}
//! ```
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Resolved, files};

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
    /// The folders of the recipe's `[sources]`, by name.
    pub others: Vec<(String, PathBuf)>,
    /// The folder with the licences of a Rust library's crates.
    pub(super) crates: Option<PathBuf>,
}

impl Fetched {
    /// Where a path of the recipe's is: below the source, below the `[sources]` entry that
    /// `@<name>/` names, or beside the recipe for `@recipe/`.
    pub(super) fn place(&self, path: &str) -> PathBuf {
        let named = path.strip_prefix('@').and_then(|rest| {
            let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));

            self.others
                .iter()
                .find(|(other, _)| other == name)
                .map(|(_, tree)| tree.join(rest))
        });

        named.unwrap_or_else(|| self.tree.join(path))
    }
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

    /// Where the unpacked source of the archive with the hash `sha256` is, a recipe's own or one
    /// of its `[sources]`. A folder named by its content is written once and never changed or
    /// removed, so it is safe to read at any time.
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
        let present = |sha256: &str| {
            let tree = self.source_tree(resolved, sha256);

            tree.is_dir()
                .then_some(tree)
                .ok_or_else(|| not_fetched(resolved))
        };

        let tree = present(sha256)?;

        Ok(Fetched {
            others: resolved
                .sources
                .iter()
                .map(|other| Ok((other.name.clone(), present(&other.sha256)?)))
                .collect::<Result<_, String>>()?,
            crates: self.crate_notices(resolved, &tree, sha256, false)?,
            sha256: sha256.to_string(),
            tree,
        })
    }

    /// Downloads and unpacks the sources of `resolved`, unless the cache has them. The archive
    /// must have the hash the recipe pins, else `expected` (what a project recorded); with
    /// neither, the hash is returned for the caller to record. A source of `[sources]` has the
    /// hash its table pins. Safe to call from several processes at once: each works in a folder of
    /// its own and renames its result into place.
    pub fn fetch(&self, resolved: &Resolved, expected: Option<&str>) -> Result<Fetched, String> {
        let expected = hash_of(resolved, expected)?;

        if expected.is_some()
            && let Ok(fetched) = self.fetched(resolved, expected)
        {
            return Ok(fetched);
        }

        // The files of a version are named beside their hashes.
        let unlisted = resolved.source_files.is_empty() && resolved.url.contains("{file}");

        if resolved.url.is_empty() || unlisted {
            return Err(format!(
                "the {} recipe has no `url` for {}: it takes only the versions it lists",
                resolved.name, resolved.version
            ));
        }

        let (tree, sha256) = self.fetch_source(
            resolved,
            &resolved.url,
            &resolved.root,
            &resolved.source_files,
            expected,
        )?;
        let others = resolved
            .sources
            .iter()
            .map(|other| {
                let pinned = Some(other.sha256.as_str());
                let (tree, _) =
                    self.fetch_source(resolved, &other.url, &other.root, &other.files, pinned)?;

                Ok((other.name.clone(), tree))
            })
            .collect::<Result<_, String>>()?;

        Ok(Fetched {
            crates: self.crate_notices(resolved, &tree, &sha256, true)?,
            tree,
            sha256,
            others,
        })
    }

    /// The folder and hash of the archive at `url`, unpacked for `resolved` unless it is there, or of the `files` there.
    fn fetch_source(
        &self,
        resolved: &Resolved,
        url: &str,
        root: &str,
        files: &BTreeMap<String, String>,
        expected: Option<&str>,
    ) -> Result<(PathBuf, String), String> {
        if let Some(sha256) = expected {
            let tree = self.source_tree(resolved, sha256);

            if tree.is_dir() {
                return Ok((tree, sha256.to_string()));
            }
        }

        let dir = self.root.join("sources").join(&resolved.name);
        let staging = Staging::new(&dir, &resolved.version)?;

        if let (Some(sha256), false) = (expected, files.is_empty()) {
            let folder = staging.path().join("files");
            let tree = self.source_tree(resolved, sha256);

            files::download(files, url, &folder, |url, e| {
                not_downloaded(resolved, url, &e)
            })?;
            publish(&folder, &tree)?;

            return Ok((tree, sha256.to_string()));
        }

        let archive = staging.path().join("archive");
        let command = "jacket dep";
        let sha256 = crate::net::download(url, expected, &archive, command)
            .map_err(|e| not_downloaded(resolved, url, &e))?;
        let unpack = staging.path().join("unpack");

        std::fs::create_dir(&unpack).map_err(|e| format!("{}: {e}", unpack.display()))?;
        crate::net::unpack(&archive, &unpack, command)?;
        let inside = unpack.join(root);

        if !inside.is_dir() {
            return Err(format!("{url} has no folder `{root}`"));
        }

        let tree = self.source_tree(resolved, &sha256);

        publish(&inside, &tree)?;

        Ok((tree, sha256))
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

fn not_downloaded(resolved: &Resolved, url: &str, error: &str) -> String {
    format!(
        "could not fetch the source of {} {} from {url}\n{error}",
        resolved.name, resolved.version
    )
}

pub(super) fn not_fetched(resolved: &Resolved) -> String {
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
