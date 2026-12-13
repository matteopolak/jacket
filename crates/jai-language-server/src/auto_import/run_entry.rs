//! Whether a file is a program's entry, and what builds it: the answer behind the "Run" and
//! "Debug" lenses over `main`.
use std::path::{Path, PathBuf};

use crate::document::DocumentUri;
use crate::project;
use crate::session::Session;

/// How a program's entry file is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltBy {
    /// Nothing but the file itself: `jaic <file>`.
    File,
    /// The file is an entry of the folder's `jacket.toml`, so `jacket` supplies its settings.
    Project,
    /// A build metaprogram adds the file with `add_build_file`: that script is what runs.
    Script,
}

/// A file that is a program's entry.
#[derive(Clone, Debug)]
pub(crate) struct RunEntry {
    pub built_by: BuiltBy,
    /// What the compiler is given: the build script, else the file.
    pub target: PathBuf,
    /// The folder of the nearest `jacket.toml` that configures a project, else the file's.
    pub project_dir: PathBuf,
}

impl Session {
    /// The entry the file `uri` is, or `None` for a file that is a part of another program
    /// (loaded by another file, a module's file, or in a module folder).
    ///
    /// A build script is found by what it did: the files its run recorded as added to a
    /// program. A script not yet run (the workspace is untrusted, or nothing has checked it)
    /// is known by the string literals of its `add_build_file` calls, resolved against its
    /// folder.
    pub(crate) fn run_entry(&self, uri: &DocumentUri) -> Option<RunEntry> {
        let env = self.environment.as_ref()?;
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();
        let key = sources.key(Path::new(uri.path()));

        if jaic::paths::is_module_entry(&key) {
            return None;
        }

        let program = sources.program(&mut index, &key, &self.workspace_folders);

        if program.module_dirs.iter().any(|dir| key.starts_with(dir)) {
            return None;
        }

        let recorded = index.builds.iter().find(|(script, facts)| {
            **script != key
                && !index.stale_source_graphs.contains_key(*script)
                && facts
                    .programs
                    .iter()
                    .any(|built| built.files.contains(&key))
        });
        let script = if let Some((script, _)) = recorded {
            Some(script.clone())
        } else {
            let entries: Vec<PathBuf> = program.entries.iter().cloned().collect();

            entries.into_iter().find(|entry| {
                *entry != key
                    && !index.builds.contains_key(entry)
                    && sources.scan(&mut index, entry).builds.iter().any(|path| {
                        let here = entry.parent().unwrap_or(Path::new("/"));

                        sources.key(&project::normalize(&here.join(path))) == key
                    })
            })
        };
        let config = sources.config(&mut index, &key);
        let project_dir = config.as_ref().map_or_else(
            || key.parent().unwrap_or(Path::new("/")).to_path_buf(),
            |(dir, _)| dir.clone(),
        );

        if let Some(script) = script {
            return Some(RunEntry {
                built_by: BuiltBy::Script,
                target: script,
                project_dir,
            });
        }

        if program.root != key {
            return None;
        }

        let built_by = if config.is_some() && program.entries.contains(&key) {
            BuiltBy::Project
        } else {
            BuiltBy::File
        };

        Some(RunEntry {
            built_by,
            target: key,
            project_dir,
        })
    }
}
