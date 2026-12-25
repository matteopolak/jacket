//! From paths on the command line to the roots to compile and the files to report on.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use jaic::project::{
    self, DiskFs, LoadCache, Program, ProgramInputs, ProjectFs, Root, RootOptions, program_for,
    resolve_program,
};
use jaic::target::{TargetCpu, TargetOs, cpu_name, os_name};
use jaic::test_notes::{
    TargetNotes, file_runs_on, header_notes, header_target_notes, in_compile_fail_folder, is_golden,
};

use super::Options;
use super::marked_target::{Marked, marked_target};
use crate::config::Configs;

/// The identity of a file in a run: its real path, as `jaic::paths::file_identity` gives it.
pub(super) fn canonical(path: &Path) -> PathBuf {
    DiskFs.key(path)
}

/// What the `// test:` header of a file says, read once per run.
pub(super) struct FileNotes {
    /// Where the file runs.
    pub(super) target: TargetNotes,
    /// Target notes that did not parse; they were ignored.
    pub(super) problems: Vec<String>,
    /// Marked `compile_fail`, `should_fail` or `xfail`, or in `tests/compile_fail/`: a negative
    /// fixture.
    negative: bool,
}

impl FileNotes {
    fn read(path: &Path) -> Self {
        let source = std::fs::read_to_string(path).unwrap_or_default();
        let (target, problems) = header_target_notes(&source);
        let negative = in_compile_fail_folder(path)
            || header_notes(&source).iter().any(|note| {
                matches!(
                    note.split('(').next().unwrap_or(""),
                    "compile_fail" | "should_fail" | "xfail"
                )
            });

        FileNotes {
            target,
            problems,
            negative,
        }
    }

    /// Whether a directory scan leaves the file out: negative and fault fixtures intentionally
    /// violate the rules it checks, and a file whose notes name no system the compiler can target
    /// (`only(.WINDOWS) only(.WASM)`) compiles nowhere it would run. Explicit file arguments remain available
    /// for investigating either.
    fn left_out(&self, host: (TargetOs, TargetCpu)) -> bool {
        self.negative || marked_target(&self.target, host.0, host.1) == Marked::Nowhere
    }
}

/// The unit test files `jacket test` builds as one program with `file` for `system`: those
/// directly in the same `tests` folder that are not golden tests and run there, sorted. Empty
/// when `file` is not one of them. They share one scope, so a test file may use what a sibling
/// imports or defines.
pub(super) fn unit_group(file: &Path, system: (TargetOs, TargetCpu)) -> Vec<PathBuf> {
    let Some(dir) = file.parent() else {
        return Vec::new();
    };

    if dir.file_name().is_none_or(|name| name != "tests") {
        return Vec::new();
    }

    let unit = |path: &Path| {
        let text = std::fs::read_to_string(path).unwrap_or_default();

        !is_golden(&text)
            && !FileNotes::read(path).negative
            && file_runs_on(&text, os_name(system.0), cpu_name(system.1))
    };
    let mut group: Vec<PathBuf> = jaic::paths::jai_files_under(dir, &mut |_: &Path| false)
        .into_iter()
        .filter(|path| path.parent() == Some(dir))
        .map(|path| canonical(&path))
        .filter(|path| unit(path))
        .collect();

    group.sort();

    if group.contains(&canonical(file)) {
        group
    } else {
        Vec::new()
    }
}

/// The notes of the files of a run, by canonical path.
pub(super) type Notes = BTreeMap<PathBuf, FileNotes>;

/// The `.jai` files `path` names, sorted: a file is itself, however the configuration's
/// `exclude` reads; a directory stands for the files under it that are not excluded and that
/// git does not ignore (the visible files of a project, not its build output or downloads).
fn expand(
    path: &Path,
    config: &Configs,
    host: (TargetOs, TargetCpu),
    notes: &mut Notes,
    out: &mut BTreeSet<PathBuf>,
) {
    if path.is_dir() {
        let mut excluded = |p: &Path| config.excluded(&canonical(p));
        let files = match jaic::paths::jai_files_in_git(path, &mut excluded) {
            Ok(Some(files)) => files,
            Ok(None) => jaic::paths::jai_files_under(path, &mut excluded),
            Err(message) => {
                config.fail(message);
                return;
            }
        };

        for file in &files {
            let file = canonical(file);

            if !utf8(&file, config) {
                continue;
            }

            let read = notes
                .entry(file.clone())
                .or_insert_with(|| FileNotes::read(&file));

            if !read.left_out(host) {
                out.insert(file);
            }
        }
    } else if path.is_file() {
        let file = canonical(path);

        if utf8(&file, config) {
            out.insert(file);
        }
    }
}

/// Whether `file` can be linted: findings and fixes name their files as text, so a path that is
/// not UTF-8 is refused rather than skipped or written under another name.
fn utf8(file: &Path, config: &Configs) -> bool {
    let valid = file.to_str().is_some();

    if !valid {
        config.fail(format!(
            "the path `{}` is not valid UTF-8, so jailint cannot lint it\nhelp: rename it, or leave it out with `exclude`",
            file.display()
        ));
    }

    valid
}

/// What the import folders of a program rooted at `path` are made of: the `import-path` of the
/// nearest `jacket.toml`, the `-import_dir`s of the run and the standard library.
fn program_inputs(options: &Options, configs: &Configs, path: &Path) -> ProgramInputs {
    let mut inputs = ProgramInputs::for_file(&jaic::sema::NativeFs, path, &options.stdlib);

    inputs.configured.clone_from(&configs.at(path).import_dirs);
    inputs.packages = configs
        .at(path)
        .package_imports
        .iter()
        .map(|(dir, paths)| jaic::sema::PackageImports {
            dir: dir.clone(),
            import_paths: paths.clone(),
        })
        .collect();
    inputs.bindings.clone_from(&configs.at(path).bindings);
    inputs.extra.extend(options.import_dirs.iter().cloned());
    inputs
}

/// The program the linter compiles `file` as, with its import folders.
fn program_of(options: &Options, configs: &Configs, file: &Path, cache: &mut LoadCache) -> Program {
    let inputs = program_inputs(options, configs, file);
    let mut dirs = inputs.configured.clone();

    dirs.extend(inputs.extra.iter().cloned());
    dirs.push(inputs.stdlib.clone());
    resolve_program(&DiskFs, file, &RootOptions::linter(dirs), &inputs, cache)
}

// A flat file under an import directory can also be a standalone test.
// Keep its module checking semantics, but identify its process entry separately
// for lifetime proofs: the virtual importer has a different main module.
pub(super) fn declares_entry(text: &str, entry: &str) -> bool {
    let Ok(file) = jaic::parser::parse_file(jaic::source::FileId(0), text) else {
        return false;
    };

    file.stmts.iter().any(|stmt| {
        let jaic::ast::StmtKind::Decl(decl) = &stmt.kind else {
            return false;
        };

        decl.names.iter().any(|n| n.name.as_str() == entry)
            && decl.value.get().is_some_and(
                |v| matches!(&v.kind, jaic::ast::ExprKind::Proc(proc) if proc.has_body()),
            )
    })
}

/// The module search path `file`'s program is compiled with, before the compiler gets it.
pub fn root_import_paths(options: &Options, file: &Path) -> Vec<PathBuf> {
    let configs = Configs::new(&options.config);

    program_of(
        options,
        &configs,
        &canonical(file),
        &mut LoadCache::default(),
    )
    .import_dirs
}

/// The system `file` is compiled for when `host` is asked for; `None` if it runs nowhere.
fn system_of(
    file: &Path,
    host: (TargetOs, TargetCpu),
    notes: &mut Notes,
) -> Option<(TargetOs, TargetCpu)> {
    let read = notes
        .entry(file.to_path_buf())
        .or_insert_with(|| FileNotes::read(file));

    marked_target(&read.target, host.0, host.1).system(host)
}

/// Roots to compile and the files to report on.
pub(super) fn plan(
    options: &Options,
    configs: &Configs,
    entries: Option<&[PathBuf]>,
) -> (Vec<Program>, BTreeSet<PathBuf>, Notes) {
    let mut listed = BTreeSet::new();
    let mut notes = Notes::new();
    let host = (options.compiler_options.os, options.compiler_options.cpu);

    for p in &options.paths {
        expand(p, configs, host, &mut notes, &mut listed);
    }

    let loaded_by_listed =
        project::reachable_from_any(&DiskFs, listed.iter().map(PathBuf::as_path), usize::MAX);

    let mut loader_cache = LoadCache::default();
    let mut roots: Vec<Program> = if let Some(entries) = entries {
        entries
            .iter()
            .map(|entry| {
                let entry = canonical(entry);
                let program = program_of(options, configs, &entry, &mut loader_cache);

                match &program.root {
                    Root::Module {
                        entry: module, ..
                    } if *module == entry => program,
                    _ => {
                        let inputs = program_inputs(options, configs, &entry);
                        program_for(Root::Program(entry), &inputs)
                    }
                }
            })
            .collect()
    } else if let Some(source) = &options.source {
        let source = canonical(source);
        let inputs = program_inputs(options, configs, &source);

        vec![program_for(Root::Program(source), &inputs)]
    } else {
        let candidates: BTreeSet<&PathBuf> = listed.difference(&loaded_by_listed).collect();

        candidates
            .iter()
            .filter(|f| {
                // One program stands for the unit tests of a folder that are compiled for one
                // system: the first of them.
                let Some(system) = system_of(f, host, &mut notes) else {
                    return true;
                };

                unit_group(f, system)
                    .iter()
                    .find(|g| {
                        candidates.contains(g) && system_of(g, host, &mut notes) == Some(system)
                    })
                    .is_none_or(|first| first == **f)
            })
            .map(|f| program_of(options, configs, f, &mut loader_cache))
            .collect()
    };

    let mut report = listed;

    report.extend(loaded_by_listed);
    // A file named on the command line stays, however `exclude` reads; one found by walking a
    // folder or `#load`ed by a listed file does not.
    let named: BTreeSet<PathBuf> = options
        .paths
        .iter()
        .filter(|p| p.is_file())
        .map(|p| canonical(p))
        .collect();

    report.retain(|f| named.contains(f) || !configs.excluded(f));
    let root_files = roots.iter().map(Program::path);

    for file in report.iter().map(PathBuf::as_path).chain(root_files) {
        notes
            .entry(file.to_path_buf())
            .or_insert_with(|| FileNotes::read(file));
    }

    // A file two programs compile is reported from the earlier one, so the programs compiled for
    // the system asked for come first.
    let elsewhere = |root: &Program| {
        let system = marked_target(&notes[root.path()].target, host.0, host.1);

        matches!(system, Marked::Other(..))
    };

    roots.sort_by(|a, b| (elsewhere(a), &a.root).cmp(&(elsewhere(b), &b.root)));
    roots.dedup_by(|a, b| a.root == b.root);
    // A file the scan left out is not reported, so its notes are not either.
    notes.retain(|file, _| report.contains(file) || roots.iter().any(|r| r.path() == file));
    (roots, report, notes)
}

#[cfg(test)]
mod tests {
    use super::declares_entry;

    #[test]
    fn an_entry_needs_a_procedure_with_a_body() {
        assert!(declares_entry("main :: () {}", "main"));
        assert!(!declares_entry("main :: () #foreign lib;", "main"));
        assert!(!declares_entry("other :: () {}", "main"));
        assert!(!declares_entry("main :: (", "main"));
    }
}
