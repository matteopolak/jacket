//! Workspace work checker: a multi-program workspace on disk is opened with indexing set to all
//! programs and edited the way an editor session goes on (typing in several files, saves, reverts,
//! undo, created and deleted files, `jacket.toml` and stdlib saves, restarts). The checker never
//! needs a right answer; it counts the work the server did for each step
//! (`Session::compile_log`, the indexing counts, the time to the edited file's diagnostics) and
//! checks that the work was proportionate and the server never got stuck.
//!
//! Checks:
//! * W1: a change to a file re-checks only the programs whose file set contains it (a module or a
//!   `#load`ed file is in the set of every program that reads it), never all of them for a local
//!   change; a `jacket.toml` edit that leaves the project's entries and import paths alone
//!   re-checks nothing;
//! * W2: a save that changes no program text re-checks nothing; reverting to the saved text or
//!   undoing to an earlier text re-checks no more programs than the edits being undone did;
//! * W3: the edited document's diagnostics need at most one program compile, and arrive within
//!   `latency_factor` times a fresh server's check of that document alone plus `latency_slack`
//!   (reported as numbers; only the count and the loose bound fail);
//! * W4: indexing progress only moves forward, begins and ends, every step does bounded work,
//!   and the time between two advances is the compile time of what was compiled in between;
//! * W5: after the sequence (and every `fresh_every`th step), the errors of every file equal those
//!   of a fresh server over the same files and open buffers;
//! * W6: no panic, no step past `hang` (a watchdog ends a hung process with status 112).
//!
//! Included with `#[path]` next to `typing_session.rs` (for its `Choices`) by the integration test
//! and the `workspace_fuzz` example; it uses only the public API.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use jai_language_server::{CompileKind, CompileRecord};
use serde_json::{Value, json};

#[path = "workspace_session/files.rs"]
pub(crate) mod files;
#[path = "workspace_session/server.rs"]
mod server;

pub(crate) use files::{Choices, Seeded, Source, generate, stdlib_copy};
use server::{Progress, Server, uri_of};

#[derive(Clone, Debug)]
pub(crate) struct Config {
    /// Steps per session.
    pub steps: usize,
    /// Every this many steps, compare with a fresh server (W5). 0: only at the end.
    pub fresh_every: usize,
    /// Every this many edits, time a fresh server on the edited document alone (W3). 0: never.
    pub latency_every: usize,
    pub latency_factor: f64,
    pub latency_slack: Duration,
    /// One step may run this long; a watchdog ends the process otherwise.
    pub hang: Duration,
    /// Enforce W1 and W2 (how much a step re-checks). Off, the work is still counted and reported.
    pub scope: bool,
    /// Compile on worker threads, as `jailsp` does (the idle loop then waits for them).
    pub workers: bool,
    /// Run the workspace's compile-time code (off for code the checker did not write).
    pub trusted: bool,
    pub max_failures: usize,
    /// Print each step.
    pub verbose: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            steps: 40,
            fresh_every: 0,
            latency_every: 4,
            latency_factor: 2.0,
            latency_slack: Duration::from_secs(1),
            hang: Duration::from_secs(300),
            scope: true,
            workers: false,
            trusted: true,
            max_failures: 3,
            verbose: false,
        }
    }
}

/// Work per kind of step, for the report.
#[derive(Clone, Debug, Default)]
pub(crate) struct Work {
    pub steps: usize,
    pub programs: usize,
    pub max_programs: usize,
    pub bodies: usize,
    pub seconds: f64,
}

#[derive(Debug, Default)]
pub(crate) struct Report {
    pub failures: Vec<String>,
    /// The steps taken, as they were made, for replaying a failure by hand.
    pub history: Vec<String>,
    pub programs: usize,
    pub work: BTreeMap<&'static str, Work>,
    /// Edits whose diagnostics were timed: (seconds, fresh seconds).
    pub latencies: Vec<(f64, f64)>,
    /// Reverts and undos that cost no program compile / that cost some.
    pub restored_free: usize,
    pub restored_paid: usize,
    /// Seconds of the first indexing, and compiles it made.
    pub startup: (f64, usize),
    pub restarts: Vec<(f64, usize)>,
    /// The longest gap between two advances of the indexing counts, in seconds.
    pub longest_gap: f64,
}

impl Report {
    /// The numbers, one line per kind of step.
    pub(crate) fn summary(&self) -> String {
        let mut out = format!(
            "{} programs; startup {:.2}s, {} compiles",
            self.programs, self.startup.0, self.startup.1
        );

        for (kind, w) in &self.work {
            out.push_str(&format!(
                "\n  {kind:<8} x{:<3} programs {:<4} (max {}) bodies {:<4} {:.2}s",
                w.steps, w.programs, w.max_programs, w.bodies, w.seconds
            ));
        }

        if !self.latencies.is_empty() {
            let worst = self
                .latencies
                .iter()
                .map(|(l, f)| l / f.max(0.001))
                .fold(0.0, f64::max);
            let (l, f): (f64, f64) = self
                .latencies
                .iter()
                .fold((0.0, 0.0), |(a, b), (l, f)| (a + l, b + f));
            let n = self.latencies.len() as f64;

            out.push_str(&format!(
                "\n  edit diagnostics: mean {:.3}s vs fresh {:.3}s, worst ratio {worst:.1} ({} timed)",
                l / n,
                f / n,
                self.latencies.len()
            ));
        }

        out.push_str(&format!(
            "\n  restores: {} from cache, {} recompiled; restarts: {:?}; longest gap {:.2}s",
            self.restored_free,
            self.restored_paid,
            self.restarts
                .iter()
                .map(|(s, c)| format!("{s:.1}s/{c}"))
                .collect::<Vec<_>>(),
            self.longest_gap
        ));
        out
    }
}

/// One step of a session.
#[derive(Clone, Debug)]
enum Step {
    Edit(PathBuf),
    /// Replace the first `.1` by `.2` in the file.
    Replace(PathBuf, String, String),
    Save(PathBuf),
    SaveUnchanged(PathBuf),
    Revert(PathBuf),
    Undo(PathBuf),
    Create(PathBuf),
    Delete(PathBuf),
    Toml(bool),
    Stdlib(PathBuf, bool),
    Restart,
}

impl Step {
    fn kind(&self) -> &'static str {
        match self {
            Step::Edit(_) | Step::Replace(..) => "edit",
            Step::Save(_) | Step::SaveUnchanged(_) => "save",
            Step::Revert(_) => "revert",
            Step::Undo(_) => "undo",
            Step::Create(_) => "create",
            Step::Delete(_) => "delete",
            Step::Toml(_) => "toml",
            Step::Stdlib(..) => "stdlib",
            Step::Restart => "restart",
        }
    }
}

struct Rig<'a, C: Choices> {
    config: &'a Config,
    choices: C,
    dir: PathBuf,
    stdlib: PathBuf,
    server: Server,
    /// The files on disk (`.jai` and `jacket.toml`), by path.
    disk: BTreeMap<PathBuf, String>,
    /// Open documents: version, text.
    open: BTreeMap<PathBuf, (i32, String)>,
    /// The texts a file had before each edit, newest last, with the program compiles the edit
    /// cost.
    past: BTreeMap<PathBuf, Vec<(String, usize)>>,
    /// The program compiles of the edits since the file's text was last the disk's.
    dirty: BTreeMap<PathBuf, usize>,
    /// The files each program's last compile read.
    files_of: BTreeMap<PathBuf, Vec<PathBuf>>,
    /// What the session tracks each program as having read as of the last step: the compile's
    /// files and what queries read after it (a hint naming a metaprogram beside a program reads
    /// its folder), which also decide whether an edit checks it again.
    reads_of: BTreeMap<PathBuf, (Vec<PathBuf>, Vec<PathBuf>)>,
    /// Stdlib files saved so far, with the text they had.
    originals: BTreeMap<PathBuf, String>,
    seen_log: usize,
    created: usize,
    edits: usize,
    report: Report,
}

/// A fixed step, for reproducing a known case (paths relative to the workspace or the stdlib).
#[derive(Clone, Debug)]
pub(crate) enum Script {
    Replace(&'static str, &'static str, &'static str),
    Save(&'static str),
    /// A change to the stdlib file that the fewest programs read.
    RarestStdlibFile,
    Restart,
}

pub(crate) fn run(source: &Source, config: &Config, choices: impl Choices) -> Report {
    run_steps(source, config, choices, None)
}

/// `run` with the given steps in place of chosen ones.
pub(crate) fn run_script(
    source: &Source,
    config: &Config,
    choices: impl Choices,
    script: &[Script],
) -> Report {
    run_steps(source, config, choices, Some(script))
}

fn run_steps(
    source: &Source,
    config: &Config,
    choices: impl Choices,
    script: Option<&[Script]>,
) -> Report {
    let dir = jaic::paths::canonicalize_or_absolute(&source.copy_of).expect("workspace folder");
    let stdlib = jaic::paths::canonicalize_or_absolute(&source.stdlib).expect("stdlib");
    let watchdog = Watchdog::new(config.hang);
    let mut disk = BTreeMap::new();

    scan(&dir, &mut disk);
    let started = Instant::now();
    let mut server = Server::start(&dir, &stdlib, config.trusted, config.workers);

    watchdog.arm("startup");
    let first = server.settle(10_000);

    watchdog.disarm();
    let mut rig = Rig {
        config,
        choices,
        dir,
        stdlib,
        server,
        disk,
        open: BTreeMap::new(),
        past: BTreeMap::new(),
        dirty: BTreeMap::new(),
        files_of: BTreeMap::new(),
        reads_of: BTreeMap::new(),
        originals: BTreeMap::new(),
        seen_log: 0,
        created: 0,
        edits: 0,
        report: Report::default(),
    };

    rig.report.startup = (started.elapsed().as_secs_f64(), rig.server.log().len());
    rig.report.programs = rig.server.roots().map_or(0, |r| r.len());

    match first {
        Ok(progress) => {
            rig.check_progress("startup", &progress);
            rig.check_startup_compiles();
        }
        Err(stuck) => rig.fail("startup", &stuck),
    }

    rig.absorb_log();

    let steps = script.map_or(config.steps, <[Script]>::len);

    for index in 0..steps {
        if rig.report.failures.len() >= config.max_failures {
            break;
        }

        let step = match script {
            Some(script) => rig.scripted(&script[index]),
            None => rig.pick(),
        };

        rig.report.history.push(format!("{step:?}"));

        if config.verbose {
            eprintln!("step {index}: {step:?}");
        }

        watchdog.arm(&format!("{step:?}"));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rig.step(&step)));

        watchdog.disarm();

        if done.is_err() {
            rig.fail(step.kind(), "the server panicked");
            break;
        }

        if config.fresh_every > 0 && (index + 1) % config.fresh_every == 0 {
            rig.compare_fresh("periodic");
        }
    }

    rig.compare_fresh("end");
    rig.restore_stdlib();
    rig.report
}

fn scan(dir: &Path, into: &mut BTreeMap<PathBuf, String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();

        if path.is_dir() {
            scan(&path, into);
        } else if (path.extension().is_some_and(|e| e == "jai")
            || path.file_name().is_some_and(|n| n == "jacket.toml"))
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            into.insert(path, text);
        }
    }
}

/// Ends the process when a step runs past the hang limit (W6).
struct Watchdog {
    began: Arc<AtomicU64>,
    label: Arc<std::sync::Mutex<String>>,
    epoch: Instant,
}

impl Watchdog {
    fn new(hang: Duration) -> Self {
        let dog = Self {
            began: Arc::new(AtomicU64::new(0)),
            label: Arc::default(),
            epoch: Instant::now(),
        };
        let (began, label, epoch) = (dog.began.clone(), dog.label.clone(), dog.epoch);

        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let at = began.load(Ordering::Relaxed);
                let now = epoch.elapsed().as_millis() as u64 + 1;

                if at != 0 && now.saturating_sub(at) > hang.as_millis() as u64 {
                    let what = label.lock().map_or_default(|l| l.clone());

                    eprintln!("W6: the server hung for {hang:?} in {what}");
                    std::process::exit(112);
                }
            }
        });
        dog
    }

    fn arm(&self, what: &str) {
        if let Ok(mut l) = self.label.lock() {
            *l = what.to_string();
        }

        self.began.store(
            self.epoch.elapsed().as_millis() as u64 + 1,
            Ordering::Relaxed,
        );
    }

    fn disarm(&self) {
        self.began.store(0, Ordering::Relaxed);
    }
}

/// What a step did, from the compile log.
#[derive(Clone, Debug, Default)]
struct Cost {
    roots: Vec<PathBuf>,
    bodies: usize,
    seconds: f64,
}

impl Cost {
    fn programs(&self) -> usize {
        self.roots.len()
    }
}

impl<C: Choices> Rig<'_, C> {
    fn fail(&mut self, check: &str, message: &str) {
        let history = self.report.history.join(" -> ");

        self.report
            .failures
            .push(format!("{check}: {message}\n  steps: {history}"));
    }

    fn name(&self, path: &Path) -> String {
        path.strip_prefix(&self.dir)
            .or_else(|_| path.strip_prefix(&self.stdlib).map(|_| path))
            .unwrap_or(path)
            .display()
            .to_string()
    }

    /// The compiles since the last call.
    fn take_cost(&mut self) -> Cost {
        self.note_reads();
        let log = self.server.log();
        let new = &log[self.seen_log.min(log.len())..];
        let mut cost = Cost::default();

        for record in new {
            match record.kind {
                CompileKind::Program => {
                    cost.roots.push(record.root.clone());
                    cost.seconds += record.seconds;
                }
                CompileKind::Body | CompileKind::Declaration | CompileKind::Trivia => {
                    cost.bodies += 1;
                }
            }
        }

        self.seen_log = log.len();
        self.absorb(new);
        cost
    }

    /// Notes what the programs have read so far, before the next step is made.
    fn note_reads(&mut self) {
        for read in self.server.files_read() {
            self.reads_of.insert(read.root, (read.files, read.dirs));
        }
    }

    fn absorb(&mut self, records: &[CompileRecord]) {
        for record in records {
            if record.kind == CompileKind::Program {
                self.files_of
                    .insert(record.root.clone(), record.files.clone());
            }
        }
    }

    fn absorb_log(&mut self) {
        let log = self.server.log();

        self.absorb(&log);
        self.seen_log = log.len();
    }

    fn text(&self, path: &Path) -> Option<&String> {
        self.open
            .get(path)
            .map(|(_, t)| t)
            .or_else(|| self.disk.get(path))
    }

    fn programs_with(&self, file: &Path) -> BTreeSet<PathBuf> {
        let read = |root: &PathBuf| {
            self.reads_of
                .get(root)
                .is_some_and(|(files, _)| files.iter().any(|f| f == file))
        };

        self.files_of
            .iter()
            .filter(|(root, files)| {
                root.as_path() == file || files.iter().any(|f| f == file) || read(root)
            })
            .map(|(root, _)| root.clone())
            .collect()
    }

    // ---- choosing steps ----

    fn jai_files(&self) -> Vec<PathBuf> {
        self.disk
            .keys()
            .filter(|p| p.extension().is_some_and(|e| e == "jai"))
            .cloned()
            .collect()
    }

    fn pick_file(&mut self) -> Option<PathBuf> {
        let files = self.jai_files();

        // Files some program reads are the interesting ones; a program's own file too.
        let used: Vec<PathBuf> = files
            .iter()
            .filter(|f| !self.programs_with(f).is_empty())
            .cloned()
            .collect();
        let from = if used.is_empty() || self.choices.chance(1, 8) {
            &files
        } else {
            &used
        };

        (!from.is_empty()).then(|| from[self.choices.below(from.len())].clone())
    }

    fn pick(&mut self) -> Step {
        for _ in 0..8 {
            let roll = self.choices.below(100);
            let step = match roll {
                0..=39 => self.pick_file().map(Step::Edit),
                40..=51 => self.pick_open().map(Step::Save),
                52..=55 => self.pick_open().map(Step::SaveUnchanged),
                56..=63 => self.pick_open().map(Step::Revert),
                64..=70 => self.pick_open().map(Step::Undo),
                71..=75 => Some(Step::Create(
                    self.dir.join(format!("fz_new_{}.jai", self.created)),
                )),
                76..=79 => self.pick_deletable().map(Step::Delete),
                80..=86 => Some(Step::Toml(self.choices.chance(1, 2))),
                87..=94 => self.pick_stdlib().map(|p| {
                    let changes = self.choices.chance(2, 3);

                    Step::Stdlib(p, changes)
                }),
                _ => Some(Step::Restart),
            };

            if let Some(step) = step {
                return step;
            }
        }

        Step::Restart
    }

    fn scripted(&mut self, step: &Script) -> Step {
        match step {
            Script::Replace(file, from, to) => {
                Step::Replace(self.dir.join(file), (*from).into(), (*to).into())
            }
            Script::Save(file) => Step::Save(self.dir.join(file)),
            Script::Restart => Step::Restart,
            Script::RarestStdlibFile => {
                let mut readers: BTreeMap<&PathBuf, usize> = BTreeMap::new();

                for file in self.files_of.values().flatten() {
                    if file.starts_with(&self.stdlib) {
                        *readers.entry(file).or_default() += 1;
                    }
                }

                let rarest = readers.into_iter().min_by_key(|(f, n)| (*n, (*f).clone()));

                Step::Stdlib(rarest.map_or_default(|(f, _)| f.clone()), true)
            }
        }
    }

    fn pick_open(&mut self) -> Option<PathBuf> {
        let open: Vec<&PathBuf> = self.open.keys().collect();

        (!open.is_empty()).then(|| open[self.choices.below(open.len())].clone())
    }

    fn pick_deletable(&mut self) -> Option<PathBuf> {
        let files: Vec<PathBuf> = self
            .jai_files()
            .into_iter()
            .filter(|p| !self.dir.join("modules").eq(p) && !p.starts_with(self.dir.join("modules")))
            .collect();
        let created: Vec<PathBuf> = files
            .iter()
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("fz_new_"))
            })
            .cloned()
            .collect();
        let from = if !created.is_empty() && self.choices.chance(2, 3) {
            created
        } else {
            files
        };

        (!from.is_empty()).then(|| from[self.choices.below(from.len())].clone())
    }

    fn pick_stdlib(&mut self) -> Option<PathBuf> {
        let used: BTreeSet<PathBuf> = self
            .files_of
            .values()
            .flatten()
            .filter(|p| p.starts_with(&self.stdlib))
            .cloned()
            .collect();
        let used: Vec<PathBuf> = used.into_iter().collect();

        (!used.is_empty()).then(|| used[self.choices.below(used.len())].clone())
    }

    // ---- text edits ----

    /// A small change to `text`: mostly harmless (a comment, a digit), sometimes breaking.
    fn mutate(&mut self, text: &str) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        let at = if chars.is_empty() {
            0
        } else {
            self.choices.below(chars.len() + 1)
        };

        match self.choices.below(8) {
            0..=2 => {
                let line_start = chars[..at]
                    .iter()
                    .rposition(|c| *c == '\n')
                    .map_or(0, |p| p + 1);

                chars.splice(line_start..line_start, "// fz\n".chars());
            }
            3 => {
                if let Some(p) = (at..chars.len()).find(|&p| chars[p].is_ascii_digit()) {
                    chars[p] = if chars[p] == '7' {
                        '3'
                    } else {
                        '7'
                    };
                }
            }
            4 => {
                if at < chars.len() {
                    chars.remove(at);
                }
            }
            5 => {
                chars.splice(at..at, "fz_x :: 1;\n".chars());
            }
            6 => {
                // Another identifier of the file in place of the one at `at`.
                let ids: Vec<(usize, usize)> = identifier_spans(&chars);

                if ids.len() > 1 {
                    let (a, b) = ids[self.choices.below(ids.len())];
                    let (c, d) = ids[self.choices.below(ids.len())];
                    let other: Vec<char> = chars[c..d].to_vec();

                    chars.splice(a..b, other);
                }
            }
            _ => {
                chars.splice(at..at, " ".chars());
            }
        }

        chars.into_iter().collect()
    }

    fn type_into(
        &mut self,
        path: &Path,
        replacing: Option<(&str, &str)>,
    ) -> (String, Vec<Value>, f64) {
        let was_open = self.open.contains_key(path);
        let before = self.text(path).cloned().unwrap_or_default();
        let after = match replacing {
            Some((from, to)) => before.replacen(from, to, 1),
            None => self.mutate(&before),
        };
        let began = Instant::now();
        let mut out = Vec::new();

        if self.config.verbose {
            let at = before
                .chars()
                .zip(after.chars())
                .take_while(|(a, b)| a == b)
                .count();
            let show = |t: &str| {
                t.chars()
                    .skip(at.saturating_sub(10))
                    .take(40)
                    .collect::<String>()
            };

            eprintln!("  edit at {at}: {:?} -> {:?}", show(&before), show(&after));
        }

        if !was_open {
            out.extend(self.server.open(path, 1, &before));
            self.open.insert(path.to_path_buf(), (1, before.clone()));
        }

        let version = self.open[path].0 + 1;

        out.extend(self.server.change(path, version, &after));
        self.open
            .insert(path.to_path_buf(), (version, after.clone()));

        (before, out, began.elapsed().as_secs_f64())
    }

    // ---- steps ----

    fn step(&mut self, step: &Step) {
        let kind = step.kind();
        let cost_before = self.take_cost();
        let _ = cost_before;
        let began = Instant::now();
        let mut early: Option<Cost> = None;
        let mut target = None;
        let mut expect = Expect::Subset;

        match step {
            Step::Edit(_) | Step::Replace(..) => {
                let (path, replacing) = match step {
                    Step::Replace(path, from, to) => (path, Some((from.as_str(), to.as_str()))),
                    Step::Edit(path) => (path, None),
                    _ => unreachable!(),
                };

                self.edits += 1;
                let (before, _out, seconds) = self.type_into(path, replacing);
                let first = self.take_cost();

                self.check_edit_latency(path, seconds, &first);
                early = Some(first);
                self.dirty.entry(path.clone()).or_insert(0);
                self.past.entry(path.clone()).or_default().push((before, 0));
                target = Some(path.clone());
            }
            Step::Save(path) | Step::SaveUnchanged(path) => {
                let text = self.text(path).cloned().unwrap_or_default();
                let changed = self.disk.get(path) != Some(&text);

                expect = if changed && matches!(step, Step::Save(_)) {
                    Expect::Nothing("a save of a buffer that was already checked")
                } else {
                    Expect::Nothing("a save that changes nothing")
                };

                if std::fs::write(path, &text).is_ok() {
                    self.disk.insert(path.clone(), text);
                    self.dirty.insert(path.clone(), 0);
                    self.server.notify(
                        "textDocument/didSave",
                        json!({"textDocument": {"uri": uri_of(path)}}),
                    );
                    self.server.watched(path, 2);
                }

                target = Some(path.clone());
            }
            Step::Revert(path) => {
                if let Some(saved) = self.disk.get(path).cloned() {
                    let forward = self.dirty.get(path).copied().unwrap_or(0);

                    if let Some((version, _)) = self.open.get(path).cloned() {
                        self.server.change(path, version + 1, &saved);
                        self.open.insert(path.clone(), (version + 1, saved));
                    }

                    expect = Expect::AtMost(forward, "the edits since the save");
                    target = Some(path.clone());
                }
            }
            Step::Undo(path) => {
                if let Some((text, forward)) = self.past.get_mut(path).and_then(Vec::pop)
                    && let Some((version, _)) = self.open.get(path).cloned()
                {
                    self.server.change(path, version + 1, &text);
                    self.open.insert(path.clone(), (version + 1, text));
                    expect = Expect::AtMost(forward, "the edit undone");
                    target = Some(path.clone());
                }
            }
            Step::Create(path) => {
                self.created += 1;
                let text = if self.choices.chance(1, 2) {
                    "#import \"Basic\";\nmain :: () { print(\"new\\n\"); }\n".to_string()
                } else {
                    "fz_helper :: (a: int) -> int { return a + 1; }\n".to_string()
                };

                if std::fs::write(path, &text).is_ok() {
                    self.disk.insert(path.clone(), text);
                    self.server.watched(path, 1);
                }

                expect = Expect::Mentioning;
                target = Some(path.clone());
            }
            Step::Delete(path) => {
                // What named it before it went.
                if std::fs::remove_file(path).is_ok() {
                    self.disk.remove(path);
                    self.open.remove(path);
                    self.past.remove(path);
                    self.server.notify(
                        "textDocument/didClose",
                        json!({"textDocument": {"uri": uri_of(path)}}),
                    );
                    self.server.watched(path, 3);
                }

                expect = Expect::Mentioning;
                target = Some(path.clone());
            }
            Step::Toml(cosmetic) => {
                let path = self.dir.join("jacket.toml");
                let old = self.disk.get(&path).cloned().unwrap_or_default();
                let new = if *cosmetic || old.is_empty() {
                    format!("{old}\n# fz {}\n", self.edits)
                } else {
                    old.replacen("[project]", "[project]\n# fz", 1)
                };

                expect = if *cosmetic {
                    Expect::Nothing("a comment in jacket.toml")
                } else {
                    Expect::Anything
                };

                if std::fs::write(&path, &new).is_ok() {
                    self.disk.insert(path.clone(), new);
                    self.server.watched(&path, 2);
                }
            }
            Step::Stdlib(path, changes) => {
                let old = std::fs::read_to_string(path).unwrap_or_default();

                self.originals.entry(path.clone()).or_insert(old.clone());
                let new = if *changes {
                    format!("{old}\n// fz {}\n", self.edits)
                } else {
                    old
                };

                if std::fs::write(path, &new).is_ok() {
                    self.server.watched(path, 2);
                }

                target = Some(path.clone());
            }
            Step::Restart => self.restart(),
        }

        let settled = self.server.settle(10_000);
        let rest = self.take_cost();
        let mut cost = early.clone().unwrap_or_default();

        cost.roots.extend(rest.roots.iter().cloned());
        cost.bodies += rest.bodies;
        cost.seconds += rest.seconds;

        match settled {
            Ok(progress) => self.check_progress(kind, &progress),
            Err(stuck) => self.fail("W4", &format!("{stuck} after {step:?}")),
        }

        let seconds = began.elapsed().as_secs_f64();
        let entry = self.report.work.entry(kind).or_default();

        entry.steps += 1;
        entry.programs += cost.programs();
        entry.max_programs = entry.max_programs.max(cost.programs());
        entry.bodies += cost.bodies;
        entry.seconds += seconds;
        self.record_forward(step, &cost);

        if self.config.verbose {
            eprintln!(
                "  -> {} programs {:?}, {} bodies, {seconds:.2}s ({:.2}s compiling)",
                cost.programs(),
                cost.roots.iter().map(|r| self.name(r)).collect::<Vec<_>>(),
                cost.bodies,
                cost.seconds
            );
        }

        if let Some(file) = target {
            self.check_cost(step, &file, &cost, expect);
        } else if matches!(step, Step::Toml(_)) {
            self.check_cost(step, &self.dir.join("jacket.toml"), &cost, expect);
        }
    }

    fn record_forward(&mut self, step: &Step, cost: &Cost) {
        if let Step::Edit(path) | Step::Replace(path, ..) = step {
            if let Some(last) = self.past.get_mut(path).and_then(|p| p.last_mut()) {
                last.1 = cost.programs();
            }

            *self.dirty.entry(path.clone()).or_insert(0) += cost.programs();
        }
    }

    fn restart(&mut self) {
        let began = Instant::now();

        self.server = Server::start(
            &self.dir,
            &self.stdlib,
            self.config.trusted,
            self.config.workers,
        );
        let opened: Vec<(PathBuf, (i32, String))> = self
            .open
            .iter()
            .map(|(p, v)| (p.clone(), v.clone()))
            .collect();

        for (path, (version, text)) in opened {
            self.server.open(&path, version, &text);
        }

        self.seen_log = 0;
        let settled = self.server.settle(10_000);

        self.report
            .restarts
            .push((began.elapsed().as_secs_f64(), self.server.log().len()));

        match settled {
            Ok(progress) => {
                self.check_progress("restart", &progress);
                self.check_startup_compiles();
            }
            Err(stuck) => self.fail("W4", &format!("{stuck} after a restart")),
        }
    }

    /// Every program compiled once or twice at most while indexing from nothing (W1: re-indexing
    /// too much), and no program waits on the others.
    fn check_startup_compiles(&mut self) {
        let mut count: BTreeMap<PathBuf, usize> = BTreeMap::new();

        for record in self.server.log() {
            if record.kind == CompileKind::Program {
                *count.entry(record.root).or_default() += 1;
            }
        }

        let programs = self.server.roots().map_or(count.len(), |r| r.len());
        let total: usize = count.values().sum();

        if total > programs * 2 + 2 {
            let again: Vec<String> = count
                .iter()
                .filter(|(_, n)| **n > 2)
                .map(|(p, n)| format!("{} x{n}", self.name(p)))
                .collect();

            self.fail(
                "W1",
                &format!(
                    "indexing {programs} programs from nothing compiled {total} times: {again:?}"
                ),
            );
        }
    }

    // ---- checks ----

    fn check_cost(&mut self, step: &Step, file: &Path, cost: &Cost, expect: Expect) {
        if !self.config.scope {
            if matches!(expect, Expect::AtMost(..)) {
                self.report.restored_free += usize::from(cost.programs() == 0);
                self.report.restored_paid += usize::from(cost.programs() > 0);
            }

            return;
        }

        let counted: BTreeSet<&PathBuf> = cost.roots.iter().collect();

        match expect {
            Expect::Anything => {}
            Expect::Nothing(what) => {
                if cost.programs() + cost.bodies > 0 {
                    self.fail(
                        "W2",
                        &format!(
                            "{what} ({step:?}) re-checked {} programs and {} bodies: {:?}",
                            cost.programs(),
                            cost.bodies,
                            self.names(&counted)
                        ),
                    );
                }
            }
            Expect::AtMost(n, what) => {
                self.check_readers(step, file, cost);

                // A program that failed to compile since the edit may read the file now (a failing
                // program looks through its folder for a metaprogram), and undoing the edit checks
                // it too, so the bound is at least every program that reads the file.
                let readers = self.programs_with(file).len();
                let n = if cost.programs() > n {
                    n.max(readers)
                } else {
                    n
                };

                if cost.programs() > n {
                    self.fail(
                        "W2",
                        &format!(
                            "{step:?} re-checked {} programs, more than {what} ({n}): {:?}",
                            cost.programs(),
                            self.names(&counted)
                        ),
                    );
                }

                if cost.programs() == 0 {
                    self.report.restored_free += 1;
                } else {
                    self.report.restored_paid += 1;
                }
            }
            Expect::Subset => self.check_readers(step, file, cost),
            Expect::Mentioning => self.check_named(step, file, cost),
        }
    }

    /// W1: only programs that read `file` were re-checked.
    fn check_readers(&mut self, step: &Step, file: &Path, cost: &Cost) {
        self.check_allowed(step, file, cost, false);
    }

    /// W1 for a created or deleted file: the programs that read it, and those that name it.
    fn check_named(&mut self, step: &Step, file: &Path, cost: &Cost) {
        self.check_allowed(step, file, cost, true);
    }

    fn check_allowed(&mut self, step: &Step, file: &Path, cost: &Cost, by_name: bool) {
        let allowed = self.allowed_roots(file, by_name);
        let counted: BTreeSet<&PathBuf> = cost.roots.iter().collect();
        let extra: Vec<&&PathBuf> = counted
            .iter()
            .filter(|r| !allowed.contains(**r) && self.files_of.contains_key(**r))
            .collect();

        if !extra.is_empty() {
            let all = self.server.roots().map_or(0, |r| r.len());

            self.fail(
                "W1",
                &format!(
                    "{step:?} of {} re-checked {} of {all} programs, {} of which do not read it: {:?}",
                    self.name(file),
                    counted.len(),
                    extra.len(),
                    extra.iter().map(|p| self.name(p)).collect::<Vec<_>>()
                ),
            );
        }
    }

    fn names(&self, roots: &BTreeSet<&PathBuf>) -> Vec<String> {
        roots.iter().map(|p| self.name(p)).collect()
    }

    /// The programs that may be re-checked for a change to `file`: those that read it, and, for
    /// a created or deleted file, those whose files name it.
    fn allowed_roots(&self, file: &Path, by_name: bool) -> BTreeSet<PathBuf> {
        let mut allowed = self.programs_with(file);

        allowed.insert(file.to_path_buf());

        if by_name {
            let stem = file
                .file_stem()
                .map_or_default(|s| s.to_string_lossy().into_owned());

            for (root, files) in &self.files_of {
                let mentions = files
                    .iter()
                    .chain(std::iter::once(root))
                    .filter_map(|f| self.disk.get(f))
                    .any(|t| t.contains(&stem));

                if mentions {
                    allowed.insert(root.clone());
                }
            }

            // A program that listed the folder (to look for a metaprogram beside it) sees a
            // file appear in it or go.
            for (root, (_, dirs)) in &self.reads_of {
                if file.ancestors().any(|d| dirs.iter().any(|l| l == d)) {
                    allowed.insert(root.clone());
                }
            }
        }

        allowed
    }

    fn check_edit_latency(&mut self, path: &Path, seconds: f64, first: &Cost) {
        if first.programs() > 1 {
            let counted: BTreeSet<&PathBuf> = first.roots.iter().collect();

            self.fail(
                "W3",
                &format!(
                    "the diagnostics of {} needed {} program compiles: {:?}",
                    self.name(path),
                    first.programs(),
                    self.names(&counted)
                ),
            );
        }

        let every = self.config.latency_every;

        if every == 0 || !self.edits.is_multiple_of(every) {
            return;
        }

        let Some(text) = self.open.get(path).map(|(_, t)| t.clone()) else {
            return;
        };
        let mut fresh = Server::start(
            &self.dir,
            &self.stdlib,
            self.config.trusted,
            self.config.workers,
        );
        let began = Instant::now();

        fresh.open(path, 1, &text);
        let alone = began.elapsed().as_secs_f64();

        self.report.latencies.push((seconds, alone));
        let limit = self.config.latency_factor * alone + self.config.latency_slack.as_secs_f64();

        if seconds > limit {
            self.fail(
                "W3",
                &format!(
                    "the diagnostics of {} took {seconds:.2}s; a fresh server needs {alone:.2}s \
                     for it alone (limit {limit:.2}s)",
                    self.name(path)
                ),
            );
        }
    }

    fn check_progress(&mut self, what: &str, progress: &Progress) {
        let mut last = None::<u64>;
        let mut open = false;

        for value in &progress.values {
            match value["kind"].as_str() {
                Some("begin") => {
                    open = true;
                    last = value["percentage"].as_u64();
                }
                Some("report") => {
                    let now = value["percentage"].as_u64();

                    if !open {
                        self.fail(
                            "W4",
                            &format!("{what}: a progress report outside begin and end"),
                        );
                    }

                    if now < last {
                        self.fail(
                            "W4",
                            &format!(
                                "{what}: progress went back from {last:?} to {now:?}: {:?}",
                                progress.values
                            ),
                        );
                    }

                    if now > Some(100) {
                        self.fail("W4", &format!("{what}: progress past 100: {now:?}"));
                    }

                    last = now;
                }
                Some("end") => open = false,
                _ => {}
            }
        }

        if open {
            self.fail(
                "W4",
                &format!("{what}: progress never ended: {:?}", progress.values),
            );
        }

        for (wall, compiled, compiles) in &progress.gaps {
            self.report.longest_gap = self.report.longest_gap.max(*wall);

            // Between two advances: a program or two, and the time is theirs.
            if *compiles > 2 {
                self.fail(
                    "W4",
                    &format!("{what}: the counts sat still for {compiles} compiles ({wall:.1}s)"),
                );
            }

            // Time outside the compiles (lints, answering) is reported, not checked: it varies
            // with the machine.
            let _ = compiled;
        }
    }

    /// W5: the errors of every file equal those of a fresh server on the same files and open
    /// buffers.
    fn compare_fresh(&mut self, when: &str) {
        let Ok(_) = self.server.settle(10_000) else {
            return;
        };
        let incremental = self.server.errors();
        let mut fresh = Server::start(
            &self.dir,
            &self.stdlib,
            self.config.trusted,
            self.config.workers,
        );

        for (path, (version, text)) in self.open.clone() {
            fresh.open(&path, version, &text);
        }

        if fresh.settle(10_000).is_err() {
            self.fail(
                "W5",
                &format!("{when}: a fresh server did not finish indexing"),
            );
            return;
        }

        let expected = fresh.errors();

        {
            let differing: Vec<String> = incremental
                .keys()
                .chain(expected.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter(|k| incremental.get(*k) != expected.get(*k))
                // An open file whose edit left a literal or comment unclosed is shown with it
                // left out (`Incomplete lexical edit`), as it was at the typing; a server that
                // opens the text reads the whole file, so the two differ there by design.
                .filter(|k| {
                    !incremental.get(*k).is_some_and(|errors| {
                        errors.iter().any(|e| e.contains("Incomplete lexical edit"))
                    })
                })
                .map(|k| {
                    format!(
                        "{k}: have {:?}, fresh {:?}",
                        incremental.get(k),
                        expected.get(k)
                    )
                })
                .collect();

            if !differing.is_empty() {
                self.fail(
                    "W5",
                    &format!(
                        "{when}: errors differ from a fresh server's:\n    {}",
                        differing.join("\n    ")
                    ),
                );
            }
        }
    }

    fn restore_stdlib(&mut self) {
        for (path, text) in std::mem::take(&mut self.originals) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// What a step may cost.
#[derive(Clone, Copy)]
enum Expect {
    /// Programs that read the file.
    Subset,
    /// Those, and the programs that name a created or deleted file.
    Mentioning,
    /// Nothing at all.
    Nothing(&'static str),
    /// No more programs than this.
    AtMost(usize, &'static str),
    Anything,
}

fn identifier_spans(chars: &[char]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;

    for (i, c) in chars
        .iter()
        .enumerate()
        .chain(std::iter::once((chars.len(), &' ')))
    {
        let word = c.is_alphanumeric() || *c == '_';

        match (start, word) {
            (None, true) if !c.is_ascii_digit() => start = Some(i),
            (Some(s), false) => {
                spans.push((s, i));
                start = None;
            }
            _ => {}
        }
    }

    spans
}
