//! The external programs compile-time code ran, and when it first ran.
//!
//! A build program starts programs (`run_command`, `system`, `create_process`) and waits for
//! them; that wait is not the build program compiling or computing. Each program is timed from
//! its start until compile-time code collected it, which is where a wait ends however it was
//! spelled (`waitpid` with a timeout, a blocking one). Time a workspace's step covers is already
//! the workspace's, and time two programs share is counted once, so [`ProgramRun::seconds`] adds
//! up to wall time spent with a program running outside every workspace step. The ledger is only
//! kept while a status is shown, like the workspaces'.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use super::{live, workspaces};

/// One program, and the wall time it ran that no workspace step or earlier program covers.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramRun {
    /// The program as it was started: its file name, without the folder.
    pub name: String,
    pub seconds: f64,
}

struct Ledger {
    /// Programs started and not collected yet, by process id.
    running: Vec<(i64, String, Instant)>,
    /// What finished programs ran for, so a program running beside them is not counted twice.
    covered: Vec<(Instant, Instant)>,
    runs: Vec<ProgramRun>,
}

static LEDGER: Mutex<Ledger> = Mutex::new(Ledger {
    running: Vec::new(),
    covered: Vec::new(),
    runs: Vec::new(),
});

fn ledger() -> std::sync::MutexGuard<'static, Ledger> {
    LEDGER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether programs are timed: callers skip reading a program's name when they are not.
#[inline]
pub fn timing() -> bool {
    live()
}

/// A program was started as process `pid` (on Windows, the handle it is waited for by). `path` is
/// what it was started as. A process still listed under that number was never collected, and the
/// number has been reused.
pub fn started(pid: i64, path: &str) {
    if live() {
        let mut ledger = ledger();

        ledger.running.retain(|(known, ..)| *known != pid);
        ledger
            .running
            .push((pid, program_name(path), Instant::now()));
    }
}

/// The program a Windows command line starts: its first word, or the text in its first pair of
/// quotes.
///
/// ```
/// use jaic::progress::programs::command_line_program;
///
/// assert_eq!(command_line_program("cmd.exe /c exit"), "cmd.exe");
/// assert_eq!(
///     command_line_program("\"C:\\Program Files\\tool.exe\" -v"),
///     "C:\\Program Files\\tool.exe"
/// );
/// ```
pub fn command_line_program(line: &str) -> &str {
    let line = line.trim_start();

    match line.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or(quoted),
        None => line.split_whitespace().next().unwrap_or(line),
    }
}

/// Compile-time code collected process `pid`: it has ended.
pub fn collected(pid: i64) {
    if !live() {
        return;
    }

    let mut ledger = ledger();

    if let Some(at) = ledger.running.iter().position(|(known, ..)| *known == pid) {
        let (_, name, start) = ledger.running.swap_remove(at);

        finish(&mut ledger, name, start, Instant::now());
    }
}

/// A program that compile-time code started and waited for in one call (`system`) ran from
/// `start` until now.
pub fn ran(command: &str, start: Instant) {
    if live() {
        let first = command.split_whitespace().next().unwrap_or(command);

        finish(&mut ledger(), program_name(first), start, Instant::now());
    }
}

fn finish(ledger: &mut Ledger, name: String, start: Instant, end: Instant) {
    let mut taken = workspaces::span_intervals(end);

    taken.extend_from_slice(&ledger.covered);

    let seconds = uncovered(start, end, &taken);

    ledger.covered.push((start, end));
    ledger.runs.push(ProgramRun {
        name,
        seconds,
    });
}

/// Every program that has ended, in the order they did.
pub fn runs() -> Vec<ProgramRun> {
    ledger().runs.clone()
}

/// The file name of a program started as `path`: `/usr/bin/hdiutil` is `hdiutil`.
fn program_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);

    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// Seconds of `start..end` that none of `taken` covers.
fn uncovered(start: Instant, end: Instant, taken: &[(Instant, Instant)]) -> f64 {
    let mut inside: Vec<_> = taken
        .iter()
        .map(|&(from, to)| (from.max(start), to.min(end)))
        .filter(|(from, to)| from < to)
        .collect();

    inside.sort();

    let mut covered = 0.0;
    let mut reached = start;

    for (from, to) in inside {
        let from = from.max(reached);

        if to > from {
            covered += (to - from).as_secs_f64();
            reached = to;
        }
    }

    ((end - start).as_secs_f64() - covered).max(0.0)
}

static FIRST_RUN: OnceLock<Instant> = OnceLock::new();

/// Compile-time code is about to run, outermost. Only the first call is kept.
#[inline]
pub fn compile_time_began() {
    if live() && FIRST_RUN.get().is_none() {
        let _ = FIRST_RUN.set(Instant::now());
    }
}

/// When compile-time code first ran, if it has.
pub fn first_compile_time_run() -> Option<Instant> {
    FIRST_RUN.get().copied()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_program_is_named_by_its_file() {
        assert_eq!(program_name("/usr/bin/hdiutil"), "hdiutil");
        assert_eq!(program_name("hdiutil"), "hdiutil");
        assert_eq!(program_name("C:\\tools\\zip.exe"), "zip");
    }

    #[test]
    fn time_another_interval_covers_is_counted_once() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        // 100 ms, of which 20..50 is a workspace step and 40..70 an earlier program.
        let taken = [(at(20), at(50)), (at(40), at(70))];

        assert!((uncovered(at(0), at(100), &taken) - 0.05).abs() < 1e-9);
        assert!((uncovered(at(0), at(100), &[]) - 0.1).abs() < 1e-9);
        assert!(uncovered(at(30), at(60), &taken) < 1e-9);
    }
}
