//! Which program a file belongs to: the project's files, its `jacket.toml`, the file a fragment is
//! analysed from, and the folders and entries that make up one program.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::index_fs::IndexFs;
use super::{Index, Program, SKIPPED_FOLDERS, Sources};
use crate::project::{self, ProjectConfig, ProjectFs};

/// The sources as a bare file system: the shared tree walk of [`ProjectFs::project_files`]
/// over their directory listings, without the index that [`IndexFs`] caches the walk in.
struct Listing<'a, 's>(&'a Sources<'s>);

impl ProjectFs for Listing<'_, '_> {
    fn key(&self, path: &Path) -> PathBuf {
        self.0.key(path)
    }

    fn read(&self, path: &Path) -> Option<String> {
        self.0.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.0.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.0.is_dir(path)
    }

    fn list_dir(&self, dir: &Path) -> Vec<(String, bool)> {
        self.0.list_dir(dir)
    }
}

impl Sources<'_> {
    /// Whether the run of `entry` recorded `file` among the sources it checked. A plain entry's
    /// run says nothing once a file it read changed (its text says it all). A build metaprogram's
    /// still does until it runs again: only that run knows which files it added, and without it
    /// they would be checked as programs of their own, without the code the metaprogram adds.
    fn built_by(&self, index: &mut Index, entry: &Path, file: &Path) -> bool {
        if !index
            .builds
            .get(entry)
            .is_some_and(|facts| facts.sources.contains_key(file))
        {
            return false;
        }

        !index.stale_source_graphs.contains_key(entry)
            || self
                .closure(index, entry)
                .iter()
                .any(|source| self.scan(index, source).adds_build_files)
    }

    /// Validate compiler-observed ownership only for sources whose buffers or disk state changed.
    fn refresh_source_graphs(&self, index: &mut Index) {
        let topology = std::mem::take(&mut index.source_graphs_topology);

        for path in std::mem::take(&mut index.source_graphs_dirty) {
            let stamp = self
                .read(&path)
                .map(|text| crate::semantic::text_hash(text.as_bytes()));

            for (root, facts) in &index.builds {
                // A file the build never read changes nothing by its text, only by its
                // coming or going in a folder the build listed.
                if facts.dependencies.concerns(&path)
                    && (facts.sources.contains_key(&path) || topology.contains(&path))
                {
                    let stale = index.stale_source_graphs.entry(root.clone()).or_default();

                    if stamp.is_some() && stamp == facts.sources.get(&path).copied() {
                        stale.remove(&path);
                    } else {
                        stale.insert(path.clone());
                    }
                }
            }
        }

        index
            .stale_source_graphs
            .retain(|_, paths| !paths.is_empty());
    }

    /// The `.jai` files under `dir` (cached walk of the disk, plus open documents).
    pub(super) fn project_files(&self, index: &mut Index, dir: &Path) -> Vec<PathBuf> {
        let key = self.key(dir);
        let dir = key.as_path();
        let walked = if let Some(files) = index.walked.get(dir) {
            files.clone()
        } else {
            let files = Listing(self).project_files(dir);
            let files = Rc::new(files);

            index.walked.insert(dir.to_path_buf(), files.clone());
            files
        };
        let mut all: BTreeSet<PathBuf> = walked.iter().cloned().collect();

        all.extend(
            self.open
                .keys()
                .filter(|p| {
                    p.starts_with(dir)
                        && p.extension().is_some_and(|e| e == "jai")
                        && !p
                            .strip_prefix(dir)
                            .unwrap_or(p)
                            .parent()
                            .is_some_and(|rest| {
                                rest.iter().any(|c| {
                                    let c = c.to_string_lossy();
                                    c.starts_with('.') || SKIPPED_FOLDERS.contains(&&*c)
                                })
                            })
                })
                .cloned(),
        );
        all.into_iter().collect()
    }

    /// The nearest config directory at or above `file` that configures a project (has a
    /// `[project]` section): its folder and settings (the defaults when the file does
    /// not read: the diagnostics that depend on it wait, see `Session::config_broken`). A `jacket.toml` that only holds `[lint]` or `[format]` does not make its folder
    /// a project, so a repository-wide one does not make every file in it part of one program.
    pub(crate) fn config(
        &self,
        index: &mut Index,
        file: &Path,
    ) -> Option<(PathBuf, ProjectConfig)> {
        let mut dir = file.parent()?.to_path_buf();

        loop {
            // A broken file's folder is still the project's, with the entries it would infer.
            // What the settings would have changed is not applied, and no diagnostics are
            // published for the file's programs (`Session::config_broken`).
            let Ok(loaded) = crate::config::load(self, index, &dir) else {
                let location = jacket_config::locate(self, &dir)?;
                return Some((location.dir, ProjectConfig::default()));
            };
            let loaded = loaded?;

            if !loaded.config.project.is_empty() {
                return Some((loaded.location.dir.clone(), loaded.config.project.clone()));
            }

            dir = loaded.location.dir.parent()?.to_path_buf();
        }
    }

    /// The file a fragment is analysed from: `file`, then whoever `#load`s it, and whoever loads
    /// that, until a file nothing loads. Loaders are looked for among the files of the library
    /// tree holding `file` (the standard library, whose `Keymap/module.jai` loads
    /// `Keymap/keymap-text.jai`) or of the project folder, found through the cached
    /// scans of those files. Where several files load one, the `module.jai` goes first, then
    /// the shallowest path, then the first by name, so the same file always gets the same owner.
    pub(super) fn loader_chain(
        &self,
        index: &mut Index,
        file: &Path,
        base: Option<&Path>,
    ) -> PathBuf {
        let stdlib = (self.env.options)(file).stdlib_root().map(|p| self.key(p));
        let search = match stdlib {
            Some(s) if file.starts_with(&s) => Some(s),
            _ => base.map(Path::to_path_buf),
        };
        // A module's files are loaded from within its own folder, wherever it sits: a project's
        // `modules` folder is not part of the walk below the project folder.
        let module = search.as_ref().and_then(|search| {
            file.ancestors()
                .skip(1)
                .take_while(|dir| dir.starts_with(search))
                .find(|dir| self.is_file(&jaic::paths::module_entry(dir)))
                .filter(|dir| jaic::paths::module_entry(dir) != file)
                .map(Path::to_path_buf)
        });
        let search = module.or(search);
        // A loader next to or above the file also counts when there is no folder to search.
        let options = project::RootOptions::language_server(search);
        let fs = IndexFs::new(self, index);

        match project::enclosing_program(
            &fs,
            file,
            &options.search,
            options.tie_break,
            &mut project::LoadCache::default(),
        ) {
            Some(root) => root,
            None => file.to_path_buf(),
        }
    }

    /// The test programs of the project based in `base`: the files `jacket test` builds each on
    /// its own (`jaic::test_notes::test_program_root`) in the test roots `[test] paths` names
    /// (`jacket_config::test_roots::is_root`), else in `base`.
    fn test_programs(&self, index: &mut Index, base: &Path) -> Vec<PathBuf> {
        // A broken file names no test paths: the default roots stand until it is fixed.
        let config = crate::config::load(self, index, base)
            .ok()
            .flatten()
            .filter(|loaded| loaded.location.dir == base)
            .map(|loaded| loaded.config.clone())
            .unwrap_or_default();

        // A file below `tests/` is a test program when it holds an expected-output block.
        let has_expectations = |path: &Path| {
            self.read(path)
                .is_some_and(|text| jaic::test_expectations::Expectations::is_present(&text))
        };

        self.project_files(index, base)
            .into_iter()
            .filter(|file| {
                jaic::test_notes::test_program_root(file, has_expectations)
                    .is_some_and(|root| jacket_config::test_roots::is_root(&config, base, &root))
            })
            .collect()
    }

    /// The workspace's entry programs, then those of them that are test programs.
    pub(crate) fn workspace_entries(
        &self,
        index: &mut Index,
        folders: &[PathBuf],
        open: &[PathBuf],
    ) -> (BTreeSet<PathBuf>, BTreeSet<PathBuf>) {
        self.refresh_source_graphs(index);
        let mut entries = BTreeSet::new();
        let mut declared = BTreeSet::new();
        let mut tests = BTreeSet::new();

        for folder in folders {
            let config = self.config(index, &folder.join("main.jai"));
            let base = config
                .as_ref()
                .map_or(folder.as_path(), |(dir, _)| dir.as_path());
            let found = project::entry_files(base, config.as_ref().map(|(_, c)| c));

            for path in found.paths.into_iter().filter(|p| self.is_file(p)) {
                let path = self.key(&path);

                if found.declared {
                    declared.insert(path.clone());
                }

                entries.insert(path);
            }

            for path in self.test_programs(index, &self.key(base)) {
                declared.insert(path.clone());
                tests.insert(path.clone());
                entries.insert(path);
            }
        }

        for folder in folders {
            for path in self.nested_entries(index, folder, &entries) {
                entries.insert(path);
            }

            // A configured project below the folder is a program of the workspace too, found
            // without any of its files being open.
            for path in self.configured_entries(index, folder) {
                declared.insert(path.clone());
                entries.insert(path);
            }
        }

        let mut fallback = BTreeSet::new();

        for path in open {
            let program = self.program(index, path, folders);

            if let Some((dir, config)) = self.config(index, path) {
                let found = project::entry_files(&dir, Some(&config));

                for path in found.paths.into_iter().filter(|p| self.is_file(p)) {
                    let path = self.key(&path);

                    if found.declared {
                        declared.insert(path.clone());
                    }

                    entries.insert(path);
                }

                for path in self.test_programs(index, &self.key(&dir)) {
                    declared.insert(path.clone());
                    tests.insert(path.clone());
                    entries.insert(path);
                }
            }

            if !jaic::paths::is_module_entry(&program.root) {
                fallback.insert(program.root);
            }
        }

        if entries.is_empty() {
            entries = fallback;
        }

        // An inferred source already checked by an earlier entry is part of that program.
        // Explicit entries remain independent even when their source graphs overlap.
        let candidates = entries.clone();

        entries.retain(|entry| {
            declared.contains(entry)
                || !candidates
                    .range(..entry.clone())
                    .any(|owner| self.built_by(index, owner, entry))
        });
        (entries, tests)
    }

    /// The inferred entries (`jacket_config::INFERRED_ENTRIES`, but a library's `module.jai`)
    /// below `folder` that no config covers and no other entry loads: a subfolder holding its
    /// own program. A folder under a `jacket.toml` project is that project's, and so is a file
    /// an entry in `known` or another of these loads.
    fn nested_entries(
        &self,
        index: &mut Index,
        folder: &Path,
        known: &BTreeSet<PathBuf>,
    ) -> Vec<PathBuf> {
        let names = jacket_config::INFERRED_ENTRIES
            .iter()
            .filter(|name| **name != "module.jai")
            .filter_map(|name| Path::new(name).file_name())
            .collect::<BTreeSet<_>>();
        let mut found = Vec::new();
        let files = self.project_files(index, folder);
        // Everything below a module root is module code: `modules`, and what
        // `[workspace] modules` adds.
        let module_roots: Vec<PathBuf> = crate::config::load(self, index, folder)
            .ok()
            .flatten()
            .filter(|loaded| loaded.location.dir == folder)
            .map(|loaded| loaded.config.workspace.modules.clone())
            .unwrap_or_default()
            .into_iter()
            .chain([jacket_config::workspace::IMPLICIT_MODULE_ROOT.to_string()])
            .map(|root| self.key(&folder.join(root.trim_start_matches("./"))))
            .collect();
        // What a module's own files load, wherever it sits, is the module's.
        let modules: Vec<&PathBuf> = files
            .iter()
            .filter(|file| jaic::paths::is_module_entry(file))
            .collect();

        for file in files.iter().cloned() {
            let candidate = file.file_name().is_some_and(|name| names.contains(name))
                && file.parent().is_some_and(|dir| dir != folder)
                && !known.contains(&file)
                && !self.in_module_folder(&file, folder)
                && !module_roots.iter().any(|root| file.starts_with(root))
                && !modules
                    .iter()
                    .any(|root| self.closure(index, root).contains(&file))
                && self.config(index, &file).is_none();

            if candidate {
                found.push(file);
            }
        }

        // Dropping one that is loaded leaves what it loads to its loader, so a pair of
        // files that load each other cannot both go.
        let mut dropped: BTreeSet<PathBuf> = BTreeSet::new();

        for file in &found {
            let owned = known.iter().chain(&found).any(|owner| {
                owner != file
                    && !dropped.contains(owner)
                    && self.closure(index, owner).contains(file)
            });

            if owned {
                dropped.insert(file.clone());
            }
        }

        found.retain(|file| !dropped.contains(file));
        found
    }

    /// The entries of the projects below `folder` whose `jacket.toml` names them with `[project]`
    /// (`entry`, or the inferred ones): each folder with such a file is a program of its own,
    /// as a member of a workspace is. Folders of modules are not searched.
    pub(super) fn configured_entries(&self, index: &mut Index, folder: &Path) -> Vec<PathBuf> {
        let mut dirs = BTreeSet::new();

        for file in self.project_files(index, folder) {
            dirs.extend(
                file.ancestors()
                    .skip(1)
                    .take_while(|dir| *dir != folder && dir.starts_with(folder))
                    .map(Path::to_path_buf),
            );
        }

        let mut found = Vec::new();

        for dir in dirs {
            if !self.is_file(&dir.join(jacket_config::FILE_NAME))
                || self.in_module_folder(&dir.join("x.jai"), folder)
            {
                continue;
            }

            let Some((config_dir, config)) = self.config(index, &dir.join("x.jai")) else {
                continue;
            };

            if config_dir != dir {
                continue;
            }

            let entries = project::entry_files(&dir, Some(&config));

            found.extend(
                entries
                    .paths
                    .into_iter()
                    .filter(|path| self.is_file(path))
                    .map(|path| self.key(&path)),
            );
        }

        found
    }

    /// Whether `file` sits in a module folder below `folder`: one with a `module.jai`, which
    /// holds the module's files whatever they are called, so none is a program of its own.
    fn in_module_folder(&self, file: &Path, folder: &Path) -> bool {
        file.ancestors()
            .skip(1)
            .take_while(|dir| *dir != folder)
            .any(|dir| self.is_file(&jaic::paths::module_entry(dir)))
    }

    /// The project of `file`: its config, base folder and entry files (those that exist, or
    /// all the declared ones).
    fn project_entries(
        &self,
        index: &mut Index,
        file: &Path,
        folders: &[PathBuf],
    ) -> (
        Option<(PathBuf, ProjectConfig)>,
        Option<PathBuf>,
        BTreeSet<PathBuf>,
    ) {
        let config = self.config(index, file);
        let base =
            project::project_base(config.as_ref().map(|(dir, _)| dir.as_path()), folders, file);
        let entries: BTreeSet<PathBuf> = match &base {
            Some(base) => {
                let found = project::entry_files(base, config.as_ref().map(|(_, c)| c));

                found
                    .paths
                    .iter()
                    .map(|f| self.key(f))
                    .filter(|f| found.declared || self.is_file(f))
                    .collect()
            }
            None => BTreeSet::new(),
        };

        (config, base, entries)
    }

    /// Every entry whose program reaches `file`, in entry order: its `#load`s, or what its
    /// build recorded. `program` picks one of them to answer for the file; a file several
    /// entries reach is checked under each (`Session::sibling_roots`).
    pub(super) fn reaching_entries(
        &self,
        index: &mut Index,
        file: &Path,
        folders: &[PathBuf],
    ) -> Vec<PathBuf> {
        self.refresh_source_graphs(index);
        let key = self.key(file);
        let folder_keys: Vec<_> = folders.iter().map(|p| self.key(p)).collect();
        let (_, _, entries) = self.project_entries(index, &key, &folder_keys);

        entries
            .into_iter()
            .filter(|entry| {
                self.closure(index, entry).contains(&key) || self.built_by(index, entry, &key)
            })
            .collect()
    }

    /// Every file the programs of `entries` reach: what they load, what they import from the
    /// project's module folders, the files and folders `#import,file` and `#import,dir` name,
    /// and what a build metaprogram recorded. `None` when that is not known: there are no
    /// entries, or a metaprogram has not been run since it last changed (it could still add
    /// the file).
    pub(crate) fn reached_files(
        &self,
        index: &mut Index,
        entries: &BTreeSet<PathBuf>,
        folders: &[PathBuf],
    ) -> Option<BTreeSet<PathBuf>> {
        self.refresh_source_graphs(index);

        if entries.is_empty() {
            return None;
        }

        let mut reached = BTreeSet::new();

        for entry in entries {
            reached.extend(self.reach_of(index, entry, folders)?.iter().cloned());
        }

        Some(reached)
    }

    /// Every file the program of `entry` reaches: what it loads, what it imports from the
    /// project's module folders, the files and folders `#import,file` and `#import,dir` name,
    /// and what a build metaprogram recorded. `None` when that is not known: a metaprogram has
    /// not been run since it last changed. Worked out again only after a file changed.
    pub(super) fn reach_of(
        &self,
        index: &mut Index,
        entry: &Path,
        folders: &[PathBuf],
    ) -> Option<Rc<BTreeSet<PathBuf>>> {
        let epoch = index.epoch();

        if let Some((seen, reach)) = index.reach.get(entry)
            && *seen == epoch
        {
            return reach.clone();
        }

        let reach = self.work_out_reach(index, entry, folders).map(Rc::new);

        // A stopped walk is partial.
        if !self.stopped() {
            index
                .reach
                .insert(entry.to_path_buf(), (epoch, reach.clone()));
        }

        reach
    }

    fn work_out_reach(
        &self,
        index: &mut Index,
        entry: &Path,
        folders: &[PathBuf],
    ) -> Option<BTreeSet<PathBuf>> {
        let mut reached = BTreeSet::new();

        // What a build metaprogram added is known from its run; for any other entry the
        // text says it all, so out-of-date facts of a plain entry are not consulted.
        let metaprogram = self
            .closure(index, entry)
            .iter()
            .any(|file| self.scan(index, file).adds_build_files);

        match index.builds.get(entry) {
            Some(facts) if !index.stale_source_graphs.contains_key(entry) => {
                reached.extend(facts.sources.keys().cloned());
            }
            _ if metaprogram => return None,
            _ => {}
        }

        let (config, base, _) = self.project_entries(index, entry, folders);
        let configured = match (&base, &config) {
            (Some(base), Some((_, config))) => config.import_dirs(base),
            _ => Vec::new(),
        };
        let mut dirs = vec![
            entry
                .parent()
                .map_or_else(PathBuf::new, |p| p.join("modules")),
        ];

        if let Some(base) = &base {
            dirs.extend(project::existing_dirs(
                &Listing(self),
                &project::import_paths(base, &configured, &[], Path::new("")),
            ));
        }

        dirs.extend(self.import_dirs(index, entry, folders).0);
        let loaded = self.closure_with_modules(index, entry, &dirs);
        let mut pending: Vec<PathBuf> = loaded.into_iter().collect();

        while let Some(file) = pending.pop() {
            if !reached.insert(file.clone()) {
                continue;
            }

            let here = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);

            for path in self.scan(index, &file).path_imports.clone() {
                let target = self.key(&project::normalize(&here.join(&path)));

                if self.is_dir(&target) {
                    pending.extend(self.project_files(index, &target));
                } else if self.is_file(&target) {
                    pending.extend(self.closure(index, &target).iter().cloned());
                }
            }
        }

        Some(reached)
    }

    /// The project files under `folders` that no entry reaches (`reached`, from
    /// `reached_files`) and that are not entries themselves.
    pub(super) fn unreached_files(
        &self,
        index: &mut Index,
        folders: &[PathBuf],
        entries: &BTreeSet<PathBuf>,
        reached: &BTreeSet<PathBuf>,
    ) -> BTreeSet<PathBuf> {
        let folders: Vec<_> = folders.iter().map(|p| self.key(p)).collect();
        // The project of a file is its folder's: worked out once for each folder.
        let mut known: jaic::fxhash::HashMap<PathBuf, Option<PathBuf>> =
            jaic::fxhash::HashMap::default();
        let mut project = |index: &mut Index, file: &Path| {
            let folder = file.parent().map(Path::to_path_buf);

            if let Some(found) = folder.as_ref().and_then(|f| known.get(f)) {
                return found.clone();
            }

            let found = project::project_base(
                self.config(index, file)
                    .as_ref()
                    .map(|(dir, _)| dir.as_path()),
                &folders,
                file,
            );

            if let Some(folder) = folder {
                known.insert(folder, found.clone());
            }

            found
        };
        let mut out = BTreeSet::new();

        for folder in &folders {
            let ours = project(index, &folder.join("main.jai"));

            for file in self.project_files(index, folder) {
                if !reached.contains(&file)
                    && !entries.contains(&file)
                    && project(index, &file) == ours
                {
                    out.insert(file);
                }
            }
        }

        out
    }

    /// Whether `file` is in a project (under its base folder) whose `entries` are all known
    /// and none reaches it.
    pub(super) fn is_unreached(
        &self,
        index: &mut Index,
        file: &Path,
        folders: &[PathBuf],
        entries: &BTreeSet<PathBuf>,
        reached: Option<&BTreeSet<PathBuf>>,
    ) -> bool {
        let key = self.key(file);
        let folder_keys: Vec<_> = folders.iter().map(|p| self.key(p)).collect();
        let (_, base, _) = self.project_entries(index, &key, &folder_keys);

        base.is_some_and(|base| key.starts_with(base))
            && !entries.contains(&key)
            && reached.is_some_and(|reached| !reached.contains(&key))
    }

    /// The programs of the folder holding no project file of its own: the entries `nested_entries`
    /// finds and the test programs, beside the `entries` of its base. Worked out again only after
    /// a file changed.
    fn workspace_programs(
        &self,
        index: &mut Index,
        folder: &Path,
        entries: &BTreeSet<PathBuf>,
    ) -> Rc<Vec<PathBuf>> {
        let epoch = index.epoch();

        if let Some((seen, programs)) = index.programs.get(folder)
            && *seen == epoch
        {
            return programs.clone();
        }

        let mut found: BTreeSet<PathBuf> = self
            .nested_entries(index, folder, entries)
            .into_iter()
            .collect();

        found.extend(self.configured_entries(index, folder));

        found.extend(self.test_programs(index, &self.key(folder)));

        let found = Rc::new(found.into_iter().collect::<Vec<_>>());

        if !self.stopped() {
            index
                .programs
                .insert(folder.to_path_buf(), (epoch, found.clone()));
        }

        found
    }

    /// The entry of the program that reaches `file` by importing its module: among the project's
    /// `entries` and, with no project file above `file` (`bare`), the programs of its workspace
    /// folder. The last one found is tried first; of several, the smallest program answers, so
    /// the file is checked in the least that includes it.
    fn reaching_program(
        &self,
        index: &mut Index,
        file: &Path,
        folders: &[PathBuf],
        bare: bool,
        entries: &BTreeSet<PathBuf>,
    ) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = entries
            .iter()
            .filter(|e| self.is_file(e))
            .cloned()
            .collect();

        if bare
            && let Some(folder) = folders
                .iter()
                .filter(|folder| file.starts_with(folder))
                .max_by_key(|folder| folder.components().count())
        {
            candidates.extend(
                self.workspace_programs(index, folder, entries)
                    .iter()
                    .cloned(),
            );
        }

        let reaches = |index: &mut Index, entry: &Path| {
            self.reach_of(index, entry, folders)
                .filter(|reach| reach.contains(file))
        };

        if let Some(known) = index.attributed.get(file).cloned()
            && candidates.contains(&known)
            && reaches(index, &known).is_some()
        {
            return Some(known);
        }

        let mut best: Option<(usize, PathBuf)> = None;

        for entry in candidates {
            if let Some(reach) = reaches(index, &entry)
                && best.as_ref().is_none_or(|(size, _)| reach.len() < *size)
            {
                best = Some((reach.len(), entry));
            }
        }

        let (_, entry) = best?;

        index.attributed.insert(file.to_path_buf(), entry.clone());
        Some(entry)
    }

    pub(super) fn program(&self, index: &mut Index, file: &Path, folders: &[PathBuf]) -> Program {
        self.refresh_source_graphs(index);
        let key = self.key(file);
        let file = key.as_path();
        let folder_keys: Vec<_> = folders.iter().map(|p| self.key(p)).collect();
        let folders = folder_keys.as_slice();
        let (config, base, entries) = self.project_entries(index, file, folders);
        let mut found = None;

        for entry in &entries {
            let closure = self.closure(index, entry);

            if closure.contains(file) {
                found = Some((entry.clone(), closure));
                break;
            }
        }

        if found.is_none() {
            for entry in &entries {
                if self.built_by(index, entry, file) {
                    // Ownership includes imports; the lexical load closure still determines
                    // which declarations are visible without an import.
                    found = Some((entry.clone(), self.closure(index, entry)));
                    break;
                }
            }
        }

        // A file of a module the project keeps in its own folders (`modules/Simp/font.jai`)
        // belongs to the program that imports it: checked there, it sees what the program
        // gives it (`#module_parameters`, names a metaprogram pokes in).
        if found.is_none()
            && let Some(base) = &base
        {
            let configured = config
                .as_ref()
                .map(|(_, config)| config.import_dirs(base))
                .unwrap_or_default();
            let mut dirs = project::existing_dirs(
                &Listing(self),
                &project::import_paths(base, &configured, &[], Path::new("")),
            );

            dirs.retain(|d| file.starts_with(d));

            if !dirs.is_empty() {
                for entry in &entries {
                    let mut entry_dirs = vec![entry.parent().unwrap_or(base).join("modules")];

                    entry_dirs.extend(dirs.iter().cloned());

                    if self
                        .closure_with_modules(index, entry, &entry_dirs)
                        .contains(file)
                    {
                        found = Some((entry.clone(), self.closure(index, entry)));
                        break;
                    }
                }
            }
        }

        // A program that imports the file's module by name or by directory, wherever the module
        // sits: its files belong to that program, so they see what it gives them.
        if found.is_none()
            && let Some(entry) =
                self.reaching_program(index, file, folders, config.is_none(), &entries)
        {
            found = Some((entry.clone(), self.closure(index, &entry)));
        }

        let unattributed: Vec<PathBuf> = match &found {
            None => entries
                .iter()
                .filter(|e| self.is_file(e))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let (root, closure) = if let Some(found) = found {
            found
        } else {
            // Up the `#load`s: a file another file loads belongs to that file's program, so
            // it sees the names its loader declares or imports.
            let root = self.loader_chain(index, file, base.as_deref());
            let closure = self.closure(index, &root);

            (root, closure)
        };
        let root_dir = root.parent().unwrap_or(Path::new("/")).to_path_buf();
        let dir = match &base {
            Some(base) if entries.contains(&root) => base.clone(),
            _ => root_dir.clone(),
        };
        let mut options = (self.env.options)(&root);
        let found = self.import_dirs(index, &root, folders).0;

        jaic::project::add_import_dirs(&mut options.import_paths, &found);
        let stdlib = options.stdlib_root().map(|s| self.key(s));
        let configured = match (&base, &config) {
            (Some(base), Some((_, config))) => config.import_dirs(base),
            _ => Vec::new(),
        };
        // The project's own `modules`, then what the environment and the build added.
        let extra: Vec<PathBuf> = base
            .iter()
            .map(|base| base.join("modules"))
            .chain(options.import_paths)
            .collect();
        let module_dirs = project::existing_dirs(
            &Listing(self),
            &project::import_paths(&root_dir, &configured, &extra, Path::new("")),
        );
        let module_dirs: Vec<PathBuf> = module_dirs
            .into_iter()
            .filter(|d| Some(d) != stdlib.as_ref())
            .collect();

        Program {
            root,
            closure,
            dir,
            entries,
            unattributed,
            module_dirs,
            os: options.os,
            stdlib,
        }
    }
}
