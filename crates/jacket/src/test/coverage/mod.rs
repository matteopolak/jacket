//! `jacket test --coverage`: which lines of the code under test the tests ran.
//! See docs/tools/jacket-test.md and docs/tools/coverage.md.
//!
//! Every program the tests run (the unit-test program of a root, each golden program and each
//! doc example) is built with `jaic -coverage`, which numbers its basic blocks and makes each
//! process that runs it write the blocks it ran at exit (`JAIC_COVERAGE_DIR`). Each process gets
//! a folder of its own; when it ends its blocks are read and the folder is deleted, so a thousand
//! tests do not leave a thousand files. The DWARF line table of the program
//! (`llvm-dwarfdump --debug-line`) turns blocks into lines. The unit-test program is run by many
//! processes, so its blocks are merged and read after the run; any other program is run once and
//! read at once, on the thread that ran it. The result is a table per file or module and an lcov
//! or html file, which can also be recorded as a baseline or compared with one.
//!
//! The test runner tells the runtime where each test starts, so a process that ran a batch of
//! unit tests also says which blocks (or, interpreted, which lines) ran in each. Those become
//! `Data::covered_by`: for every reported line, the tests that ran it. A golden program or doc
//! example is one test per process, so everything it ran belongs to that test.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod baseline;
#[cfg(test)]
mod by_test;
mod dwarf;
mod html;
mod procedures;
mod report;

use baseline::Baseline;
use report::{Data, Group, lcov, rows, table};

use crate::cli::{CoverageBy, CoverageFormat};

/// A basic block of a program: how often it ran, and whether it is the entry of a function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Block {
    pub count: u64,
    pub entry: bool,
}

/// The blocks of a program, by link-time address.
type Blocks = BTreeMap<u64, Block>;

/// The lines of each source file, and how often they ran.
pub(super) type Files = BTreeMap<PathBuf, BTreeMap<u32, u64>>;

/// For each file and line, the tests that ran it, as indexes into `Data::tests`.
pub(super) type CoveredBy = BTreeMap<PathBuf, BTreeMap<u32, Vec<u32>>>;

/// Runs of rows of a program's block table, first and last included.
type Rows = Vec<(u32, u32)>;

/// A test a native process reported, and the blocks that ran in it.
#[derive(Debug, PartialEq, Eq)]
struct Section {
    name: String,
    rows: Rows,
}

/// What the processes that ran a native program ran: its blocks, merged. Its rows are numbered
/// in the order the table lists the blocks, which is the same for every process of one program.
#[derive(Debug, Default, PartialEq, Eq)]
struct Program {
    blocks: Blocks,
    /// The address of each row.
    order: Vec<u64>,
}

/// A native program's line table, and the reported lines each of its blocks holds.
struct Table {
    rows: Vec<dwarf::Row>,
    sites: dwarf::Sites,
    /// Where each row of the program's block table is among its blocks by address, the order
    /// `sites` numbers them in.
    rank: Vec<Option<usize>>,
}

/// The table of a program many processes run, read by the first of them to be collected.
type SharedTable = Arc<OnceLock<Result<Arc<Table>, String>>>;

/// The names of the tests, by the index `covered_by` gives them.
#[derive(Default)]
struct Names {
    list: Vec<String>,
    index: BTreeMap<String, u32>,
}

/// What `--coverage` writes and checks.
pub(super) struct Output {
    /// The file that gets the report, in `format`.
    pub out: PathBuf,
    pub format: CoverageFormat,
    /// What a row of the printed table is.
    pub by: CoverageBy,
    /// A recorded baseline to compare with: a module covering fewer lines by more than `margin`
    /// percentage points fails the run.
    pub baseline: Option<PathBuf>,
    pub margin: f64,
    /// Where to record the baseline of this run.
    pub record: Option<PathBuf>,
    /// A markdown table of the modules is added to this file (`$GITHUB_STEP_SUMMARY`).
    pub summary: Option<PathBuf>,
}

/// What is measured and where it is found.
pub(super) struct Config {
    pub output: Output,
    /// A folder per test process is made below this one.
    pub dir: PathBuf,
    /// Files below these folders are reported, except those below `exclude` and those in a
    /// folder named `tests`.
    pub include: Vec<PathBuf>,
    pub exclude: Vec<PathBuf>,
    /// Paths in the table are shown from here.
    pub base: PathBuf,
    /// Lists the procedures of the reported folders, for the target of the tests.
    pub jaic: PathBuf,
    /// The standard library `jaic` reads (`JAIC_STDLIB`).
    pub stdlib: PathBuf,
    pub jaic_flags: Vec<String>,
    /// The programs are native, so reading their debug info needs `llvm-dwarfdump`.
    pub native: bool,
}

pub(super) struct Coverage {
    output: Output,
    dir: PathBuf,
    include: Vec<PathBuf>,
    exclude: Vec<PathBuf>,
    base: PathBuf,
    /// Reads the debug info of native programs; interpreted runs need none.
    dwarfdump: Option<PathBuf>,
    jaic: PathBuf,
    stdlib: PathBuf,
    jaic_flags: Vec<String>,
    next: AtomicUsize,
    /// The blocks of programs many processes ran, until the run ends.
    programs: Mutex<BTreeMap<PathBuf, Program>>,
    /// The line tables of those programs. Each process's tests are turned into lines as it is
    /// collected, so what a test ran is not kept until the end.
    tables: Mutex<BTreeMap<PathBuf, SharedTable>>,
    /// The tests that ran something, and which of them ran each line.
    names: Mutex<Names>,
    covered: Mutex<CoveredBy>,
    /// The lines of the programs already read.
    files: Mutex<Files>,
    /// How often functions were entered, by the line they start on.
    entries: Mutex<Files>,
    /// Which file a path of debug info is, when it is one to report.
    known: Mutex<BTreeMap<String, Option<PathBuf>>>,
    /// The first program whose debug info could not be read.
    failure: Mutex<Option<String>>,
    /// Test processes that ran and did not leave what they ran.
    lost: Mutex<Vec<String>>,
}

/// What the run files of a folder held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Collected {
    /// Files that were what a process writes when it ends.
    pub recorded: usize,
    /// Files that were not: cut short, or from something else.
    pub unreadable: usize,
}

/// What a run measured.
pub(super) struct Measured {
    pub data: Data,
    /// The procedures in no program the tests ran, counted as not run.
    pub unbuilt: usize,
}

/// How a finished report went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Held,
    /// A module (or all of them) covers less than the baseline by more than the margin.
    Dropped,
}

impl Coverage {
    /// Coverage per `config`. For native programs it fails when the tool that reads debug info
    /// is missing.
    pub(super) fn new(config: Config) -> Result<Coverage, String> {
        let dwarfdump = if config.native {
            Some(dwarf::find_dwarfdump()?)
        } else {
            dwarf::find_dwarfdump().ok()
        };

        Ok(Coverage {
            output: config.output,
            dir: config.dir,
            include: config.include,
            exclude: config.exclude,
            base: config.base,
            dwarfdump,
            jaic: config.jaic,
            stdlib: config.stdlib,
            jaic_flags: config.jaic_flags,
            next: AtomicUsize::new(0),
            programs: Mutex::new(BTreeMap::new()),
            tables: Mutex::default(),
            names: Mutex::default(),
            covered: Mutex::default(),
            files: Mutex::new(Files::new()),
            entries: Mutex::new(Files::new()),
            known: Mutex::new(BTreeMap::new()),
            failure: Mutex::new(None),
            lost: Mutex::new(Vec::new()),
        })
    }

    /// A fresh folder for one test process to write its blocks to.
    pub(super) fn run_dir(&self) -> PathBuf {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let dir = self.dir.join(n.to_string());
        let _ = std::fs::create_dir_all(&dir);

        dir
    }

    /// Merges what the processes that were given `dir` wrote into the blocks of their program,
    /// to be read after the run, and deletes the folder. For a program many processes run. What
    /// an interpreted run wrote is lines already, and is added at once. `labels` gives the name
    /// to report for each test name the processes were asked to run.
    pub(super) fn collect(&self, dir: &Path, labels: &BTreeMap<String, String>) -> Collected {
        let found = runs(dir);
        let collected = found.counted();
        let label = |name: String| label_of(labels, name);

        self.lose_files(&found.unreadable);

        for run in found.runs {
            match run {
                Run::Blocks(native) => {
                    let mut programs = self.programs.lock().expect("lock");
                    let merged = programs.entry(native.program.clone()).or_default();
                    let same_table = merged.order.is_empty() || merged.order == native.order;

                    for (address, block) in native.blocks {
                        let into: &mut Block = merged.blocks.entry(address).or_default();

                        into.count += block.count;
                        into.entry |= block.entry;
                    }

                    if merged.order.is_empty() {
                        merged.order.clone_from(&native.order);
                    }

                    drop(programs);

                    if native.sections.is_empty() {
                        continue;
                    }

                    if !same_table {
                        self.lost("a program was built twice during the run, so which tests ran what is not known".into());
                        continue;
                    }

                    match self.shared_table(&native.program, &native.order) {
                        Ok(table) => self.attribute(
                            &table,
                            native.sections.into_iter().map(|s| Section {
                                name: label(s.name),
                                rows: s.rows,
                            }),
                        ),
                        Err(error) => {
                            self.failure.lock().expect("lock").get_or_insert(error);
                        }
                    }
                }
                Run::Lines(run) => self.add_lines(
                    run.files,
                    run.tests
                        .into_iter()
                        .map(|(name, files)| (label(name), files))
                        .collect(),
                ),
            }
        }

        let _ = std::fs::remove_dir_all(dir);
        collected
    }

    /// Reads the lines of the programs the processes that were given `dir` ran now, and deletes
    /// the folder. For a program built to run once, which is read while it still exists: all of
    /// it is the one test `label`, or no test (what the compiler ran at compile time).
    pub(super) fn collect_once(&self, dir: &Path, label: Option<&str>) {
        let found = runs(dir);

        self.lose_files(&found.unreadable);

        for run in found.runs {
            let native = match run {
                Run::Blocks(native) => native,
                Run::Lines(run) => {
                    let ran = run
                        .files
                        .iter()
                        .map(|(path, lines)| {
                            let ran = lines.iter().filter(|(_, n)| **n > 0).map(|(l, _)| *l);

                            (path.clone(), ran.collect())
                        })
                        .collect();
                    let tests = label.map(|l| (l.to_string(), ran)).into_iter().collect();

                    self.add_lines(run.files, tests);

                    continue;
                }
            };

            // A program a test built and deleted again cannot be read.
            if !native.program.exists() {
                continue;
            }

            let ran = native
                .order
                .iter()
                .enumerate()
                .filter(|(_, a)| native.blocks.get(*a).is_some_and(|b| b.count > 0))
                .map(|(row, _)| row as u32);
            let sections = label.map(|name| Section {
                name: name.to_string(),
                rows: runs_of_rows(ran),
            });
            // Read now and not kept: the program is deleted after this.
            let table = self.table(&native.program, &native.order);

            match table {
                Ok(table) => {
                    self.read(&native.blocks, &table);
                    self.attribute(&table, sections);
                }
                Err(error) => {
                    self.failure.lock().expect("lock").get_or_insert(error);
                }
            }
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    /// Notes that a test process ran and left no coverage: `what` says which. Any such process
    /// makes the report incomplete, so the numbers cannot be trusted or recorded.
    pub(super) fn lost(&self, what: String) {
        self.lost.lock().expect("lock").push(what);
    }

    fn lose_files(&self, names: &[String]) {
        for name in names {
            self.lost(format!("{name} is not a coverage file a process finished"));
        }
    }

    /// Why the numbers are too low, when processes that ran left no coverage.
    fn incomplete(&self) -> Option<String> {
        const LISTED: usize = 10;
        let lost = self.lost.lock().expect("lock");

        if lost.is_empty() {
            return None;
        }

        let mut text = format!(
            "{} test processes ended without leaving the coverage of what they ran, so the numbers are too low:",
            lost.len()
        );

        for what in lost.iter().take(LISTED) {
            text.push_str("\n  ");
            text.push_str(what);
        }

        if lost.len() > LISTED {
            text.push_str(&format!("\n  and {} more", lost.len() - LISTED));
        }

        Some(text)
    }

    /// Writes the report and prints the table: to standard output, or to standard error when
    /// that carries machine-readable results. Run before the programs are deleted.
    pub(super) fn report(&self, to_stdout: bool) -> Result<Verdict, String> {
        let measured = self.finish()?;
        let data = &measured.data;
        let out = &self.output.out;
        let text = match self.output.format {
            CoverageFormat::Lcov => lcov(data),
            CoverageFormat::Html => html::render(data, &self.base),
        };

        write_file(out, &text)?;
        let by = match self.output.by {
            CoverageBy::File => Group::File,
            CoverageBy::Module => Group::Module,
        };
        let shown = rows(data, &self.base, by);

        if data.lines.is_empty() {
            eprintln!("jacket: no lines of the tested code ran");
        } else {
            let what = if by == Group::File {
                "File"
            } else {
                "Module"
            };
            let table = table(&shown, what);

            if to_stdout {
                print!("\n{table}");
            } else {
                eprint!("\n{table}");
            }
        }

        if measured.unbuilt > 0 {
            eprintln!(
                "jacket: {} procedures are in no program the tests built; their lines count as not run",
                measured.unbuilt
            );
        }

        eprintln!("jacket: coverage written to {}", out.display());

        // Neither compared with a baseline nor recorded as one: it would count what never ran.
        if let Some(why) = self.incomplete() {
            return Err(why);
        }

        self.compare(data)
    }

    /// Records the baseline, writes the summary and compares with the baseline, as asked.
    fn compare(&self, data: &Data) -> Result<Verdict, String> {
        let modules = rows(data, &self.base, Group::Module);
        let now = Baseline::of(&modules);

        if let Some(path) = &self.output.record {
            write_file(path, &now.render())?;
            eprintln!("jacket: coverage baseline recorded in {}", path.display());
        }

        let baseline =
            match &self.output.baseline {
                Some(path) => {
                    let text = std::fs::read_to_string(path)
                        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

                    Some(Baseline::parse(&text).map_err(|e| {
                        format!("{} is not a coverage baseline: {e}", path.display())
                    })?)
                }
                None => None,
            };
        let drops = baseline
            .as_ref()
            .map_or_else(Vec::new, |b| b.drops(&now, self.output.margin));

        for drop in &drops {
            eprintln!(
                "jacket: coverage of {} dropped from {:.1}% to {:.1}% (allowed: {} points)",
                drop.name, drop.before, drop.after, self.output.margin
            );
        }

        if let Some(path) = &self.output.summary {
            let text = baseline::markdown(&modules, baseline.as_ref(), &drops, self.output.margin);

            append_file(path, &text)?;
        }

        Ok(if drops.is_empty() {
            Verdict::Held
        } else {
            Verdict::Dropped
        })
    }

    /// The lines of every program, read from its debug info, with the procedures no program has
    /// code of as lines that never ran. Run before the programs are deleted.
    pub(super) fn finish(&self) -> Result<Measured, String> {
        self.read_programs()?;

        let mut lines = self.files.lock().expect("lock").clone();
        let entries = self.entries.lock().expect("lock").clone();
        let listed = procedures::list((&self.jaic, &self.stdlib), &self.include, &self.jaic_flags)?;
        let listed: Vec<&procedures::Procedure> = listed
            .iter()
            .filter(|p| self.reported(&p.file.to_string_lossy()).is_some())
            .collect();
        let unbuilt = procedures::unreferenced(&lines, &listed);
        let functions = procedures::functions(&listed, &lines, &entries);

        procedures::add_never_run(&mut lines, &unbuilt);

        let (tests, covered_by) = self.attributed();

        Ok(Measured {
            unbuilt: unbuilt.len(),
            data: Data {
                lines,
                functions,
                tests,
                covered_by,
            },
        })
    }

    /// Reads the programs many processes ran, which `collect` kept.
    fn read_programs(&self) -> Result<(), String> {
        if let Some(error) = self.failure.lock().expect("lock").take() {
            return Err(error);
        }

        let programs = std::mem::take(&mut *self.programs.lock().expect("lock"));

        for (path, program) in &programs {
            let table = self.shared_table(path, &program.order)?;

            self.read(&program.blocks, &table);
        }

        self.tables.lock().expect("lock").clear();
        Ok(())
    }

    /// The names of the tests, and for each line the sorted indexes of those that ran it.
    fn attributed(&self) -> (Vec<String>, CoveredBy) {
        let mut covered_by = std::mem::take(&mut *self.covered.lock().expect("lock"));

        for tests in covered_by.values_mut().flat_map(BTreeMap::values_mut) {
            tests.sort_unstable();
            tests.dedup();
        }

        (self.names.lock().expect("lock").list.clone(), covered_by)
    }

    /// The index of the test `name` in the list of tests.
    fn test_index(&self, name: &str) -> u32 {
        let mut names = self.names.lock().expect("lock");

        if let Some(&index) = names.index.get(name) {
            return index;
        }

        let index = names.list.len() as u32;

        names.list.push(name.to_string());
        names.index.insert(name.to_string(), index);
        index
    }

    /// Adds the lines an interpreted run reported, those of the files to report on, and the
    /// lines each test of it ran.
    fn add_lines(&self, lines: Files, tests: Vec<(String, BTreeMap<PathBuf, Vec<u32>>)>) {
        let wanted: Files = lines
            .into_iter()
            .filter_map(|(path, lines)| {
                Some((self.reported_cached(&path.to_string_lossy())?, lines))
            })
            .collect();

        merge(&mut self.files.lock().expect("lock"), wanted);

        for (name, files) in tests {
            let test = self.test_index(&name);

            for (path, lines) in files {
                let Some(file) = self.reported_cached(&path.to_string_lossy()) else {
                    continue;
                };
                let mut covered = self.covered.lock().expect("lock");
                let by_line = covered.entry(file).or_default();

                for line in lines {
                    by_line.entry(line).or_default().push(test);
                }
            }
        }
    }

    /// The line table of `program`, a native program whose block table lists `order`.
    fn table(&self, program: &Path, order: &[u64]) -> Result<Table, String> {
        let dwarfdump = self
            .dwarfdump
            .as_ref()
            .ok_or("reading debug info needs `llvm-dwarfdump`")?;
        let rows = dwarf::line_table(dwarfdump, &dwarf::debug_file(program))?;

        Ok(self.table_of(rows, order))
    }

    /// [`Coverage::table`] for line table `rows`.
    fn table_of(&self, rows: Vec<dwarf::Row>, order: &[u64]) -> Table {
        // Every block of the table, so the lines of any block a later test runs are known.
        let blocks: Blocks = order
            .iter()
            .map(|&address| {
                let block = Block {
                    count: 1,
                    entry: false,
                };

                (address, block)
            })
            .collect();
        let sites = dwarf::block_sites(&rows, &blocks, |path| self.reported_cached(path));
        let addresses: Vec<u64> = blocks.into_keys().collect();
        let rank = order
            .iter()
            .map(|a| addresses.binary_search(a).ok())
            .collect();

        Table {
            rows,
            sites,
            rank,
        }
    }

    /// [`Coverage::table`] of a program many processes run, read once for all of them.
    fn shared_table(&self, program: &Path, order: &[u64]) -> Result<Arc<Table>, String> {
        let shared = Arc::clone(
            self.tables
                .lock()
                .expect("lock")
                .entry(program.to_path_buf())
                .or_default(),
        );

        // Other programs are collected while this one is read.
        shared
            .get_or_init(|| self.table(program, order).map(Arc::new))
            .clone()
    }

    /// Adds the reported lines the `blocks` of the program `table` is of ran.
    fn read(&self, blocks: &Blocks, table: &Table) {
        let counted = dwarf::block_lines(&table.rows, blocks, |path| self.reported_cached(path));

        merge(&mut self.files.lock().expect("lock"), counted.lines);
        merge(&mut self.entries.lock().expect("lock"), counted.entries);
    }

    /// Notes which of `sections`, the tests of the program `table` is of, ran each reported line.
    fn attribute(&self, table: &Table, sections: impl IntoIterator<Item = Section>) {
        let sites = &table.sites;
        let mut by_key: BTreeMap<u32, Vec<u32>> = BTreeMap::new();

        for section in sections {
            let test = self.test_index(&section.name);

            for &(first, end) in &section.rows {
                for row in first..=end {
                    let Some(&Some(block)) = table.rank.get(row as usize) else {
                        continue;
                    };

                    for &id in sites.of(block) {
                        let tests = by_key.entry(id).or_default();

                        if tests.last() != Some(&test) {
                            tests.push(test);
                        }
                    }
                }
            }
        }

        let mut covered = self.covered.lock().expect("lock");

        for (id, tests) in by_key {
            let (file, line) = sites.keys[id as usize];

            covered
                .entry(sites.paths[file].clone())
                .or_default()
                .entry(line)
                .or_default()
                .extend(tests);
        }
    }

    /// `reported`, remembered by `path`.
    fn reported_cached(&self, path: &str) -> Option<PathBuf> {
        self.known
            .lock()
            .expect("lock")
            .entry(path.to_string())
            .or_insert_with(|| self.reported(path))
            .clone()
    }

    /// The file `path` names when it is code to report on.
    fn reported(&self, path: &str) -> Option<PathBuf> {
        let file = Path::new(path).canonicalize().ok()?;
        let inside = |folders: &[PathBuf]| folders.iter().any(|f| file.starts_with(f));
        // Tests and benchmarks are not the code under test.
        let in_tests = self
            .include
            .iter()
            .filter_map(|f| file.strip_prefix(f).ok())
            .any(|below| {
                below
                    .components()
                    .any(|c| c.as_os_str() == "tests" || c.as_os_str() == "benches")
            });

        (inside(&self.include) && !inside(&self.exclude) && !in_tests).then_some(file)
    }
}

/// The name to report for the test a process named `name`: its label, or for a subtest
/// (`test/sub`) the label of the nearest test above it with the rest of the path after it.
fn label_of(labels: &BTreeMap<String, String>, name: String) -> String {
    if let Some(label) = labels.get(&name) {
        return label.clone();
    }

    let mut cut = name.len();

    while let Some(slash) = name[..cut].rfind('/') {
        if let Some(label) = labels.get(&name[..slash]) {
            return format!("{label}{}", &name[slash..]);
        }

        cut = slash;
    }

    name
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }

    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Adds `text` to the end of `path`, which may hold what others wrote.
fn append_file(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write as _;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Adds the counts of `more` to `files`.
fn merge(files: &mut Files, more: Files) {
    for (path, lines) in more {
        let counts = files.entry(path).or_default();

        for (line, count) in lines {
            *counts.entry(line).or_default() += count;
        }
    }
}

/// Runs of the rows in `rows`, which are in order.
fn runs_of_rows(rows: impl Iterator<Item = u32>) -> Rows {
    let mut runs: Rows = Vec::new();

    for row in rows {
        match runs.last_mut() {
            Some((_, end)) if *end + 1 == row => *end = row,
            _ => runs.push((row, row)),
        }
    }

    runs
}

/// What a native process ran of its program.
#[derive(Debug, PartialEq, Eq)]
struct Native {
    program: PathBuf,
    blocks: Blocks,
    order: Vec<u64>,
    sections: Vec<Section>,
}

/// What an interpreted process ran.
#[derive(Debug, PartialEq, Eq)]
struct Interpreted {
    files: Files,
    /// The lines each test ran, by name and file.
    tests: Vec<(String, BTreeMap<PathBuf, Vec<u32>>)>,
}

/// What a process ran: the blocks of a native program, or the lines of an interpreted one.
#[derive(Debug, PartialEq, Eq)]
enum Run {
    Blocks(Native),
    Lines(Interpreted),
}

/// What every run file in a folder holds.
struct Found {
    runs: Vec<Run>,
    /// The names of the files that hold none.
    unreadable: Vec<String>,
}

impl Found {
    fn counted(&self) -> Collected {
        Collected {
            recorded: self.runs.len(),
            unreadable: self.unreadable.len(),
        }
    }
}

fn runs(dir: &Path) -> Found {
    let mut found = Found {
        runs: Vec::new(),
        unreadable: Vec::new(),
    };

    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // A test's name is whatever bytes its program gave it: only the report's shape matters.
        match std::fs::read(entry.path())
            .ok()
            .and_then(|bytes| parse_run(&String::from_utf8_lossy(&bytes)))
        {
            Some(run) => found.runs.push(run),
            None => found
                .unreadable
                .push(entry.file_name().to_string_lossy().into_owned()),
        }
    }

    found
}

/// The file a process wrote on exit. A program built with `jaic -coverage` writes
/// `jaic-coverage 2`, `exe PATH`, then per module `module N` and an `address entry count` line per
/// block, then for each test the runner marked `test NAME` and the rows of that table (counting
/// from 0) that ran in it, as runs `3-9` and single rows. An interpreted program
/// (`jaic -interp -coverage`) writes `jaic-coverage 2`, `interp`, then a `file PATH` line and a
/// `line count` line for each line of it, and per test `test NAME` with a `file PATH` line and
/// the lines of that file that ran in it as runs. Files of version 1 have no tests.
fn parse_run(text: &str) -> Option<Run> {
    let mut lines = text.lines();

    lines.next()?.starts_with("jaic-coverage").then_some(())?;
    let mut program = None;
    let mut blocks = Blocks::new();
    let mut order = Vec::new();
    let mut files = Files::new();
    let mut interp = false;
    let mut file: Option<PathBuf> = None;
    let mut sections: Vec<Section> = Vec::new();
    let mut tests: Vec<(String, BTreeMap<PathBuf, Vec<u32>>)> = Vec::new();
    // Whether the lines are those of a test.
    let mut in_test = false;

    for line in lines {
        if let Some(name) = line.strip_prefix("test ") {
            in_test = true;
            file = None;

            if interp {
                tests.push((name.to_string(), BTreeMap::new()));
            } else {
                sections.push(Section {
                    name: name.to_string(),
                    rows: Vec::new(),
                });
            }
        } else if in_test && interp {
            if let Some(path) = line.strip_prefix("file ") {
                file = Some(PathBuf::from(path));
            } else {
                let by_file = &mut tests.last_mut()?.1;

                parse_lines(line, by_file.entry(file.clone()?).or_default())?;
            }
        } else if in_test {
            parse_rows(line, order.len(), &mut sections.last_mut()?.rows)?;
        } else if let Some(path) = line.strip_prefix("exe ") {
            program = Some(PathBuf::from(path.trim()));
        } else if line == "interp" {
            interp = true;
        } else if let Some(path) = line.strip_prefix("file ") {
            file = Some(PathBuf::from(path));
        } else if interp {
            let (number, count) = line.split_once(' ')?;
            let counts = files.entry(file.clone()?).or_default();

            *counts.entry(number.parse().ok()?).or_default() += count.parse::<u64>().ok()?;
        } else if !line.starts_with("module ") {
            let mut fields = line.split_whitespace();
            let address = u64::from_str_radix(fields.next()?, 16).ok()?;
            let entry = fields.next()? != "0";
            let count: u64 = fields.next()?.parse().ok()?;
            let block: &mut Block = blocks.entry(address).or_default();

            block.count += count;
            block.entry |= entry;
            order.push(address);
        }
    }

    if interp {
        Some(Run::Lines(Interpreted {
            files,
            tests,
        }))
    } else {
        Some(Run::Blocks(Native {
            program: program?,
            blocks,
            order,
            sections,
        }))
    }
}

/// Adds the runs of rows in `text` (`3-9 12`) to `into`; they must be below `limit`.
fn parse_rows(text: &str, limit: usize, into: &mut Rows) -> Option<()> {
    for token in text.split_whitespace() {
        let (first, last) = if let Some((first, last)) = token.split_once('-') {
            (first.parse::<u32>().ok()?, last.parse::<u32>().ok()?)
        } else {
            let row = token.parse::<u32>().ok()?;

            (row, row)
        };

        if first > last || last as usize >= limit {
            return None;
        }

        into.push((first, last));
    }

    Some(())
}

/// Adds the lines in `text` (`3-9 12`) to `into`.
fn parse_lines(text: &str, into: &mut Vec<u32>) -> Option<()> {
    let mut rows = Rows::new();

    // A line number is at most this: more cannot be a source file.
    parse_rows(text, 1 << 24, &mut rows)?;
    into.extend(rows.into_iter().flat_map(|(first, last)| first..=last));
    Some(())
}

/// The folders below which sources are reported on, as a set (a folder inside another is
/// already covered by it).
pub(super) fn outermost(folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let all: BTreeSet<PathBuf> = folders.into_iter().collect();

    all.iter()
        .filter(|f| !all.iter().any(|other| other != *f && f.starts_with(other)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "jaic-coverage 1\nexe /w/tests\nmodule 3\n1000 1 7\n1010 0 0\n1020 0 1\n";

    #[test]
    fn a_run_file_lists_blocks_and_how_often_they_ran() {
        let Some(Run::Blocks(native)) = parse_run(RUN) else {
            panic!("not a native run");
        };

        assert_eq!(native.program, PathBuf::from("/w/tests"));
        assert_eq!(native.order, [0x1000, 0x1010, 0x1020]);
        assert!(native.sections.is_empty());
        assert_eq!(
            native.blocks.into_iter().collect::<Vec<_>>(),
            [
                (
                    0x1000,
                    Block {
                        count: 7,
                        entry: true
                    }
                ),
                (
                    0x1010,
                    Block {
                        count: 0,
                        entry: false
                    }
                ),
                (
                    0x1020,
                    Block {
                        count: 1,
                        entry: false
                    }
                )
            ]
        );
        assert!(parse_run("something else\n").is_none());
        assert!(
            parse_run("jaic-coverage 1\n1000 1 1\n").is_none(),
            "no exe line"
        );
    }

    #[test]
    fn an_interpreted_run_lists_the_lines_of_its_files() {
        let text = "jaic-coverage 1\ninterp\nfile /p/a.jai\n3 2\n4 0\nfile /p/b.jai\n1 7\n";
        let Some(Run::Lines(run)) = parse_run(text) else {
            panic!("not an interpreted run");
        };
        let files = run.files;

        assert!(run.tests.is_empty());
        assert_eq!(
            files[Path::new("/p/a.jai")],
            BTreeMap::from([(3, 2), (4, 0)])
        );
        assert_eq!(files[Path::new("/p/b.jai")], BTreeMap::from([(1, 7)]));
        assert!(
            parse_run("jaic-coverage 1\ninterp\n3 2\n").is_none(),
            "a line before any file"
        );
    }

    #[test]
    fn a_native_run_lists_the_rows_each_test_ran() {
        let text = format!("{RUN}test a\n0-1\ntest b one\n2 0\ntest c\n");
        let Some(Run::Blocks(native)) = parse_run(&text) else {
            panic!("not a native run");
        };

        assert_eq!(
            native.sections,
            [
                Section {
                    name: "a".into(),
                    rows: vec![(0, 1)]
                },
                Section {
                    name: "b one".into(),
                    rows: vec![(2, 2), (0, 0)]
                },
                Section {
                    name: "c".into(),
                    rows: vec![]
                },
            ]
        );
        assert!(
            parse_run(&format!("{RUN}test a\n0-3\n")).is_none(),
            "a row past the table"
        );
        assert!(
            parse_run(&format!("{RUN}test a\n2-1\n")).is_none(),
            "a run that ends before it starts"
        );
        assert!(parse_run(&format!("{RUN}test a\nx\n")).is_none());
    }

    #[test]
    fn an_interpreted_run_lists_the_lines_each_test_ran() {
        let text = "jaic-coverage 2\ninterp\nfile /p/a.jai\n3 2\ntest one\nfile /p/a.jai\n3-5 9\nfile /p/b.jai\n1\ntest two\n";
        let Some(Run::Lines(run)) = parse_run(text) else {
            panic!("not an interpreted run");
        };

        assert_eq!(run.files[Path::new("/p/a.jai")], BTreeMap::from([(3, 2)]));
        assert_eq!(run.tests.len(), 2);
        assert_eq!(run.tests[0].0, "one");
        assert_eq!(run.tests[0].1[Path::new("/p/a.jai")], [3, 4, 5, 9]);
        assert_eq!(run.tests[0].1[Path::new("/p/b.jai")], [1]);
        assert_eq!(run.tests[1], ("two".to_string(), BTreeMap::new()));
        assert!(
            parse_run("jaic-coverage 2\ninterp\ntest t\n3\n").is_none(),
            "lines before a file"
        );
    }

    #[test]
    fn rows_that_follow_each_other_are_one_run() {
        assert_eq!(
            runs_of_rows([1, 2, 3, 7, 9, 10].into_iter()),
            [(1, 3), (7, 7), (9, 10)]
        );
        assert!(runs_of_rows(std::iter::empty()).is_empty());
    }

    #[test]
    fn the_tests_that_ran_each_line_are_found_from_the_rows_each_ran() {
        let coverage = bare();
        let dir = std::env::temp_dir().join(format!("jacket-cov-attribute-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.jai"), dir.join("b.jai"));

        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();
        let (a, b) = (a.canonicalize().unwrap(), b.canonicalize().unwrap());
        let coverage = Coverage {
            include: vec![dir.canonicalize().unwrap()],
            ..coverage
        };
        // Three blocks that ran, holding a.jai:3, b.jai:7 and a.jai:3 again.
        let table = format!(
            "debug_line[0x0]\ninclude_directories[  0] = \"{d}\"\nfile_names[  0]:\n name: \"a.jai\"\n dir_index: 0\nfile_names[  1]:\n name: \"b.jai\"\n dir_index: 0\n\
0x0000000000001000      3      1      0   0             0       0  is_stmt\n\
0x0000000000001010      7      1      1   0             0       0  is_stmt\n\
0x0000000000001020      3      1      0   0             0       0  is_stmt\n\
0x0000000000001024      4      1      0   0             0       0  is_stmt\n\
0x0000000000001030      3      1      0   0             0       0  end_sequence\n",
            d = dir.canonicalize().unwrap().display()
        );
        let rows = dwarf::parse_line_table(&table);
        // The table lists the blocks in the reverse of address order.
        let table = coverage.table_of(rows, &[0x1020, 0x1010, 0x1000]);

        coverage.attribute(
            &table,
            [
                Section {
                    name: "first".into(),
                    rows: vec![(2, 2)],
                },
                Section {
                    name: "second".into(),
                    rows: vec![(0, 1)],
                },
                Section {
                    name: "outside".into(),
                    rows: vec![],
                },
            ],
        );
        let covered = coverage.covered.lock().unwrap().clone();

        // first ran the block at 0x1000 (a.jai:3); second ran the blocks at 0x1020 and 0x1010.
        assert_eq!(covered[&a][&3], [0, 1]);
        assert_eq!(covered[&b][&7], [1]);
        assert_eq!(
            coverage.names.lock().unwrap().list,
            ["first", "second", "outside"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_of_separate_runs_add_up() {
        let mut files = Files::new();
        let a = PathBuf::from("/p/a.jai");

        merge(&mut files, [(a.clone(), [(1, 2), (2, 0)].into())].into());
        merge(&mut files, [(a.clone(), [(1, 3), (3, 1)].into())].into());
        assert_eq!(
            files[&a].iter().map(|(l, n)| (*l, *n)).collect::<Vec<_>>(),
            [(1, 5), (2, 0), (3, 1)]
        );
    }

    #[test]
    fn files_in_tests_and_benches_folders_are_not_reported() {
        let coverage = bare();
        let dir = std::env::temp_dir().join(format!("jacket-cov-reported-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::create_dir_all(dir.join("benches")).unwrap();

        for name in ["module.jai", "tests/t.jai", "benches/b.jai"] {
            std::fs::write(dir.join(name), "").unwrap();
        }

        let include = dir.canonicalize().unwrap();
        let coverage = Coverage {
            include: vec![include.clone()],
            ..coverage
        };

        assert!(
            coverage
                .reported(&dir.join("module.jai").to_string_lossy())
                .is_some()
        );
        assert!(
            coverage
                .reported(&dir.join("tests/t.jai").to_string_lossy())
                .is_none()
        );
        assert!(
            coverage
                .reported(&dir.join("benches/b.jai").to_string_lossy())
                .is_none()
        );
        assert!(coverage.reported("/nowhere/at/all.jai").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_subtest_is_named_after_its_test() {
        let labels: BTreeMap<String, String> = [("two", "Unit::two"), ("one/a", "Unit::one/a")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into();
        let label = |name: &str| label_of(&labels, name.to_string());

        assert_eq!(label("two"), "Unit::two");
        assert_eq!(label("two/inner/deep"), "Unit::two/inner/deep");
        assert_eq!(label("one/a/b"), "Unit::one/a/b");
        assert_eq!(label("other/x"), "other/x");
    }

    fn bare() -> Coverage {
        Coverage {
            output: Output {
                out: PathBuf::new(),
                format: CoverageFormat::Lcov,
                by: CoverageBy::File,
                baseline: None,
                margin: 0.0,
                record: None,
                summary: None,
            },
            entries: Mutex::default(),
            dir: PathBuf::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            base: PathBuf::new(),
            dwarfdump: None,
            jaic: PathBuf::new(),
            stdlib: PathBuf::new(),
            jaic_flags: Vec::new(),
            next: AtomicUsize::new(0),
            programs: Mutex::default(),
            tables: Mutex::default(),
            names: Mutex::default(),
            covered: Mutex::default(),
            files: Mutex::default(),
            known: Mutex::default(),
            failure: Mutex::default(),
            lost: Mutex::default(),
        }
    }

    #[test]
    fn collecting_says_how_many_runs_were_recorded_and_how_many_files_were_not_runs() {
        let coverage = bare();
        let dir = std::env::temp_dir().join(format!("jacket-cov-collect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            coverage.collect(&dir, &BTreeMap::new()).recorded,
            0,
            "deleted already"
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tests.1.cov"), RUN).unwrap();
        std::fs::write(dir.join("tests.2.cov"), "jaic-coverage 2\ninterp\n").unwrap();
        std::fs::write(dir.join("tests.3.cov"), "jaic-coverage 1\nexe /w/t\n10 1\n").unwrap();
        let found = coverage.collect(&dir, &BTreeMap::new());

        assert_eq!((found.recorded, found.unreadable), (2, 1));
        assert!(!dir.exists(), "the folder is deleted");
        // A file that cannot be read is lost coverage too, even though the process wrote one.
        let text = coverage.incomplete().expect("incomplete");

        assert!(text.contains("tests.3.cov"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_test_named_with_bytes_that_are_not_text_still_leaves_its_coverage() {
        let coverage = bare();
        let dir = std::env::temp_dir().join(format!("jacket-cov-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(&dir).unwrap();
        let mut text =
            b"jaic-coverage 2\nexe /w/tests\nmodule 3\n1000 1 7\n1010 0 0\n1020 0 1\ntest caf"
                .to_vec();

        // A lone continuation byte and a byte that never occurs in UTF-8.
        text.extend([0xc3, 0x28, 0xff]);
        text.extend(b"/\xe2\x82\xac\n0-1\n");
        std::fs::write(dir.join("tests.4.cov"), text).unwrap();
        let found = coverage.collect(&dir, &BTreeMap::new());

        assert_eq!((found.recorded, found.unreadable), (1, 0));
        assert!(coverage.incomplete().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn coverage_a_process_did_not_write_makes_the_report_incomplete() {
        let coverage = bare();

        assert!(coverage.incomplete().is_none());
        coverage.lost("/p/Uuid (Uuid::a) exited with status 0 but wrote no coverage".into());
        coverage.lost("/p/Vt (Vt::b) exited with status 0 but wrote no coverage".into());
        let text = coverage.incomplete().expect("incomplete");

        assert!(text.contains("2 test processes"), "{text}");
        assert!(text.contains("/p/Uuid (Uuid::a)"), "{text}");
        assert!(text.contains("/p/Vt (Vt::b)"), "{text}");
    }

    #[test]
    fn only_the_first_lost_runs_are_listed() {
        let coverage = bare();

        for n in 0..30 {
            coverage.lost(format!("process {n}"));
        }

        let text = coverage.incomplete().expect("incomplete");

        assert!(text.contains("30 test processes"), "{text}");
        assert!(text.contains("process 0"), "{text}");
        assert!(!text.contains("process 29"), "{text}");
        assert!(text.contains("and 20 more"), "{text}");
    }

    #[test]
    fn folders_inside_others_are_dropped() {
        let folders = ["/a/b", "/a", "/c"].map(PathBuf::from);

        assert_eq!(
            outermost(folders),
            [PathBuf::from("/a"), PathBuf::from("/c")]
        );
    }
}
