//! The passes that compile once per target system: `platform_leak` over portable roots, and
//! `unportable_run` over every root, whose findings are then the same on every machine.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;

use jaic::fxhash::{HashMap, HashSet};
use jaic::interp::portability::Machine;
use jaic::paths::CanonCache;
use jaic::project::Program;
use jaic::sema::ImportEdge;
use jaic::target::TargetOs;

use super::Options;
use super::asserts::{AssertFailure, failures_of};
use super::compile::{Compiled, RunCaches, compile_root};
use crate::config::Configs;
use crate::{Level, Lint};

/// What one root's compile for one system found.
type LeakRun = (
    usize,
    TargetOs,
    Vec<ImportEdge>,
    Vec<AssertFailure>,
    Vec<crate::RunLint>,
);

/// Compile roots once per target system, with failing `#assert`s recorded rather than
/// stopping the compile.
///
/// For `platform_leak`, the roots whose entry file is portable: report the imports (or files)
/// that portable code should not have, as [`rules::platform_leak`] explains. For
/// `unportable_run`, every root when a reported file has a `#run`: report the runs that call
/// what some machine cannot (`rules::unportable_run`).
pub(super) fn leak_pass(
    (roots, report): (&[Program], &BTreeSet<PathBuf>),
    options: &Options,
    configs: &Configs,
    canon: &CanonCache,
    lints: &mut Vec<Lint>,
    texts: &mut BTreeMap<String, Arc<str>>,
    failed_asserts: &mut Vec<AssertFailure>,
) {
    use crate::rules::platform_leak::{Leak, Probe, analyze};
    let config = &options.config;
    let find = |name| crate::RULES.iter().find(|r| r.name == name);
    let on = |rule: &'static crate::RuleInfo| {
        report
            .iter()
            .any(|f| configs.at(f).level_at(rule, f) != Level::Allow)
    };
    let (Some(rule), Some(runs_rule)) = (find("platform_leak"), find("unportable_run")) else {
        return;
    };
    let leaks = !config.portability.portable.is_empty() && on(rule);
    let unportable = on(runs_rule)
        && report
            .iter()
            .any(|f| std::fs::read_to_string(f).is_ok_and(|text| text.contains("#run")));

    if !leaks && !unportable {
        return;
    }

    // The pass compiles every target, the machine's own among them: what the first compile
    // found for that one alone would differ between machines.
    if unportable {
        lints.retain(|l| l.rule != runs_rule.name);
    }

    let probe = Probe::new(config);
    let mut jobs: Vec<(usize, TargetOs)> = Vec::new();

    for (i, root) in roots.iter().enumerate() {
        let entry = root.path();
        let portable = leaks && configs.at(entry).level_at(rule, entry) != Level::Allow;

        for &os in config.portability.targets() {
            if unportable || (portable && probe.portable(entry, os)) {
                jobs.push((i, os));
            }
        }
    }

    let next = std::sync::atomic::AtomicUsize::new(0);
    let collected: Mutex<Vec<LeakRun>> = Mutex::new(Vec::new());
    let workers = options.workers().min(jobs.len().max(1));

    jaic::pool::get().scope(|s| {
        for _ in 0..workers {
            let (jobs, next, collected) = (&jobs, &next, &collected);

            s.spawn(move |_| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(index, os)) = jobs.get(i) else {
                        break;
                    };
                    let root = &roots[index];

                    if options.verbose {
                        eprintln!(
                            "jailint: checking {} for {}",
                            root.path().display(),
                            jaic::target::os_name(os)
                        );
                    }

                    let Compiled {
                        mut compiler,
                        workspaces,
                        done,
                        ..
                    } = compile_root(
                        root,
                        options,
                        Some(os),
                        None,
                        None,
                        canon,
                        &RunCaches::default(),
                    );

                    // Also after a failed build: the workspaces it made before failing hold
                    // runs of their own.
                    let _ =
                        jaic::build::finish_all(&workspaces, &mut compiler.ct.interp.step_budget);

                    let mut compilers = std::mem::take(&mut *done.borrow_mut());

                    compilers.push((compiler, false));
                    let mut edges = Vec::new();
                    let mut failures = Vec::new();

                    let mut found = Vec::new();

                    for (compiler, _) in &compilers {
                        edges.extend(compiler.import_edges());
                        failures.extend(failures_of(compiler, root.path()));

                        if unportable {
                            found.extend(run_lints(compiler, report, configs));
                        }
                    }

                    drop(compilers);
                    collected
                        .lock()
                        .expect("no thread panicked holding the lock")
                        .push((index, os, edges, failures, found));
                }
            });
        }
    });
    let mut runs = collected.into_inner().unwrap_or_default();

    runs.sort_by(|a, b| (a.0, jaic::target::os_name(a.1)).cmp(&(b.0, jaic::target::os_name(b.1))));
    let mut read: BTreeMap<PathBuf, Option<Arc<str>>> = BTreeMap::new();
    let mut text_of = |path: &Path, texts: &BTreeMap<String, Arc<str>>| -> Option<Arc<str>> {
        read.entry(path.to_path_buf())
            .or_insert_with(|| {
                texts
                    .get(path.to_string_lossy().as_ref())
                    .cloned()
                    .or_else(|| std::fs::read_to_string(path).ok().map(Arc::from))
            })
            .clone()
    };
    let mut seen = HashSet::default();

    // One finding a `#run`, from the first system in name order that has one.
    let mut reported = HashMap::default();

    for (index, os, edges, failures, found) in runs {
        for found in found {
            // The file may not have compiled for the linter's own target, which then left
            // no text to show the finding in.
            texts
                .entry(found.lint.path.clone())
                .or_insert_with(|| found.text.clone());
            add_run(lints, &mut reported, found);
        }

        let entry = roots[index].path();

        if !leaks
            || configs.at(entry).level_at(rule, entry) == Level::Allow
            || !probe.portable(entry, os)
        {
            continue;
        }

        let asserts: Vec<_> = failures
            .iter()
            .filter(|f| f.about_os)
            .map(|f| jaic::sema::FailedAssert {
                path: f.path.clone(),
                start: f.start,
                end: f.end,
                message: f.message.clone(),
                about_os: true,
            })
            .collect();

        for leak in analyze(&probe, os, &edges, &asserts) {
            let (path, start, assert) = match &leak {
                Leak::Import {
                    from,
                    start,
                    assert,
                    ..
                } => (from, *start, assert),
                Leak::Own {
                    assert,
                } => (&assert.path, assert.start, assert),
            };

            if !report.contains(path)
                || !seen.insert((path.clone(), start, os as u8))
                || configs.at(path).level_at(rule, path) == Level::Allow
            {
                continue;
            }

            let (Some(text), Some(assert_text)) =
                (text_of(path, texts), text_of(&assert.path, texts))
            else {
                continue;
            };

            if allowed_by_comment(rule, &text, start) {
                continue;
            }

            let lint = leak_lint(&leak, os, &probe, configs, rule, &assert_text);

            texts
                .entry(path.to_string_lossy().into_owned())
                .or_insert(text);
            lints.push(lint);
        }

        failed_asserts.extend(failures);
    }
}

/// Report the `#run` of `found`, or add to its report what another system's compile found:
/// machines the report does not name yet, with the calls on the way there.
fn add_run(
    lints: &mut Vec<Lint>,
    reported: &mut HashMap<(String, usize), (usize, Vec<Machine>)>,
    found: crate::RunLint,
) {
    let at = (found.lint.path.clone(), found.lint.start);
    let Some((index, machines)) = reported.get_mut(&at) else {
        reported.insert(at, (lints.len(), found.machines));
        lints.push(found.lint);

        return;
    };
    let added: Vec<Machine> = found
        .machines
        .into_iter()
        .filter(|machine| !machines.contains(machine))
        .collect();

    if added.is_empty() {
        return;
    }

    machines.extend(added);
    let lint = &mut lints[*index];
    let message = found.lint.message;

    lint.notes.push(format!(
        "also {}",
        message.strip_prefix("this `#run` ").unwrap_or(&message)
    ));

    for label in found.lint.secondary {
        let known = lint
            .secondary
            .iter()
            .any(|old| old.path == label.path && old.start == label.start);

        if !known {
            lint.secondary.push(label);
        }
    }
}

/// `unportable_run`'s findings in the reported files of one compile.
fn run_lints(
    compiler: &jaic::sema::Compiler,
    report: &BTreeSet<PathBuf>,
    configs: &Configs,
) -> Vec<crate::RunLint> {
    crate::unportable_runs(compiler, configs)
        .into_iter()
        .filter(|found| {
            let path = Path::new(&found.lint.path);

            report.contains(&compiler.src.fs.canonical(path))
        })
        .collect()
}

/// Whether a `// jailint: allow(platform_leak)` (or the category, or `all`) covers `offset`.
fn allowed_by_comment(rule: &crate::RuleInfo, text: &str, offset: usize) -> bool {
    let file = jaic::source::FileId(0);
    let (tokens, comments, errors) = jaic::lexer::lex_with_trivia(file, text);

    if !errors.is_empty() {
        return false;
    }

    let (ast, tokens) = jaic::parser::parse_tokens(file, text, tokens);
    let Ok(ast) = ast else {
        return false;
    };

    jaic::suppress::Suppressions::new(text, &tokens, &comments, &ast)
        .allows_rule(rule.lint(), offset)
}

/// The finding for one leak on `os`.
fn leak_lint(
    leak: &crate::rules::platform_leak::Leak,
    os: TargetOs,
    probe: &crate::rules::platform_leak::Probe,
    configs: &Configs,
    rule: &'static crate::RuleInfo,
    assert_text: &str,
) -> Lint {
    use crate::rules::platform_leak::{Leak, display_name, line_col, system_list};
    let os_name = jaic::target::os_name(os);
    let assert = match leak {
        Leak::Import {
            assert, ..
        }
        | Leak::Own {
            assert,
        } => assert,
    };
    let (line, column) = line_col(assert_text, assert.start);
    let shown = assert
        .path
        .strip_prefix(&configs.base().root)
        .unwrap_or(&assert.path);
    let reason = assert
        .message
        .strip_prefix("#assert failed: ")
        .unwrap_or(&assert.message);
    let notes = vec![format!(
        "the `#assert` at {}:{line}:{column} fails on {os_name}: {reason}",
        jaic::paths::slashed(shown)
    )];

    match leak {
        Leak::Import {
            from,
            start,
            end,
            to,
            ..
        } => Lint {
            secondary: Vec::new(),
            rule: rule.name,
            level: configs.at(from).level_at(rule, from),
            path: from.to_string_lossy().into_owned(),
            start: *start,
            end: *end,
            message: format!("{} is not available on {os_name}", display_name(to)),
            label: Some(format!(
                "only builds on {}",
                system_list(&probe.systems(to))
            )),
            help: Some(
                "guard the import with an `#if OS ==` check, or list this file under `[lint.portability.platforms]`"
                    .into(),
            ),
            notes,
            fix: None,
            alternatives: Vec::new(),
        },
        Leak::Own {
            assert,
        } => Lint {
            secondary: Vec::new(),
            rule: rule.name,
            level: configs.at(&assert.path).level_at(rule, &assert.path),
            path: assert.path.to_string_lossy().into_owned(),
            start: assert.start,
            end: assert.end,
            message: format!("{} is not available on {os_name}", display_name(&assert.path)),
            label: Some(format!("fails on {os_name}")),
            help: Some(
                "list the file under `[lint.portability.platforms]` or add `// jailint: platforms(...)` at its top"
                    .into(),
            ),
            notes: Vec::new(),
            fix: None,
            alternatives: Vec::new(),
        },
    }
}
