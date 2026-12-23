//! The passes that compile once per target: `platform_leak` over portable roots and
//! `unportable_run` over every root, once per system, and `unportable_asm` over every root,
//! once per CPU. Their findings are then the same on every machine.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;

use jaic::fxhash::{HashMap, HashSet};
use jaic::interp::portability::Machine;
use jaic::paths::CanonCache;
use jaic::project::Program;
use jaic::sema::ImportEdge;
use jaic::target::{TargetCpu, TargetOs};

use super::Options;
use super::asserts::{AssertFailure, failures_of};
use super::compile::{Compiled, RunCaches, compile_root};
use crate::config::{Configs, cpu_name, file_platforms};
use crate::{Level, Lint};

/// One compile of one root, for one target.
#[derive(Clone, Copy)]
struct Job {
    root: usize,
    os: TargetOs,
    /// `None` for the system's usual CPU.
    cpu: Option<TargetCpu>,
    /// Whether `platform_leak` and `unportable_run` read this compile.
    system: bool,
    /// Whether `unportable_asm` does.
    asm: bool,
}

impl Job {
    /// The CPU the compile is for.
    fn target_cpu(&self, options: &Options) -> TargetCpu {
        let mut target = options.compiler_options.clone();

        jaic::target::select_os_cpu(&mut target, Some(self.os), self.cpu);
        target.cpu()
    }
}

/// An `#asm` block that a compile's CPU cannot hold.
struct AsmMismatch {
    path: PathBuf,
    start: usize,
    end: usize,
    arm: bool,
    cpu: TargetCpu,
}

/// What a root's compiles are read for.
struct Reads<'a> {
    root: &'a Path,
    report: &'a BTreeSet<PathBuf>,
    configs: &'a Configs,
    unportable: bool,
}

impl Reads<'_> {
    /// Add what `compiler` found to `run`.
    fn read(&self, compiler: &jaic::sema::Compiler, run: &mut LeakRun) {
        if run.job.asm {
            run.asm.extend(asm_mismatches(compiler, self.report));
        }

        if !run.job.system {
            return;
        }

        run.edges.extend(compiler.import_edges());
        run.failures.extend(failures_of(compiler, self.root));

        if self.unportable {
            run.runs
                .extend(run_lints(compiler, self.report, self.configs));
        }
    }
}

/// What one root's compile for one target found.
struct LeakRun {
    job: Job,
    edges: Vec<ImportEdge>,
    failures: Vec<AssertFailure>,
    runs: Vec<crate::RunLint>,
    asm: Vec<AsmMismatch>,
}

/// Compile roots once per target system, with failing `#assert`s recorded rather than
/// stopping the compile.
///
/// For `platform_leak`, the roots whose entry file is portable: report the imports (or files)
/// that portable code should not have, as [`rules::platform_leak`] explains. For
/// `unportable_run`, every root when a reported file has a `#run`: report the runs that call
/// what some machine cannot (`rules::unportable_run`). For `unportable_asm`, every root when a
/// reported file has an `#asm` block: report the blocks some CPU of the project cannot hold
/// (`rules::unportable_asm`).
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
    let (Some(rule), Some(runs_rule), Some(asm_rule)) = (
        find("platform_leak"),
        find("unportable_run"),
        find("unportable_asm"),
    ) else {
        return;
    };
    let leaks = !config.portability.portable.is_empty() && on(rule);
    let written = |directive: &str| {
        report
            .iter()
            .any(|f| std::fs::read_to_string(f).is_ok_and(|text| text.contains(directive)))
    };
    let unportable = on(runs_rule) && written("#run");
    let cpus = config.portability.cpus();
    let asm = cpus != [TargetCpu::X64] && on(asm_rule) && written("#asm");

    if !leaks && !unportable && !asm {
        return;
    }

    // The pass compiles every target, the machine's own among them: what the first compile
    // found for that one alone would differ between machines.
    if unportable {
        lints.retain(|l| l.rule != runs_rule.name);
    }

    let probe = Probe::new(config);
    let mut jobs: Vec<Job> = Vec::new();

    for (i, root) in roots.iter().enumerate() {
        let entry = root.path();
        let portable = leaks && configs.at(entry).level_at(rule, entry) != Level::Allow;

        for &os in config.portability.targets() {
            if unportable || (portable && probe.portable(entry, os)) {
                jobs.push(Job {
                    root: i,
                    os,
                    cpu: None,
                    system: true,
                    asm: false,
                });
            }
        }

        // One system stands for all: the first the root builds on.
        let Some(os) = config
            .portability
            .targets()
            .iter()
            .copied()
            .find(|&os| asm && probe.allowed(entry, os))
        else {
            continue;
        };

        for &cpu in cpus {
            let os = if cpu == TargetCpu::Wasm {
                TargetOs::Wasm
            } else {
                os
            };
            let same = jobs
                .iter_mut()
                .find(|job| job.root == i && job.os == os && job.target_cpu(options) == cpu);

            match same {
                Some(job) => job.asm = true,
                None => jobs.push(Job {
                    root: i,
                    os,
                    cpu: Some(cpu),
                    system: false,
                    asm: true,
                }),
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
                    let Some(&job) = jobs.get(i) else {
                        break;
                    };
                    let root = &roots[job.root];

                    if options.verbose {
                        eprintln!(
                            "jailint: checking {} for {} ({})",
                            root.path().display(),
                            jaic::target::os_name(job.os),
                            cpu_name(job.target_cpu(options))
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
                        (Some(job.os), job.cpu),
                        None,
                        canon,
                        &RunCaches::default(),
                        job.asm,
                    );

                    // Also after a failed build: the workspaces it made before failing hold
                    // runs of their own.
                    let _ =
                        jaic::build::finish_all(&workspaces, &mut compiler.ct.interp.step_budget);

                    let mut compilers = std::mem::take(&mut *done.borrow_mut());

                    compilers.push((compiler, false));
                    let mut run = LeakRun {
                        job,
                        edges: Vec::new(),
                        failures: Vec::new(),
                        runs: Vec::new(),
                        asm: Vec::new(),
                    };
                    let reads = Reads {
                        root: root.path(),
                        report,
                        configs,
                        unportable,
                    };

                    for (compiler, _) in &compilers {
                        reads.read(compiler, &mut run);
                    }

                    drop(compilers);
                    collected
                        .lock()
                        .expect("no thread panicked holding the lock")
                        .push(run);
                }
            });
        }
    });
    let mut runs = collected.into_inner().unwrap_or_default();

    runs.sort_by_key(|run| {
        let cpu = cpu_name(run.job.target_cpu(options));

        (run.job.root, jaic::target::os_name(run.job.os), cpu)
    });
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

    let mut blocks = BTreeSet::new();

    for run in runs {
        for found in run.runs {
            // The file may not have compiled for the linter's own target, which then left
            // no text to show the finding in.
            texts
                .entry(found.lint.path.clone())
                .or_insert_with(|| found.text.clone());
            add_run(lints, &mut reported, found);
        }

        blocks.extend(run.asm.into_iter().filter_map(|found| {
            let at = configs.at(&found.path);
            let wanted = at.level_at(asm_rule, &found.path) != Level::Allow
                && at.builds_for(&found.path, found.cpu);

            wanted.then(|| {
                let cpu = cpu_name(found.cpu);

                (found.path, found.start, found.end, found.arm, cpu)
            })
        }));

        let (index, os, edges, failures) = (run.job.root, run.job.os, run.edges, run.failures);
        let entry = roots[index].path();

        if !run.job.system
            || !leaks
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

    add_asm(lints, texts, &blocks, configs, asm_rule, &mut text_of);
}

/// The `#asm` blocks of the reported files that this compile's CPU cannot hold.
fn asm_mismatches(compiler: &jaic::sema::Compiler, report: &BTreeSet<PathBuf>) -> Vec<AsmMismatch> {
    compiler
        .off_target_asm(true)
        .into_iter()
        .filter_map(|found| {
            let source = compiler.src.sources.try_get(found.span.file)?;
            let path = compiler.src.fs.canonical(&source.path.to_path());

            report.contains(&path).then(|| AsmMismatch {
                path,
                start: found.span.start as usize,
                end: found.span.end as usize,
                arm: found.arm,
                cpu: compiler.options.cpu(),
            })
        })
        .collect()
}

/// One `unportable_asm` finding a block, naming every CPU it does not build for.
fn add_asm(
    lints: &mut Vec<Lint>,
    texts: &mut BTreeMap<String, Arc<str>>,
    blocks: &BTreeSet<(PathBuf, usize, usize, bool, &'static str)>,
    configs: &Configs,
    rule: &'static crate::RuleInfo,
    text_of: &mut impl FnMut(&Path, &BTreeMap<String, Arc<str>>) -> Option<Arc<str>>,
) {
    let mut found: BTreeMap<(&Path, usize, usize, bool), Vec<&str>> = BTreeMap::new();

    for (path, start, end, arm, cpu) in blocks {
        found
            .entry((path, *start, *end, *arm))
            .or_default()
            .push(cpu);
    }

    for ((path, start, end, arm), cpus) in found {
        let Some(text) = text_of(path, texts) else {
            continue;
        };

        let listed = file_platforms(&text);
        let cpus: Vec<&str> = cpus
            .into_iter()
            .filter(|&cpu| {
                listed.as_ref().is_none_or(|listed| {
                    listed.cpus.is_empty() || listed.cpus.iter().any(|&c| cpu_name(c) == cpu)
                })
            })
            // A test whose header limits it (`// test: only(.X64)`) is built for no other CPU.
            .filter(|&cpu| {
                jaic::target::OS_NAMES
                    .iter()
                    .any(|os| jaic::test_notes::file_runs_on(&text, os, cpu))
            })
            .collect();

        if cpus.is_empty() || allowed_by_comment(rule, &text, start) {
            continue;
        }

        let (written, guard) = if arm {
            ("arm64", ".ARM64")
        } else {
            ("x86-64", ".X64")
        };
        // The directive alone: a block can run over many lines.
        let end = if text
            .get(start..)
            .is_some_and(|rest| rest.starts_with("#asm"))
        {
            start + "#asm".len()
        } else {
            end
        };

        texts
            .entry(path.to_string_lossy().into_owned())
            .or_insert(text);
        lints.push(Lint {
            secondary: Vec::new(),
            rule: rule.name,
            level: configs.at(path).level_at(rule, path),
            path: path.to_string_lossy().into_owned(),
            start,
            end,
            message: format!(
                "this {written} `#asm` block does not build for {}",
                cpus.join(" or ")
            ),
            label: Some(format!("{written} instructions")),
            help: Some(format!(
                "put it in `#if CPU == {guard}`, with a plain path in the `else`"
            )),
            notes: Vec::new(),
            fix: None,
            alternatives: Vec::new(),
        });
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
