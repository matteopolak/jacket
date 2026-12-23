//! Where `jacket dep` left the built module of a binding (`[dependencies] x = { bindings = "x" }`,
//! or an import with no entry), so that builds and the language server find it without running
//! anything or knowing a recipe.
//!
//! A binding is built for one target at a time, so each build is a file
//! `modules/.bindings/<name>/<platform>/built` under the project (or workspace) root, where the
//! platform is the compiler's name for the target (`linux-arm64`, `ios-simulator-arm64`). It
//! names a folder of the user's cache, so `modules/.bindings` is not committed.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::{Dependency, Files};

/// The folder of a project that holds the records.
pub const DIR: &str = "modules/.bindings";

/// The jacket that wrote a record; another one builds again, since its recipes and generator may
/// differ.
const JACKET: &str = env!("CARGO_PKG_VERSION");

/// One built binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// The library's version, as upstream writes it.
    pub version: String,
    /// The hash of its source archive.
    pub sha256: String,
    /// It is the version jacket ships, which an entry with no version means.
    pub shipped: bool,
    /// The triple of the target it was built for.
    pub target: String,
    /// The import folder, which holds `Extensions/Bindings/<Module>`.
    pub dir: PathBuf,
}

impl Built {
    /// Where the record of the binding `name` for `platform` is, under the project root `root`.
    #[must_use]
    pub fn file(root: &Path, name: &str, platform: &str) -> PathBuf {
        root.join(DIR).join(name).join(platform).join("built")
    }

    /// The record as its file holds it.
    ///
    /// ```
    /// use jacket_config::bindings::Built;
    ///
    /// let built = Built {
    ///     version: "1.0".into(),
    ///     sha256: "ab".into(),
    ///     shipped: true,
    ///     target: "aarch64-unknown-linux-gnu".into(),
    ///     dir: "/cache/x".into(),
    /// };
    ///
    /// assert_eq!(Built::parse(&built.to_text()), Some(built));
    /// ```
    #[must_use]
    pub fn to_text(&self) -> String {
        format!(
            "{JACKET}\n{}\n{}\n{}\n{}\n{}\n",
            self.version,
            self.sha256,
            self.shipped,
            self.target,
            self.dir.display()
        )
    }

    /// The record `text` holds; `None` when another jacket wrote it or it does not read.
    #[must_use]
    pub fn parse(text: &str) -> Option<Built> {
        let mut lines = text.lines();

        if lines.next()? != JACKET {
            return None;
        }

        Some(Built {
            version: lines.next()?.to_string(),
            sha256: lines.next()?.to_string(),
            shipped: lines.next()?.parse().ok()?,
            target: lines.next()?.to_string(),
            dir: PathBuf::from(lines.next()?),
        })
    }

    /// Whether this build is what `entry`, the entry of its name, asks for now. With no entry, or
    /// one with no version, the shipped version is.
    #[must_use]
    pub fn serves(&self, entry: Option<&Dependency>) -> bool {
        match entry.and_then(|e| e.resolved.as_ref().zip(e.sha256.as_ref())) {
            Some((version, sha256)) => *version == self.version && *sha256 == self.sha256,
            None => self.shipped,
        }
    }
}

/// What a project says about the bindings its programs import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roots {
    /// The import folder of each build that serves the project, with the platform it is for.
    pub built: Vec<(String, PathBuf)>,
    /// The libraries whose entry asks for a version of its own, which the build jacket ships
    /// does not stand for.
    pub pinned: Vec<String>,
    /// The file a suggested `jacket dep sync` names, so that it works as pasted with no project.
    pub sync_file: Option<String>,
}

/// The bindings of the project whose root is `root` and whose entries are `entries`.
#[must_use]
pub fn roots(files: &dyn Files, root: &Path, entries: &BTreeMap<String, Dependency>) -> Roots {
    let mut built = BTreeSet::new();

    for folder in files.dirs(&root.join(DIR)) {
        let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        for platform in files.dirs(&folder) {
            let Some(record) = files
                .read(&platform.join("built"))
                .ok()
                .and_then(|text| Built::parse(&text))
                .filter(|record| record.serves(entries.get(name)))
            else {
                continue;
            };

            if let Some(platform) = platform.file_name().and_then(|n| n.to_str()) {
                built.insert((platform.to_string(), record.dir));
            }
        }
    }

    Roots {
        sync_file: None,
        built: built.into_iter().collect(),
        pinned: entries
            .iter()
            .filter(|(_, entry)| entry.bindings.is_some() && entry.resolved.is_some())
            .map(|(name, _)| name.clone())
            .collect(),
    }
}
