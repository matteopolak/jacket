//! Project symbols and the completion items an auto import offers.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jaic::fxhash::HashMap;
use jaic::sema::{ModuleRanking, Rank};

use super::names::{builds_for, module_of};
use super::{MAX_ITEMS, MAX_OVERLOADS, MIN_PREFIX, Modules, Source, hash};
use crate::analysis::Span;
use crate::document::DocumentUri;
use crate::exports::{self, Decl};
use crate::model::{CompletionItem, CompletionKind, TextEdit};
use crate::project::{self};
use crate::session::Session;

impl Session {
    /// Reads the module indexes auto-import completion offers from (the stdlib's and the
    /// project's), which cost a few hundred milliseconds the first time and nothing after, so
    /// the first completion of a name does not pay for them. A transport calls this when it
    /// has nothing else to do; it does nothing without auto-import or an open document.
    pub fn warm_auto_import(&self) {
        self.warm_auto_import_inner(false);
    }

    /// Warms indexes until newer input arrives. Partial module lists and loader graphs are
    /// discarded; the transport retries while idle. Requests never see partial indexes.
    pub fn warm_auto_import_unless_interrupted(&self) -> bool {
        jaic::interrupt::arm();
        self.warm_auto_import_inner(true);
        !jaic::interrupt::disarm()
    }

    /// The stdlib's module index was read on a thread of its own: the warm-up has more to do.
    pub fn stdlib_read_landed(&self) -> bool {
        self.stdlib_reader.borrow().landed()
    }

    /// The workspace's files are being scanned on a thread of their own: what reads the
    /// project waits for it.
    pub fn scanning(&self) -> bool {
        self.workspace_scanner.borrow().scanning()
    }

    /// The workspace's files were scanned on a thread of their own: the warm-up has more to do.
    pub fn workspace_scan_landed(&self) -> bool {
        self.workspace_scanner.borrow().landed()
    }

    /// How many files under `dir` the auto-import index holds a full scan of.
    pub fn retained_scans_under(&self, dir: &Path) -> usize {
        self.index.borrow().retained_scans_under(dir)
    }

    fn warm_auto_import_inner(&self, stoppable: bool) {
        if !self.auto_import {
            return;
        }

        let env = &self.environment;
        let Some(uri) = self.documents.keys().next() else {
            return;
        };

        self.workspace_scanner.borrow_mut().warmed();

        if self.scanning() {
            return;
        }

        let mut sources = self.sources(env);

        // A read the thread finished is taken whole, before newer input can stop the warm-up.
        if let Some((dir, (list, problem), changed)) = self.stdlib_reader.borrow_mut().finished() {
            let mut index = self.index.borrow_mut();

            if let Some(problem) = problem {
                index.log(&problem);
            }

            if let Some(list) = list {
                sources.take_stdlib(&mut index, &dir, &list, changed);
            }
        }

        sources.stoppable = stoppable;
        let file = sources.key(Path::new(uri.path()));
        // Cheap shared scans/module lists are cloned; only complete results are committed.
        let mut index = self.index.borrow().clone();
        let program = sources.program(&mut index, &file, &self.workspace_folders);

        for dir in &program.module_dirs {
            if sources.stopped() {
                break;
            }

            sources.user_modules(&mut index, dir);
        }

        // The first read of the stdlib goes to a thread of its own, which wakes the transport
        // to warm up again once it is done.
        let mut reader = self.stdlib_reader.borrow_mut();
        let mut reading = false;

        if !sources.stopped()
            && let Some(stdlib) = &program.stdlib
        {
            reading = stoppable
                && !sources.stdlib_at_hand(&index, stdlib)
                && reader.reading(&sources, stdlib);

            if !reading {
                sources.stdlib(&mut index, stdlib);
            }
        }

        drop(reader);

        if sources.stopped() {
            // Only completed scans/modules are reusable. Derived folder lists and graphs may
            // be partial, so leave them out and invalidate graphs that used older scans.
            let mut kept = self.index.borrow_mut();

            kept.files = index.files;
            kept.open = index.open;
            kept.loads_seen = index.loads_seen;
            kept.graph_epoch = index.graph_epoch;
            kept.graphs.clear();
            kept.warming = index.warming;
        } else {
            index.warming.clear();
            index.warm = !reading;
            *self.index.borrow_mut() = index;
        }
    }

    /// Auto-import items for `prefix` at the cursor of `uri` (whose text is `text`), leaving out
    /// `visible` names; and whether the list is incomplete (more matches, or too short a prefix
    /// yet, so the client asks again as the word grows).
    /// The `[project] entry` files whose run is still unknown and could attribute `uri` to a
    /// program, with a hash of what each would be run from (see `Index::probed`).
    pub(crate) fn unrecorded_builds(&self, uri: &DocumentUri) -> Vec<(PathBuf, u64)> {
        let env = &self.environment;
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();
        let program = sources.program(&mut index, Path::new(uri.path()), &self.workspace_folders);
        let mut out = Vec::new();

        for entry in program.unattributed {
            if index.builds.contains_key(&entry) && !index.stale_source_graphs.contains_key(&entry)
            {
                continue;
            }

            // Everything the run reads: the metaprogram, what it loads, the settings file.
            let mut files: Vec<PathBuf> = sources
                .closure(&mut index, &entry)
                .iter()
                .cloned()
                .collect();

            if let Some(facts) = index.builds.get(&entry) {
                files.extend(facts.sources.keys().cloned());
                files.sort();
                files.dedup();
            }

            if let Some((folder, _)) = sources.config(&mut index, &entry) {
                files.push(folder.join(jacket_config::FILE_NAME));
            }

            let mut texts = String::new();

            for file in files {
                texts.push_str(&file.to_string_lossy());
                texts.push('\0');
                texts.push_str(&sources.read(&file).unwrap_or_default());
                texts.push('\0');
            }

            let hash = hash(&texts);

            if index.probed.get(&entry) != Some(&hash) {
                out.push((entry, hash));
            }
        }

        out
    }

    /// The builds that may own `uri`, which no known program claims, and have recorded nothing
    /// yet.
    ///
    /// ```text
    /// let running = self.builds_without_facts(uri).iter().any(|b| cache.is_compiling(b));
    /// ```
    pub(crate) fn builds_without_facts(&self, uri: &DocumentUri) -> Vec<PathBuf> {
        let sources = self.sources(&self.environment);
        let mut index = self.index.borrow_mut();
        let mut program =
            sources.program(&mut index, Path::new(uri.path()), &self.workspace_folders);

        program
            .unattributed
            .retain(|entry| !index.builds.contains_key(entry));
        program.unattributed
    }

    /// The entry file of the project program `uri` belongs to (`[project] entry`, an
    /// inferred entry, or the file that loads it), read from disk and the open documents.
    pub(crate) fn project_root(&self, uri: &DocumentUri) -> Option<PathBuf> {
        let env = &self.environment;
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();
        let program = sources.program(&mut index, Path::new(uri.path()), &self.workspace_folders);

        Some(program.root)
    }

    /// The other entries whose programs reach `uri`: `project_root` answers for it (hover,
    /// navigation), and its diagnostics are those of every program it is in.
    pub(crate) fn sibling_roots(&self, uri: &DocumentUri) -> Vec<PathBuf> {
        let env = &self.environment;
        // Only the workspace's programs, but those unloaded: an inferred entry that another
        // entry's program already includes (a file a build metaprogram compiles) is part of
        // that program, not a program of its own.
        let programs = self.checked_entries(env);
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();
        let path = Path::new(uri.path());
        let primary = sources
            .program(&mut index, path, &self.workspace_folders)
            .root;
        let mut roots = sources.reaching_entries(&mut index, path, &self.workspace_folders);

        roots.retain(|root| *root != primary && programs.contains(root));
        roots
    }

    /// Whether `uri` is a project file that no entry of its project loads or imports.
    pub(crate) fn is_unreached(&self, uri: &DocumentUri) -> bool {
        if !self.trusted() {
            return false;
        }

        let env = &self.environment;
        let entries = self.workspace_entry_set(env);
        let path = Path::new(uri.path());

        self.remembered_unreached(path, || {
            let reached = self.reached_files(env, &entries);
            let sources = self.sources(env);
            let mut index = self.index.borrow_mut();

            sources.is_unreached(
                &mut index,
                path,
                &self.workspace_folders,
                &entries,
                reached.as_deref(),
            )
        })
    }

    /// The project files no entry reaches.
    pub(crate) fn unreached_files(&self) -> BTreeSet<PathBuf> {
        if !self.trusted() {
            return BTreeSet::new();
        }

        let env = &self.environment;
        let entries = self.workspace_entry_set(env);
        let reached = self.reached_files(env, &entries);
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();

        reached.map_or_default(|reached| {
            sources.unreached_files(&mut index, &self.workspace_folders, &entries, &reached)
        })
    }

    /// `root` compiles other files by running a build metaprogram (`add_build_file("x", w)`),
    /// which an untrusted workspace does not: those files are compiled as their own programs.
    pub(crate) fn is_build_metaprogram(&self, root: &Path) -> bool {
        let env = &self.environment;
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();

        sources.scan(&mut index, root).adds_build_files
    }

    /// Top-level declarations of the project's `.jai` files that are not open, whose name
    /// contains `query` (lower case), at most `room` of them. The files come from the
    /// workspace folders and the folders of the open documents' programs, are scanned from
    /// tokens (`exports.rs`, cached with the auto-import index), and nothing is compiled.
    pub(crate) fn project_symbols(
        &self,
        query: &str,
        room: usize,
    ) -> Vec<crate::model::SymbolInformation> {
        if room == 0 {
            return Vec::new();
        }

        let env = &self.environment;
        let roots: BTreeSet<PathBuf> = self
            .workspace_entry_set(env)
            .iter()
            .cloned()
            .chain(self.documents.keys().map(|uri| PathBuf::from(uri.path())))
            .collect();
        let sources = self.sources(env);
        let mut index = self.index.borrow_mut();
        let mut folders: BTreeSet<PathBuf> = self.workspace_folders.iter().cloned().collect();

        for uri in self.documents.keys() {
            folders.insert(
                sources
                    .program(&mut index, Path::new(uri.path()), &self.workspace_folders)
                    .dir,
            );
        }

        let mut files: BTreeSet<PathBuf> = BTreeSet::new();

        for folder in &folders {
            files.extend(sources.project_files(&mut index, folder));
        }

        // The tree walk skips module folders: the modules the programs import are searched
        // through their own files.
        let mut module_dirs: BTreeSet<PathBuf> = BTreeSet::new();

        for root in &roots {
            module_dirs.extend(
                sources
                    .program(&mut index, root, &self.workspace_folders)
                    .module_dirs
                    .iter()
                    .cloned(),
            );
        }

        for dir in &module_dirs {
            for module in sources.user_modules(&mut index, dir).iter() {
                files.extend(module.files.iter().cloned());
                files.insert(module.file.clone());
            }
        }

        let mut out = Vec::new();

        sources.scan_all(&mut index, &files.iter().cloned().collect::<Vec<_>>());

        for file in files {
            // Listed files are keys, as are the open documents'.
            if sources.open.contains_key(&file) {
                continue;
            }

            // Changed on disk without a notification since it was scanned: the scan may lack
            // the names it has now.
            if index
                .files
                .get(&file)
                .is_some_and(|(stamp, _)| *stamp != env.fs.stamp(&file))
            {
                index.changed(&file);
            }

            let mut scan = sources.scan_keyed(&mut index, &file);
            let has_hit = |scan: &crate::exports::FileScan| {
                scan.symbols
                    .iter()
                    .any(|s| s.name.to_lowercase().contains(query))
            };

            if !has_hit(&scan) {
                continue;
            }

            let Some(bytes) = env.fs.read(&file) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);

            if scan.text_hash != crate::auto_import::hash(&text) {
                // Edited on disk without a notification and without a new stamp: the cached
                // offsets are for older text. The positions come from this text, so this text
                // is scanned (reading the file again could give yet another).
                index.changed(&file);
                scan = std::sync::Arc::new(crate::exports::scan(&text));
            }

            let hits: Vec<_> = scan
                .symbols
                .iter()
                .filter(|s| s.name.to_lowercase().contains(query))
                .collect();
            let lines = crate::position::LineIndex::new(&text);
            let Some(uri) = self.client_uri(&file) else {
                continue;
            };

            for symbol in hits {
                if out.len() >= room {
                    return out;
                }

                let Ok(range) = lines.range(
                    &text,
                    Span::new(symbol.offset, symbol.offset + symbol.name.len()),
                ) else {
                    continue;
                };

                out.push(crate::model::SymbolInformation {
                    name: symbol.name.clone(),
                    kind: match symbol.kind {
                        CompletionKind::Function => crate::model::SymbolKind::Function,
                        CompletionKind::Struct => crate::model::SymbolKind::Struct,
                        CompletionKind::Enum => crate::model::SymbolKind::Enum,
                        CompletionKind::TypeAlias => crate::model::SymbolKind::TypeAlias,
                        CompletionKind::Constant => crate::model::SymbolKind::Constant,
                        _ => crate::model::SymbolKind::Variable,
                    },
                    location: crate::model::Location {
                        uri: uri.as_str().into(),
                        range,
                    },
                    container: None,
                });
            }
        }

        out
    }

    pub(crate) fn auto_import_items(
        &self,
        uri: &DocumentUri,
        text: &str,
        prefix: &str,
        visible: &BTreeSet<String>,
    ) -> (Vec<CompletionItem>, bool) {
        if !self.auto_import {
            return (Vec::new(), false);
        }

        let env = &self.environment;

        if prefix.chars().count() < MIN_PREFIX {
            return (Vec::new(), true);
        }

        // A request that may not compile does not read the module indexes either (a few
        // hundred milliseconds the first time): the idle warm-up does, and the client asks
        // again as the word grows.
        if !self.may_compile() && !self.index.borrow().warm {
            return (Vec::new(), true);
        }

        let sources = self.sources(env);
        let file = sources.key(Path::new(uri.path()));
        let here = file.parent().unwrap_or(Path::new("/")).to_path_buf();
        let lower = prefix.to_lowercase();
        let mut index = self.index.borrow_mut();
        let program = sources.program(&mut index, &file, &self.workspace_folders);
        let current = sources.scan(&mut index, &file);
        let mut import_counts: HashMap<String, u32> = HashMap::default();
        let mut imported: BTreeSet<String> = BTreeSet::new();

        let stdlib_dir = program.stdlib.as_deref().map(|s| sources.key(s));

        for f in program.closure.iter() {
            let imports = if stdlib_dir.as_ref().is_some_and(|s| f.starts_with(s)) {
                sources.imports_only(&mut index, f)
            } else {
                let scan = sources.scan(&mut index, f);

                Rc::new(super::import_list(&scan))
            };

            for (import, private) in imports.iter() {
                *import_counts.entry(import.clone()).or_insert(0) += 1;

                if *f == file || !private {
                    imported.insert(import.clone());
                }
            }
        }

        // (rank, source, declaration)
        let mut found: Vec<(Rank, Source, Decl)> = Vec::new();
        let matches = |d: &Decl| {
            let mut name = lowered(&d.name);

            lower.chars().all(|c| name.next() == Some(c)) && !visible.contains(&d.name)
        };
        // The project's other files. A stdlib the workspace holds is offered through its modules
        // below, not file by file; only a program inside one of its folders (a module's own
        // files) sees the files there.
        let module_dirs = program.module_dirs.clone();
        let stdlib = program
            .stdlib
            .as_deref()
            .map(|s| sources.key(s))
            .filter(|s| !program.dir.starts_with(s) || program.dir == *s);

        for f in sources.project_files(&mut index, &program.dir) {
            if f == file
                || module_dirs.iter().any(|d| f.starts_with(d))
                || stdlib.as_ref().is_some_and(|s| f.starts_with(s))
            {
                continue;
            }

            let scan = sources.scan(&mut index, &f);
            let source = if program.closure.contains(&f) {
                Source::Loaded(f.clone())
            } else if program.entries.contains(&f) || scan.declares_main {
                continue;
            } else {
                Source::Load(f.clone())
            };
            let rank = Rank::from(!matches!(source, Source::Loaded(_)));
            let declaration_root = if program.closure.contains(&f) {
                &program.root
            } else {
                &f
            };

            for d in scan.exports().filter(|d| matches(d)) {
                for declaration in sources.alias_documentation(
                    &mut index,
                    declaration_root,
                    &f,
                    d,
                    &program.dir.join("modules"),
                ) {
                    found.push((rank, source.clone(), declaration));
                }
            }
        }

        // Modules: the project's, then the stdlib's (one the project has hides it), never the
        // module the document is part of.
        let mut seen_modules: BTreeSet<String> = module_dirs
            .iter()
            .cloned()
            .chain(program.stdlib.as_deref().map(|s| sources.key(s)))
            .filter_map(|d| module_of(&file, &d))
            .collect();
        let mut sets: Vec<(Modules, bool)> = module_dirs
            .iter()
            .map(|d| (sources.user_modules(&mut index, d), true))
            .collect();
        let mut ranking = ModuleRanking::default();

        if let Some(stdlib) = &program.stdlib {
            let modules = sources.stdlib(&mut index, stdlib);

            ranking = sources
                .stdlib_ranking(&mut index, &modules)
                .with_project(import_counts.clone());
            sets.push((modules, false));
        }

        for (modules, user) in &sets {
            for module in modules.iter() {
                if !seen_modules.insert(module.name.clone())
                    || imported.contains(&module.name)
                    || !builds_for(module.only_os.as_deref(), program.os)
                {
                    continue;
                }

                let rank = if *user {
                    5
                } else {
                    ranking.rank(&module.name)
                };

                for d in module.decls.iter().filter(|d| matches(d)) {
                    found.push((rank, Source::Import(module.name.clone()), d.clone()));
                }
            }
        }

        drop(index);
        found.sort_by(|a, b| {
            lowered(&a.2.name)
                .cmp(lowered(&b.2.name))
                .then_with(|| (&a.2.name, a.0, &a.1).cmp(&(&b.2.name, b.0, &b.1)))
        });
        // Overloads (and `#if` variants) of one name in one place are one item showing every
        // signature; a procedure's kind wins over `print :: print_to_builder;`.
        let mut merged: Vec<(Rank, Source, Decl)> = Vec::with_capacity(found.len());

        for (rank, source, decl) in found {
            match merged.last_mut() {
                Some((_, s, d)) if *s == source && d.name == decl.name => {
                    if !d.signature.lines().any(|l| l == decl.signature)
                        && d.signature.lines().count() < MAX_OVERLOADS
                    {
                        d.signature = format!("{}\n{}", d.signature, decl.signature);
                    }

                    if d.doc.is_empty() {
                        d.doc = decl.doc;
                    }

                    if decl.kind == CompletionKind::Function {
                        d.kind = decl.kind;
                    }

                    d.call = match (d.call.take(), decl.call) {
                        (Some(a), Some(b)) => Some(a.overloaded(&b)),
                        (a, b) => a.or(b),
                    };
                }
                _ => merged.push((rank, source, decl)),
            }
        }

        let mut found = merged;
        let incomplete = found.len() > MAX_ITEMS;

        found.truncate(MAX_ITEMS);
        // Where a new `#import` and `#load` go: after the last of their kind at the top level.
        let last =
            |list: &[exports::Directive]| list.iter().filter(|d| !d.nested).map(|d| d.end).max();
        let after_imports = last(&current.imports);
        let after_loads = last(&current.loads).or(after_imports);
        let items = found
            .into_iter()
            .filter_map(|(rank, source, decl)| {
                let fence = format!("```jai\n{}\n```", decl.signature);
                let doc = if decl.doc.is_empty() {
                    String::new()
                } else {
                    format!("\n\n{}", decl.doc)
                };
                let (statement, after, description, detail) = match &source {
                    Source::Loaded(path) => {
                        let shown = project::relative(&here, path);

                        return Some(CompletionItem {
                            label: decl.name.clone(),
                            kind: decl.kind,
                            detail: decl.signature.lines().next().unwrap_or_default().into(),
                            documentation: Some(format!(
                                "From `{shown}`, which the program already loads.\n\n{fence}{doc}"
                            )),
                            label_description: Some(shown),
                            call: decl.call.clone(),
                            ..CompletionItem::default()
                        });
                    }
                    Source::Load(path) => {
                        let shown = project::relative(&here, path);

                        (
                            format!("#load \"{shown}\";"),
                            after_loads,
                            shown.clone(),
                            format!("auto-import: #load \"{shown}\""),
                        )
                    }
                    Source::Import(module) => (
                        format!("#import \"{module}\";"),
                        after_imports,
                        module.clone(),
                        format!("auto-import from {module}"),
                    ),
                };
                let (offset, new_text) =
                    crate::suggestion_fixes::insertion(text, after, current.first_code, &statement);
                let range = self.range_of(uri, Span::new(offset, offset))?;

                Some(CompletionItem {
                    label: decl.name.clone(),
                    kind: decl.kind,
                    detail,
                    documentation: Some(format!("Adds `{statement}`\n\n{fence}{doc}")),
                    label_description: Some(description),
                    // After every in-scope name; then by name, closest source first.
                    sort_text: Some(format!("~{}\u{1}{rank:014}", decl.name)),
                    additional_edits: vec![TextEdit {
                        range,
                        new_text,
                    }],
                    call: decl.call.clone(),
                    ..CompletionItem::default()
                })
            })
            .collect();

        (items, incomplete)
    }
}

/// `name` in lower case, a character at a time: a declaration's name is matched and sorted
/// without keeping a lower-case copy of each of the library's names.
fn lowered(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars().flat_map(char::to_lowercase)
}
