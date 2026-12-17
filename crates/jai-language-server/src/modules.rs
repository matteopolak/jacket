//! Where a program's modules are, worked out without a `jacket.toml`.
//!
//! The compiler looks for `#import "Name"` in the importing file's `modules/` folder, then in
//! its import paths: its own module folder (here the standard library) and whatever the build
//! options add (`Build_Options.import_path`, a metaprogram's `array_add(*import_path, ...)`).
//! An editor finds the folders the metaprogram adds three ways, best first, and every one that is a folder is searched before the standard library:
//!
//! 1. `modules/` next to the root file, then next to each folder above it up to the project
//!    base (the folder of the nearest `jacket.toml`, else the workspace folder holding the file).
//! 2. `import-path` of the nearest `jacket.toml`, relative to it, and for a test file of a
//!    library (`tests/*.jai` beside a `module.jai`) the folder above the library.
//! 3. What a project entry file (`[project] entry`, an inferred entry, or the root itself) adds
//!    with a metaprogram. A workspace that may run it (trusted) takes the `import_path` the run
//!    recorded (`semantic::BuildFacts`), computed paths included: nothing before it has run.
//!    An untrusted one has only the text: the string literals the entry writes in a statement
//!    that mentions `import_path` (`array_add(*import_path, "modules");`,
//!    `options.import_path = .["a", "b"];`), relative to the entry's folder and the project
//!    base; computed paths (a `%` format, a variable) are not followed.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::auto_import::{ImportKey, Index, Sources};
use crate::project::{self, ProjectConfig};

/// Entry files of a metaprogram scanned at most.
const MAX_META_FILES: usize = 8;

impl Sources<'_> {
    /// The module folders to search before the standard library for the program rooted at
    /// `root` (see the module documentation), and the files they were read from.
    pub(crate) fn import_dirs(
        &self,
        index: &mut Index,
        root: &Path,
        folders: &[PathBuf],
    ) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let root = self.key(root);
        let root = root.as_path();
        let folders: Vec<_> = folders.iter().map(|folder| self.key(folder)).collect();
        let config = self.config(index, root);
        let key = ImportKey {
            root: root.to_path_buf(),
            folders: folders.clone(),
            config: config.as_ref().map(|(dir, _)| dir.clone()),
        };

        // Cached until a file it was read from changes: every semantic request asks, and
        // finding the folders lexes the root file (a large one is megabytes of tokens).
        if let Some((dirs, deps)) = index.import_dirs.get(&key) {
            return (dirs.clone(), deps.clone());
        }

        let found = self.find_import_dirs(index, root, &folders, config);

        index.import_dirs.insert(key, found.clone());
        found
    }

    fn find_import_dirs(
        &self,
        index: &mut Index,
        root: &Path,
        folders: &[PathBuf],
        config: Option<(PathBuf, ProjectConfig)>,
    ) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let base =
            project::project_base(config.as_ref().map(|(dir, _)| dir.as_path()), folders, root);
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut deps: Vec<PathBuf> = Vec::new();
        // 1. `modules/` here and in the folders above, up to the base.
        let mut dir = root.parent();

        while let Some(d) = dir {
            dirs.push(d.join("modules"));

            if base.as_deref().is_none_or(|b| b == d) {
                break;
            }

            dir = d.parent();
        }

        // 2. `[project] import_path`.
        if let Some((folder, config)) = &config {
            deps.push(folder.join(jacket_config::FILE_NAME));
            dirs.extend(
                config
                    .import_dirs(folder)
                    .iter()
                    .map(|p| project::normalize(p)),
            );

            // A module below a dependency's repository root is found through its parent. A
            // broken file adds nothing: its problems are its own diagnostics, and Jai diagnostics
            // wait until it is fixed.
            if let Ok(Some(loaded)) = crate::config::load(self, index, folder) {
                deps.extend(
                    jacket_config::packages::dependency_dirs(folder, &loaded.config)
                        .into_iter()
                        .map(|(_, dir)| dir.join(jacket_config::FILE_NAME)),
                );

                // A dependency's `jacket.toml` that does not read is reported to the client,
                // and the compile that follows sees the same error.
                match jacket_config::packages::dependency_roots(self, folder, &loaded.config) {
                    Ok(roots) => dirs.extend(roots.modules.iter().map(|p| project::normalize(p))),
                    Err(error) => index.bad_config(&error.path, &error.message),
                }
            }
        }

        // A test program of a library imports it by name, as `jacket test` lets it. A library
        // inside the standard library is found through it already, and adding its parent would
        // let it hide a base module of the same name (`Extensions/File`).
        let stdlib = (self.env.options)(root)
            .stdlib_root()
            .map(|dir| self.key(dir));

        if let Some(library) = jaic::test_notes::test_program_root(root, |p| {
            self.read(p)
                .is_some_and(|text| jaic::test_expectations::Expectations::is_present(&text))
        })
        .filter(|dir| self.is_file(&dir.join("module.jai")))
        {
            deps.push(library.join("module.jai"));

            if !stdlib.is_some_and(|stdlib| self.key(&library).starts_with(stdlib)) {
                dirs.extend(library.parent().map(Path::to_path_buf));
            }
        }

        // 3. What the build metaprogram adds.
        let mut entries: Vec<PathBuf> = Vec::new();

        if let Some(base) = &base {
            entries.extend(project::entry_files(base, config.as_ref().map(|(_, c)| c)).paths);
        }

        entries.push(root.to_path_buf());
        let mut seen = BTreeSet::new();

        for entry in entries
            .into_iter()
            .filter(|e| seen.insert(e.clone()))
            .take(MAX_META_FILES)
        {
            if self.read(&entry).is_none() {
                continue;
            }

            deps.push(entry.clone());

            dirs.extend(self.metaprogram_dirs(index, &entry, base.as_deref()));
        }

        let mut seen = BTreeSet::new();

        dirs = dirs.iter().map(|dir| self.key(dir)).collect();
        deps = deps.iter().map(|file| self.key(file)).collect();
        dirs.retain(|d| seen.insert(d.clone()) && self.is_dir(d));
        (dirs, deps)
    }
}

impl Sources<'_> {
    /// The module folders the build metaprogram `entry` adds. A workspace that may run it
    /// takes the folders its build options really had, computed paths included, once it has
    /// run (none before). One that may not has only the text: the string literals the entry
    /// writes in a statement that mentions `import_path`, relative paths taken from the
    /// entry's folder and from the project `base`.
    fn metaprogram_dirs(
        &self,
        index: &mut Index,
        entry: &Path,
        base: Option<&Path>,
    ) -> Vec<PathBuf> {
        if self.trusted {
            return index
                .builds
                .get(&self.key(entry))
                .into_iter()
                .flat_map(|facts| facts.programs.iter())
                .flat_map(|program| program.import_dirs.iter().cloned())
                .collect();
        }

        let here = entry.parent().unwrap_or(Path::new("/")).to_path_buf();
        let mut dirs = Vec::new();

        for path in &self.scan(index, entry).import_paths {
            let path = Path::new(&path);

            if path.is_absolute() {
                dirs.push(project::normalize(path));
                continue;
            }

            dirs.push(project::normalize(&here.join(path)));

            if let Some(base) = base {
                dirs.push(project::normalize(&base.join(path)));
            }
        }

        dirs
    }
}

impl crate::Session {
    /// The module folders found for the program rooted at `root`, cached until a file they were
    /// read from changes or a file is created or deleted.
    pub(crate) fn import_dirs(&self, root: &Path) -> Vec<PathBuf> {
        let Some(env) = self.environment.as_ref() else {
            return Vec::new();
        };
        let mut index = self.index.borrow_mut();
        let sources = self.sources(env);

        sources
            .import_dirs(&mut index, root, &self.workspace_folders)
            .0
    }

    /// The compiler options for the program rooted at `root`: the environment's, with the
    /// module folders `import_dirs` finds in front of the standard library.
    pub(crate) fn options_for(&self, root: &Path) -> Option<jaic::sema::Options> {
        let env = self.environment.as_ref()?;
        let mut options = (env.options)(root);

        project::add_import_dirs(&mut options.import_paths, &self.import_dirs(root));
        Some(options)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_literal_import_paths_from_a_metaprogram() {
        let text = r#"
            options.import_path = .["vendor", "libs/%"];
            import_path: [..] string;
            array_add(*import_path, "modules");
            array_add(*import_path, ..options.import_path);
            log("import_path is %", import_path);
            other(".");
        "#;

        assert_eq!(
            crate::exports::scan(text).import_paths,
            ["vendor", "modules"]
        );
    }
}
