//! Lint one compiled root: check every program it built and lint the files it owns.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use jaic::fxhash::HashSet;
use jaic::meaning::rules::unreachable_declaration as unreachable;
use jaic::paths::CanonCache;
use jaic::project::Program;
use jaic::sema::Compiler;
use jaic::source::Applicability;
use jaic::source::Span;

use super::asserts::{AssertFailure, failures_of};
use super::claims::{Claims, Release};
use super::compile::{Compiled, RunCaches, compile_root};
use super::marked_target::{Marked, marked_target};
use super::plan::{Notes, canonical};
use super::{CheckedContext, CompileError, Options};
use crate::config::Configs;
use crate::{Edit, Fix, Level, Lint, Pass, ProgramSummaries, SecondaryLabel, lint_files};

/// What linting one root found.
pub(super) struct RootResult {
    pub(super) lints: Vec<Lint>,
    /// Text of every file a lint of this root points into, by path.
    pub(super) texts: BTreeMap<String, String>,
    pub(super) error: Option<String>,
    /// Compile errors in the files this root owns.
    pub(super) errors: Vec<CompileError>,
    pub(super) contexts: Vec<CheckedContext>,
    pub(super) failures: Vec<AssertFailure>,
    /// Notes compile-time code read, in any file this root compiled: `(path, start, end)`.
    /// A file shared by several roots is linted by one, but its notes may be read by another.
    pub(super) read_notes: BTreeSet<(String, usize, usize)>,
}

/// What every root of a run shares.
pub(super) struct Shared<'a> {
    pub(super) options: &'a Options,
    pub(super) configs: &'a Configs,
    /// The files to report on.
    pub(super) report: &'a BTreeSet<PathBuf>,
    pub(super) notes: &'a Notes,
    pub(super) canon: &'a CanonCache,
    pub(super) caches: &'a RunCaches,
    pub(super) claims: &'a Claims,
    /// Lint the files; otherwise only their compile errors are wanted.
    pub(super) lints: bool,
}

/// Frees the tokens kept for the files another program reports.
fn forget_unowned(
    compiler: &mut Compiler,
    files: &[(jaic::source::FileId, PathBuf)],
    owned: &HashSet<PathBuf>,
) {
    compiler.ide_forget_lexed_sources(|file| {
        !files
            .iter()
            .any(|(id, path)| *id == file && owned.contains(path))
    });
}

/// Compile `root` with lint facts and lint the files in `report` it compiled, following the
/// workspaces its metaprogram creates (`build.jai` compiling the real program).
pub(super) fn lint_root(root: &Program, index: usize, shared: &Shared) -> RootResult {
    let Shared {
        options,
        configs,
        report,
        notes,
        canon,
        caches,
        claims,
        lints: lint,
    } = *shared;
    let _release = Release {
        claims,
        index,
    };
    let limits = options.limits;
    // A file that says it is for another system (`// test: only(.WINDOWS)`) is compiled for it,
    // as a program or, when it sits in an import folder, as the module it counts as.
    let (os, cpu) = match marked_target(
        &notes[root.path()].target,
        options.compiler_options.os,
        options.compiler_options.cpu,
    ) {
        Marked::Other(os, cpu) => (Some(os), Some(cpu)),
        // A file named on the command line that no target runs is still compiled on the host.
        _ => (None, None),
    };
    let Compiled {
        mut compiler,
        workspaces,
        done,
        reports,
        error,
        stopping,
        host,
        appended,
    } = compile_root(root, options, (os, cpu), Some(report), canon, caches, false);
    let mut error = error;
    let top_complete = error.is_none();

    if top_complete
        && let Err(message) =
            jaic::build::finish_all(&workspaces, &mut compiler.ct.interp.step_budget)
    {
        error = Some(message);
    }

    // The workspaces' programs first: a file both compile is the target program's.
    let mut compilers: Vec<(Box<Compiler>, bool)> = std::mem::take(&mut *done.borrow_mut());

    if error.is_none()
        && let Some((_, true)) = compilers.iter().find(|(_, failed)| *failed)
    {
        error = reports
            .borrow()
            .first()
            .map(|r| r.lines().next().unwrap_or_default().to_string())
            .or_else(|| Some("a workspace failed to compile".into()));
    }

    compilers.reverse();
    compilers.push((compiler, !top_complete));

    // Check every program first: which files this root compiled settles which it reports.
    struct Checked {
        compiler: Box<Compiler>,
        complete: bool,
        /// Facts cover every requested file, including loads outside the root folder.
        files: Vec<(jaic::source::FileId, PathBuf)>,
        diagnostics: Vec<jaic::diagnostics::Diagnostic>,
    }

    let mut checked = Vec::new();
    let mut failures = Vec::new();
    let top = compilers.len() - 1;

    for (i, (mut compiler, failed)) in compilers.into_iter().enumerate() {
        failures.extend(failures_of(&compiler, root.path()));
        let mut diagnostics = compiler.ide_check_all();

        if i == top
            && let Some(stopping) = &stopping
        {
            diagnostics.insert(0, (**stopping).clone());
        }

        let complete = !failed && diagnostics.is_empty();

        if error.is_none()
            && let Some(diagnostic) = diagnostics.first()
        {
            error = Some(diagnostic.message.clone());
        }

        // A cross build's source table also holds the copies its `#run,host` compiler loaded,
        // which this compiler knows nothing about.
        let files = (0..compiler.src.sources.len() as u32)
            .map(jaic::source::FileId)
            .filter(|&f| compiler.src.file_info(f).is_some())
            .filter_map(|f| {
                let file = compiler.src.sources.get(f).path.as_file()?;
                let path = canon.get_or_insert_with(file, canonical);

                report.contains(&path).then_some((f, path))
            })
            .collect();

        checked.push(Checked {
            compiler,
            complete,
            files,
            diagnostics,
        });
    }

    // The check ends here: one notice for the root, whatever the evaluation that ran into the
    // limit was. The rules after it ask the compilers more, which the limit no longer bounds.
    if jaic::ide::lint_compile::end_check(&host) {
        error = Some(limits.stopped_notice(jaic::source::Span::NONE).message);
    }

    // A note and the compile-time code that read it are usually in different workspaces.
    if lint {
        jaic::ide::share_note_reads(
            &mut checked
                .iter_mut()
                .map(|c| &mut *c.compiler)
                .collect::<Vec<_>>(),
        );
    }

    let compiled: BTreeSet<PathBuf> = checked
        .iter()
        .flat_map(|c| c.files.iter().map(|(_, path)| path.clone()))
        .collect();

    claims.publish(index, compiled.iter().cloned());
    let owned = claims.owned(index, &compiled);
    let mut lints = Vec::new();
    let mut texts = BTreeMap::new();
    let mut errors = Vec::new();
    let mut contexts = Vec::new();
    let mut read_notes = BTreeSet::new();

    for Checked {
        mut compiler,
        complete,
        files,
        diagnostics,
    } in checked
    {
        forget_unowned(&mut compiler, &files, &owned);
        // Deprecation warnings go to the migrations, which answer them with a rewrite.
        let deprecations: Vec<jaic::diagnostics::Diagnostic> = compiler
            .diag
            .warnings
            .iter()
            .filter(|w| w.code == jaic::diagnostics::Code::DeprecatedUse)
            .cloned()
            .collect();

        for d in diagnostics.iter().chain(&deprecations) {
            if d.severity != jaic::diagnostics::Severity::Error
                && d.code != jaic::diagnostics::Code::DeprecatedUse
            {
                continue;
            }

            // An error inside a macro body is reported at the call; the migrations need the
            // place in the body that the innermost expansion note points at.
            let span = d
                .notes
                .iter()
                .rev()
                .find(|(_, note)| note.starts_with("in the expansion of"))
                .map_or(d.span, |&(span, _)| span);

            if span.file == jaic::source::Span::NONE.file {
                continue;
            }

            let Some((_, path)) = files.iter().find(|(f, _)| *f == span.file) else {
                continue;
            };

            if owned.contains(path) {
                errors.push(CompileError {
                    path: path.clone(),
                    start: span.start as usize,
                    end: span.end as usize,
                    code: d.code.name(),
                    message: d.message.clone(),
                    data: d.data,
                });
            }
        }

        for (f, path) in &files {
            if owned.contains(path) {
                let text = own_text(&compiler, (*f, path), appended.as_ref(), canon);

                texts.insert(path.to_string_lossy().into_owned(), text);
            }
        }

        for (f, path) in files.iter().filter(|_| lint) {
            for (span, _) in compiler.ide_note_readers_in(*f) {
                read_notes.insert((
                    path.to_string_lossy().into_owned(),
                    span.start as usize,
                    span.end as usize,
                ));
            }
        }

        // Whether anything reaches a declaration is a question for every program that compiles
        // its file, so each context records what it found dead, owned files or not.
        let wants_reach = lint
            && files.iter().any(|(_, path)| {
                configs.at(path).levels.level(
                    jaic::lints::lint("unreachable_declaration").expect("registered"),
                    Some(path),
                ) != Level::Allow
            });
        let library = (wants_reach && options.library)
            .then(|| judged_library(&compiler, &files, options, canon));
        let reach = wants_reach
            .then(|| unreachable::analyze(&mut compiler, complete, library.as_ref()))
            .flatten();
        let dead = wants_reach.then(|| {
            reach
                .iter()
                .flat_map(|r| &r.dead)
                .filter_map(|d| {
                    let (_, path) = files.iter().find(|(f, _)| *f == d.file)?;

                    Some((
                        path.to_string_lossy().into_owned(),
                        d.name.start as usize,
                        d.name.end as usize,
                    ))
                })
                .collect::<BTreeSet<_>>()
        });

        contexts.push(CheckedContext {
            dead: dead.filter(|_| reach.is_some()),
            root: root.path().to_path_buf(),
            os: compiler.options.os,
            cpu: compiler.options.cpu,
            complete,
            visited_files: files.iter().map(|(_, path)| path.clone()).collect(),
        });
        // Files an earlier root compiled are linted, and reported, from that root.
        let own: Vec<jaic::source::FileId> = files
            .iter()
            .filter(|(_, path)| owned.contains(path))
            .map(|&(f, _)| f)
            .collect();

        if lint && !own.is_empty() {
            let entry = stub_entry(&compiler, root, &files);
            let summaries = ProgramSummaries::for_one_pass();
            let mut found = lint_files(
                &mut compiler,
                Pass::new(&summaries, complete).of_program(entry, reach),
                &own,
                configs,
            );

            for l in &mut found {
                l.path = canon
                    .get_or_insert_with(Path::new(&l.path), canonical)
                    .to_string_lossy()
                    .into_owned();
            }

            lints.extend(found);
            lints.extend(compiler_warnings(&compiler, &own, configs, canon));
        }

        if lint && options.jobs == 1 {
            crate::facts::profile_retained(&mut compiler, root.path(), complete);
        }

        // Drop the compiler now: they hold the workspace registry, which held them.
        drop(compiler);
    }

    errors.sort_by(|a, b| (&a.path, a.start, a.code).cmp(&(&b.path, b.start, b.code)));
    errors.dedup_by(|a, b| a.path == b.path && a.start == b.start && a.code == b.code);
    RootResult {
        lints,
        texts,
        error,
        errors,
        contexts,
        failures,
        read_notes,
    }
}

/// Whether `d` is a warning. The compiler also keeps the rejections it reads past in its list of
/// warnings; those are errors, settle the compile's result, and have no level to look up.
fn is_warning(d: &jaic::diagnostics::Diagnostic) -> bool {
    d.severity == jaic::diagnostics::Severity::Warning
}

/// The compiler's warnings in `files`, at the levels the settings give them, as findings named
/// by their code. Only the command line reports them: the language server already shows
/// the compiler's diagnostics.
fn compiler_warnings(
    compiler: &Compiler,
    files: &[jaic::source::FileId],
    configs: &Configs,
    canon: &CanonCache,
) -> Vec<Lint> {
    let path_of = |file| {
        let path = compiler.src.sources.get(file).path.as_file()?;

        Some(
            canon
                .get_or_insert_with(path, canonical)
                .to_string_lossy()
                .into_owned(),
        )
    };
    let mut lints = Vec::new();
    let mut silencer = jaic::suppress::Silencer::default();

    for warning in &*compiler.diag.warnings {
        if !is_warning(warning)
            || !files.contains(&warning.span.file)
            || silencer.silences(compiler, warning)
        {
            continue;
        }

        let Some(path) = path_of(warning.span.file) else {
            continue;
        };
        let level = configs
            .at(Path::new(&path))
            .compiler_level(warning.code, Path::new(&path));

        if level == Level::Allow {
            continue;
        }

        let warning = warning.clone();
        let mut notes = Vec::new();
        let mut secondary = Vec::new();

        for (span, message) in warning.notes.iter().chain(warning.secondary_labels()) {
            if let Some(path) = (*span != Span::NONE).then(|| path_of(span.file)).flatten() {
                secondary.push(SecondaryLabel {
                    path,
                    text: compiler.src.sources.get(span.file).text.clone(),
                    start: span.start as usize,
                    end: span.end as usize,
                    message: message.clone(),
                });
            } else {
                notes.push(message.clone());
            }
        }

        // The suggestions come first, as the compiler prints them; the first one's edits are the
        // fix when they all stay in this file.
        let suggestions: Vec<_> = warning.suggestions().iter().filter(|s| s.listed).collect();
        let fix = suggestions.first().and_then(|s| {
            let edits = s
                .edits
                .iter()
                .map(|edit| match edit {
                    jaic::source::Edit::Replace {
                        span,
                        text,
                    } if span.file == warning.span.file => Some(Edit {
                        start: span.start as usize,
                        end: span.end as usize,
                        text: text.clone(),
                    }),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;

            Some(Fix {
                title: s.title.clone(),
                edits,
                machine_applicable: s.applicability == Applicability::MachineApplicable,
            })
        });
        let help: Vec<String> = suggestions
            .iter()
            .map(|s| s.title.clone())
            .chain(warning.help.iter().cloned())
            .collect();

        lints.push(Lint {
            rule: warning.code.name(),
            level,
            path,
            start: warning.span.start as usize,
            end: warning.span.end as usize,
            message: warning.message,
            label: warning.label.map(String::from),
            help: (!help.is_empty()).then(|| help.join("\n")),
            notes,
            secondary,
            fix,
            alternatives: Vec::new(),
        });
    }

    lints
}

/// The text of `file` as it is on disk (or in the overlay), which `--fix` writes back: without
/// the `#load`s `compile_root` added to a unit test file.
fn own_text(
    compiler: &Compiler,
    (file, path): (jaic::source::FileId, &Path),
    appended: Option<&(PathBuf, usize)>,
    canon: &CanonCache,
) -> String {
    let mut text = compiler.src.sources.get(file).text.to_string();

    if let Some((entry, len)) = appended
        && canon.get_or_insert_with(entry, canonical) == canon.get_or_insert_with(path, canonical)
    {
        text.truncate(*len);
    }

    text
}

/// The text of every Jai file under `dir` that `loaded` does not have, in path order.
fn unloaded_texts(dir: &Path, loaded: &BTreeSet<PathBuf>) -> Vec<String> {
    let mut texts = Vec::new();
    let mut folders = vec![dir.to_path_buf()];

    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();

        paths.sort();

        for path in paths {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "jai")
                && !loaded.contains(&canonical(&path))
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                texts.push(text);
            }
        }
    }

    texts
}

/// The files of a `--library` run the requested paths cover, and the library's files no
/// program loaded, for judging what nothing reaches.
fn judged_library(
    compiler: &Compiler,
    files: &[(jaic::source::FileId, PathBuf)],
    options: &Options,
    canon: &CanonCache,
) -> unreachable::Library {
    let loaded: BTreeSet<PathBuf> = (0..compiler.src.sources.len() as u32)
        .filter_map(|f| {
            let file = compiler
                .src
                .sources
                .get(jaic::source::FileId(f))
                .path
                .as_file()?;

            Some(canon.get_or_insert_with(file, canonical))
        })
        .collect();
    let requested: Vec<PathBuf> = options
        .paths
        .iter()
        .map(|p| canon.get_or_insert_with(p, canonical))
        .collect();

    unreachable::Library {
        judged: files
            .iter()
            .filter(|(_, path)| requested.iter().any(|r| path.starts_with(r)))
            .map(|(f, _)| *f)
            .collect(),
        unloaded: unloaded_texts(&options.stdlib, &loaded),
    }
}

/// The root's own file when it is a module file that declares the entry point and the program's
/// main module has a stub root: the file the entry point is in.
fn stub_entry(
    compiler: &Compiler,
    root: &Program,
    files: &[(jaic::source::FileId, PathBuf)],
) -> Option<jaic::source::FileId> {
    let is_module_file = matches!(&root.root, jaic::project::Root::Module { entry, .. } if !jaic::paths::is_module_entry(entry));
    let own = files.iter().find(|(_, path)| path == root.path());

    if is_module_file
        && own.is_some_and(|(id, _)| {
            super::plan::declares_entry(
                &compiler.src.sources.get(*id).text,
                &compiler.options.entry_point,
            )
        })
        && compiler.src.files.iter().any(|f| {
            Some(f.module) == compiler.ns.main_module
                && compiler
                    .src
                    .sources
                    .get(f.id)
                    .path
                    .as_file()
                    .is_some_and(|p| {
                        p.file_name()
                            .is_some_and(|n| n == jaic::project::MODULE_ROOT_STUB)
                    })
        })
    {
        own.map(|(id, _)| *id)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use jaic::diagnostics::{Code, Diagnostic};
    use jaic::source::Span;

    use super::is_warning;

    #[test]
    fn a_rejected_form_the_checker_read_past_is_not_a_warning() {
        let rejected = Diagnostic::new(Code::SpreadWithOtherArguments, Span::NONE, "rejected");
        let warning = Diagnostic::new(Code::UnreachableStatements, Span::NONE, "warned");

        assert!(!is_warning(&rejected));
        assert!(is_warning(&warning));
    }

    /// Every warning the compiler can record, from its own list, has a level to look up.
    #[test]
    fn every_compiler_warning_has_a_level() {
        let config = crate::config::Config::default();

        for code in Code::ALL
            .iter()
            .copied()
            .filter(|c| c.severity() == jaic::diagnostics::Severity::Warning && c.area() != "tools")
        {
            config.compiler_level(code, std::path::Path::new("main.jai"));
        }
    }
}
