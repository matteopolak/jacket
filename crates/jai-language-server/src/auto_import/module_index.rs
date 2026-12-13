//! Finding the modules an import can name: the files a program loads, the standard library's
//! modules (ranked, cached) and the project's own.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use jaic::fxhash::HashMap;
use jaic::sema::ModuleRanking;

use super::index_fs::IndexFs;
use super::stdlib_store;
use super::{AskedOptions, Index, MAX_LOADED, Module, ModuleCache, Modules, Recorded, Sources};
use crate::exports::{Decl, Visibility};
use crate::project;

impl Sources<'_> {
    /// `root` and every file its `#load`s reach (and the files a build metaprogram compiles).
    /// Worked out once per `Sources`: a module's exports ask for the same closure again for
    /// each of its aliases.
    pub(super) fn closure(&self, index: &mut Index, root: &Path) -> Rc<BTreeSet<PathBuf>> {
        let key = self.key(root);

        if let Some(known) = self.closures.borrow().get(&key) {
            return known.clone();
        }

        let target = crate::exports::Target::of(&self.options(&key));
        let closure = Rc::new(project::load_closure(
            &IndexFs::for_target(self, index, target),
            &key,
            MAX_LOADED,
        ));

        // A stopped walk is partial.
        if !self.stopped() {
            self.closures.borrow_mut().insert(key, closure.clone());
        }

        closure
    }

    /// `closure` of `root`, plus every file of the modules in `module_dirs` (the project's own,
    /// not the stdlib's) that those files `#import`, and what those modules import in turn.
    pub(super) fn closure_with_modules(
        &self,
        index: &mut Index,
        root: &Path,
        module_dirs: &[PathBuf],
    ) -> BTreeSet<PathBuf> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![self.key(root)];

        while let Some(entry) = pending.pop() {
            if self.stopped() {
                break;
            }

            let entry = self.key(&entry);

            if seen.len() >= MAX_LOADED || seen.contains(&entry) {
                continue;
            }

            let files = self.closure(index, &entry);

            for file in files.iter() {
                for import in &self.scan(index, file).imports {
                    let found = module_dirs.iter().find_map(|dir| {
                        [
                            jaic::paths::module_entry(&dir.join(&import.path)),
                            dir.join(format!("{}.jai", import.path)),
                        ]
                        .into_iter()
                        .find(|f| self.is_file(f))
                    });

                    if let Some(found) = found {
                        pending.push(project::normalize(&found));
                    }
                }
            }

            seen.extend(files.iter().cloned());
        }

        seen
    }

    /// The modules in `dir`: `Name.jai` and `Name/module.jai`, imported as `prefix` + `Name`.
    pub(super) fn modules_in(
        &self,
        index: &mut Index,
        dir: &Path,
        prefix: &str,
    ) -> Vec<Arc<Module>> {
        let mut modules = Vec::new();

        for (entry, is_dir) in self.list_dir(dir) {
            if self.stopped() {
                break;
            }

            if entry.starts_with('.') {
                continue;
            }

            let (name, file) = if is_dir {
                let file = dir.join(&entry).join("module.jai");

                if !self.is_file(&file) {
                    continue;
                }

                (entry, file)
            } else if let Some(stem) = entry.strip_suffix(".jai") {
                (stem.to_string(), dir.join(&entry))
            } else {
                continue;
            };
            let key = (file.clone(), prefix.to_string());

            if let Some(module) = index.warming.get(&key) {
                // Session caches rely on watched-file invalidation. Their old reads must
                // not be stamped as fresh inputs of a cache shared with other sessions.
                self.note_own();
                modules.push(module.clone());

                continue;
            }

            let module =
                Arc::new(self.read_module(index, dir, prefix, format!("{prefix}{name}"), file));

            if !self.stopped() {
                index.warming.insert(key, module.clone());
            }

            modules.push(module);
        }

        modules
    }

    /// The module `name` whose file is `file`, found in `dir`.
    pub(super) fn read_module(
        &self,
        index: &mut Index,
        dir: &Path,
        prefix: &str,
        name: String,
        file: PathBuf,
    ) -> Module {
        let mut only_os = self.scan(index, &file).only_os.clone();
        let mut imports = BTreeSet::new();
        let mut files = (*self.closure(index, &file)).clone();

        for part in &files {
            let scan = self.scan(index, part);

            imports.extend(scan.imports.iter().map(|i| i.path.clone()));
        }

        let mut import_dirs = vec![dir.to_path_buf()];

        import_dirs.extend(self.options(&file).import_paths);
        let mut visiting = BTreeSet::from([file.clone()]);
        let mut reexported_os = Vec::new();
        let decls = self.exports_of(
            index,
            &file,
            dir,
            &import_dirs,
            &mut visiting,
            &mut files,
            &mut reexported_os,
        );

        // A module that only passes on others is gated as they are.
        if only_os.is_none()
            && decls.iter().all(|d| d.1)
            && reexported_os.iter().all(Option::is_some)
        {
            only_os = reexported_os.into_iter().next().flatten();
        }

        let decls = decls.into_iter().map(|(decl, _)| decl).collect();

        Module {
            name,
            only_os,
            decls,
            imports,
            file,
            files,
            dir: dir.to_path_buf(),
            prefix: prefix.to_string(),
        }
    }

    /// The names the module whose entry is `entry` exports, each with whether it came through
    /// a `using Name :: #import "X"` rather than from the module's own files. A re-export is
    /// followed with the compiler's module search (`find_module`), once per module (`visiting`
    /// ends a cycle), and only the target's `Export` names pass. The files of every module
    /// followed go into `files` (an edit to one makes the module stale), and each target's
    /// `#assert OS` into `reexported_os`.
    #[allow(clippy::too_many_arguments)]
    fn exports_of(
        &self,
        index: &mut Index,
        entry: &Path,
        dir: &Path,
        import_dirs: &[PathBuf],
        visiting: &mut BTreeSet<PathBuf>,
        files: &mut BTreeSet<PathBuf>,
        reexported_os: &mut Vec<Option<Vec<String>>>,
    ) -> Vec<(Decl, bool)> {
        let mut decls = Vec::new();

        for part in self.closure(index, entry).iter() {
            if self.stopped() {
                break;
            }

            let scan = self.scan(index, part);

            for decl in scan
                .decls
                .iter()
                .filter(|d| d.visibility == Visibility::Export)
            {
                decls.extend(
                    self.alias_documentation(index, entry, part, decl, dir)
                        .into_iter()
                        .map(|d| (d, false)),
                );
            }

            for import in &scan.imports {
                let Some(reexport) = &import.reexport else {
                    continue;
                };

                if import.visibility != Visibility::Export {
                    continue;
                }

                let Some(target) = self.find_module(&import.path, part, import_dirs) else {
                    continue;
                };

                if !visiting.insert(target.clone()) {
                    continue;
                }

                files.extend(self.closure(index, &target).iter().cloned());
                reexported_os.push(self.scan(index, &target).only_os.clone());
                let inner = self.exports_of(
                    index,
                    &target,
                    dir,
                    import_dirs,
                    visiting,
                    files,
                    reexported_os,
                );

                decls.extend(
                    inner
                        .into_iter()
                        .filter(|(d, _)| reexport.allows(&d.name))
                        .map(|(d, _)| (d, true)),
                );
            }
        }

        decls
    }

    /// `modules` with the ones read from a file in `stale` read again.
    pub(super) fn refreshed(
        &self,
        index: &mut Index,
        modules: &Modules,
        stale: &BTreeSet<PathBuf>,
    ) -> Modules {
        if !modules
            .iter()
            .any(|m| m.files.iter().any(|f| stale.contains(f)))
        {
            return modules.clone();
        }

        Arc::new(
            modules
                .iter()
                .map(|m| {
                    if m.files.iter().any(|f| stale.contains(f)) {
                        Arc::new(self.read_module(
                            index,
                            &m.dir,
                            &m.prefix,
                            m.name.clone(),
                            m.file.clone(),
                        ))
                    } else {
                        m.clone()
                    }
                })
                .collect(),
        )
    }

    /// The stdlib's modules. The scans they were read from are not kept: the list is shared and
    /// they are worth nothing alone, but a hundred files of declarations would stay in every
    /// session for as long as it lives.
    pub(super) fn stdlib(&self, index: &mut Index, dir: &Path) -> Modules {
        let modules = self.stdlib_modules(index, dir);

        if !self.stopped() {
            index.files.retain(|path, _| !path.starts_with(dir));
        }

        modules
    }

    fn stdlib_modules(&self, index: &mut Index, dir: &Path) -> Modules {
        if let Some((cached, cache)) = &index.stdlib
            && cached == dir
        {
            if cache.stale.is_empty() {
                return cache.modules.clone();
            }

            let (modules, stale) = (cache.modules.clone(), cache.stale.clone());
            let modules = self.refreshed(index, &modules, &stale);

            index.stdlib = Some((
                dir.to_path_buf(),
                ModuleCache {
                    modules: modules.clone(),
                    stale: BTreeSet::new(),
                },
            ));

            return modules;
        }

        let modules = self.shared_stdlib(index, dir);

        index.stdlib = Some((
            dir.to_path_buf(),
            ModuleCache {
                modules: modules.clone(),
                stale: BTreeSet::new(),
            },
        ));
        modules
    }

    /// The stdlib's modules as another session of this process, or an earlier run of the
    /// server (`stdlib_store`), read them, if nothing they were read from has changed since and
    /// no open document stands in for one of those files; otherwise read here, and kept for
    /// later when only the file system went in.
    fn shared_stdlib(&self, index: &mut Index, dir: &Path) -> Modules {
        if let Some(modules) = self
            .kept_stdlib(dir)
            .or_else(|| Some(self.stored_stdlib(dir)?.modules.clone()))
        {
            return modules;
        }

        let (modules, _, problem) = self.read_and_keep_stdlib(index, dir);

        if let Some(problem) = problem {
            index.log(&problem);
        }

        modules
    }

    /// Whether the stdlib folder `dir` has a module list at hand, without reading it: this
    /// session's own, or one another session of this process kept.
    pub(super) fn stdlib_at_hand(&self, index: &Index, dir: &Path) -> bool {
        index
            .stdlib
            .as_ref()
            .is_some_and(|(cached, _)| cached == dir)
            || self.kept_stdlib(dir).is_some()
    }

    /// The list of `dir` another session of this process kept, if it is current here.
    fn kept_stdlib(&self, dir: &Path) -> Option<Modules> {
        let candidates: Vec<Arc<SharedStdlib>> = KEPT_STDLIBS
            .lock()
            .map(|kept| {
                kept.iter()
                    .rev()
                    .filter(|(root, _)| root == dir)
                    .map(|(_, shared)| shared.clone())
                    .collect()
            })
            .unwrap_or_default();

        candidates
            .into_iter()
            .find(|shared| shared.is_current(self))
            .map(|found| found.modules.clone())
    }

    /// The list of `dir` an earlier run of the server kept, if it is current here; kept for
    /// this process too.
    fn stored_stdlib(&self, dir: &Path) -> Option<Arc<SharedStdlib>> {
        let stored = stdlib_store::load(self.store?, dir).filter(|s| s.is_current(self))?;
        let stored = Arc::new(stored);

        keep_stdlib(dir, self, stored.clone());
        Some(stored)
    }

    /// The list of `dir`, kept for the sessions of this process (and in the store) when only
    /// the file system went in, from the store if it is current there and otherwise read: what
    /// a thread of its own does (`StdlibReader`), with no open document. A problem keeping it
    /// in the store is returned with it.
    pub(super) fn keep_stdlib(&self, dir: &Path) -> (Option<Arc<SharedStdlib>>, Option<String>) {
        if let Some(stored) = self.stored_stdlib(dir) {
            return (Some(stored), None);
        }

        let (_, kept, problem) = self.read_and_keep_stdlib(&mut Index::default(), dir);

        (kept, problem)
    }

    /// Make `shared`, the list of the stdlib folder `dir` a thread just read, this session's,
    /// unless an open document now stands in for a file it was read from or the options it
    /// asked for changed. Its files are not looked at again: the thread read them, and a
    /// change since came as a file event (`StdlibReader::changed`): those in `changed` are read
    /// again on first use.
    pub(super) fn take_stdlib(
        &self,
        index: &mut Index,
        dir: &Path,
        shared: &SharedStdlib,
        changed: BTreeSet<PathBuf>,
    ) {
        if shared.fits(self) {
            index.stdlib = Some((
                dir.to_path_buf(),
                ModuleCache {
                    modules: shared.modules.clone(),
                    stale: changed,
                },
            ));
        }
    }

    /// The modules of `dir` read afresh, what was kept of them for later when only the file
    /// system went in, and a problem keeping them in the store.
    fn read_and_keep_stdlib(
        &self,
        index: &mut Index,
        dir: &Path,
    ) -> (Modules, Option<Arc<SharedStdlib>>, Option<String>) {
        // Scans this session already holds are reused: each carries the stamp from when it was
        // read, so the list is shared with the stamps of what it was really made from.
        // Closures worked out before are not part of what is recorded.
        self.closures.borrow_mut().clear();
        let outer = self.recording.replace(Some(Recorded::default()));
        let modules = self.read_stdlib(index, dir);
        let recorded = self.recording.replace(outer).unwrap_or_default();
        let mut problem = None;
        let mut kept = None;

        if !self.stopped()
            && let Some(shared) = SharedStdlib::new(modules.clone(), recorded)
        {
            if let Some(store) = self.store
                && let Err(error) = stdlib_store::save(store, dir, &shared)
            {
                problem = Some(format!(
                    "jailsp: could not keep the stdlib index in {}: {error}",
                    store.display()
                ));
            }

            let shared = Arc::new(shared);

            keep_stdlib(dir, self, shared.clone());
            kept = Some(shared);
        }

        (modules, kept, problem)
    }

    fn read_stdlib(&self, index: &mut Index, dir: &Path) -> Modules {
        let preload = self
            .options(&dir.join(".prelude-index.jai"))
            .preload
            .map(|path| self.key(&path));
        let mut modules: Vec<Arc<Module>> = self
            .modules_in(index, dir, "")
            .into_iter()
            .filter(|m| {
                !jaic::lang_items::modules::INTERNAL.contains(&m.name.as_str())
                    && preload
                        .as_ref()
                        .is_none_or(|preload| *preload != self.key(&m.file))
            })
            .collect();
        let extensions = jaic::STDLIB_EXTENSIONS_DIR;

        modules.extend(self.modules_in(index, &dir.join(extensions), &format!("{extensions}/")));
        Arc::new(modules)
    }

    /// Which stdlib modules to suggest first: those most other stdlib modules import. Worked out
    /// again only when the module list changes.
    pub(super) fn stdlib_ranking(&self, index: &mut Index, modules: &Modules) -> ModuleRanking {
        if let Some((from, ranking)) = &index.ranking
            && Arc::ptr_eq(from, modules)
        {
            return ranking.clone();
        }

        let importers = jaic::sema::count_importers(
            modules
                .iter()
                .map(|m| (m.name.as_str(), m.imports.iter().map(String::as_str))),
        );
        let ranking = ModuleRanking::new(HashMap::default(), importers);

        index.ranking = Some((modules.clone(), ranking.clone()));
        ranking
    }

    pub(super) fn user_modules(&self, index: &mut Index, dir: &Path) -> Modules {
        if let Some(cache) = index.module_dirs.get(dir) {
            if cache.stale.is_empty() {
                return cache.modules.clone();
            }

            let (modules, stale) = (cache.modules.clone(), cache.stale.clone());
            let modules = self.refreshed(index, &modules, &stale);

            index.module_dirs.insert(
                dir.to_path_buf(),
                ModuleCache {
                    modules: modules.clone(),
                    stale: BTreeSet::new(),
                },
            );

            return modules;
        }

        let modules = Arc::new(self.modules_in(index, dir, ""));

        index.module_dirs.insert(
            dir.to_path_buf(),
            ModuleCache {
                modules: modules.clone(),
                stale: BTreeSet::new(),
            },
        );
        modules
    }
}

/// Stdlib module lists kept for the sessions of this process.
const KEPT: usize = 4;

pub(super) static KEPT_STDLIBS: Mutex<Vec<(PathBuf, Arc<SharedStdlib>)>> = Mutex::new(Vec::new());

/// Keeps `shared`, the list of the stdlib folder `dir`, for the sessions of this process in
/// place of the lists of `dir` that are not current.
fn keep_stdlib(dir: &Path, sources: &Sources, shared: Arc<SharedStdlib>) {
    if let Ok(mut kept) = KEPT_STDLIBS.lock() {
        kept.retain(|(root, old)| root != dir || old.is_current(sources));
        kept.push((dir.to_path_buf(), shared));

        if kept.len() > KEPT {
            kept.remove(0);
        }
    }
}

/// A stdlib module list and what it was read from: each path's stamp and the options asked for.
pub(super) struct SharedStdlib {
    pub(super) modules: Modules,
    pub(super) stamps: Vec<(PathBuf, u64)>,
    pub(super) paths: BTreeSet<PathBuf>,
    pub(super) options: Vec<(PathBuf, AskedOptions)>,
}

impl SharedStdlib {
    /// `None` when an open document or a build went in, or a path has no stamp.
    fn new(modules: Modules, recorded: Recorded) -> Option<Self> {
        if recorded.own {
            return None;
        }

        let stamps = recorded
            .stamps
            .into_iter()
            .map(|(path, stamp)| Some((path, stamp?)))
            .collect::<Option<Vec<_>>>()?;

        Some(SharedStdlib {
            modules,
            paths: stamps.iter().map(|(path, _)| path.clone()).collect(),
            stamps,
            options: recorded.options.into_iter().collect(),
        })
    }

    /// Whether `sources` would read the same modules: no path it was read from changed or is
    /// an open document (or a folder holding one), and the options are the same.
    fn is_current(&self, sources: &Sources) -> bool {
        self.fits(sources)
            && self.stamps.iter().all(|(path, stamp)| {
                !sources.stopped() && sources.env.fs.stamp(path) == Some(*stamp)
            })
    }

    /// No open document stands in for a file it was read from, and the options it asked for
    /// are still the same.
    fn fits(&self, sources: &Sources) -> bool {
        sources
            .open
            .keys()
            .all(|open| !open.ancestors().any(|path| self.paths.contains(path)))
            && self
                .options
                .iter()
                .all(|(root, (import_paths, preload, target))| {
                    if sources.stopped() {
                        return false;
                    }

                    let options = (sources.env.options)(root);

                    options.import_paths == *import_paths
                        && options.preload == *preload
                        && crate::exports::Target::of(&options) == *target
                })
    }
}
