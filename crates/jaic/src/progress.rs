//! The build status `jaic` shows: a header, rows as each phase finishes, a live line redrawn in
//! place on a terminal, and a verdict. See `docs/tools/cli.md`. How each line looks is
//! [`view`], shared with jacket.
//!
//! The compiler reports through relaxed atomics that cost one load when the status is off
//! (`enter`, `file_loaded`, `module_created`, `procedure_checked`). A ticker thread samples them
//! about 12 times a second and redraws; nothing on the compiler's side waits for it. Anything
//! that writes to the terminal when the line may be up calls `before_output` first, which
//! erases it and keeps it down for a moment so output is never mixed with it. Diagnostics found
//! during the build are held back ([`report`]) and print after the verdict.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};

mod block;
mod capture;
mod observe;
pub mod programs;
pub mod view;
mod workspaces;

pub use block::{render_block, unaccounted};
pub use observe::{
    ActivityGuard, Observation, RunGuard, Stepping, expect_files, expect_procedures, observe,
    procedure_queued, reset as reset_observed, run_started, snapshot, work,
};
pub use view::Look;
pub use workspaces::{WorkspaceTime, span as workspace_span, times as workspace_times};

/// How the status is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Nothing.
    Off,
    /// The `Compiling` and `Finished` lines, without colour or control codes.
    Plain,
    /// Those lines in colour, without the status line: `Plain` with colour forced
    /// (`FORCE_COLOR`, `CLICOLOR_FORCE`).
    Colored,
    /// Those lines in colour, and a status line redrawn in place.
    Live,
}

impl Mode {
    /// Whether its lines are in colour.
    pub fn colored(self) -> bool {
        matches!(self, Mode::Colored | Mode::Live)
    }
}

/// Picks the mode. `JAIC_PROGRESS=off|plain|live` wins over everything but `quiet`; otherwise a
/// terminal gets `Live`, or `Plain` when it cannot or should not take control codes (`NO_COLOR`,
/// `-no_color`, `TERM=dumb`, `CI`, a Windows console without ANSI support), and anything else
/// `Off`, so logs and pipes see no change. Colour follows the shared rule
/// ([`crate::render::color_with`]): `Plain` becomes `Colored` when it says colour.
pub fn mode_with(
    terminal: bool,
    quiet: bool,
    no_color: bool,
    env: impl Fn(&str) -> Option<String>,
) -> Mode {
    if quiet {
        return Mode::Off;
    }

    let choice = if no_color {
        crate::render::ColorChoice::Never
    } else {
        crate::render::ColorChoice::Auto
    };
    let colored = crate::render::color_with(choice, terminal, &env);
    let plain = if colored {
        Mode::Colored
    } else {
        Mode::Plain
    };

    match env(jacket_config::env::PROGRESS.name).as_deref() {
        Some("off") => return Mode::Off,
        Some("plain") => return plain,
        Some("live") => return Mode::Live,
        _ => {}
    }

    if !terminal {
        return Mode::Off;
    }

    // Redrawing the status line in place also needs a console that takes control codes, and
    // CI logs keep every redraw, so they get the plain lines.
    let ci = env("CI").is_some_and(|v| !v.is_empty() && v != "0" && v != "false");

    if !colored || ci || crate::render::dumb_terminal(&env) || !crate::render::ansi_console(&env) {
        plain
    } else {
        Mode::Live
    }
}

/// `mode_with` for this process: stderr and its environment.
pub fn mode(quiet: bool, no_color: bool) -> Mode {
    use std::io::IsTerminal;
    mode_with(
        std::io::stderr().is_terminal(),
        quiet,
        no_color,
        jacket_config::env::lookup,
    )
}

/// What the compiler is doing, as the live line names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Starting,
    Parsing,
    Checking,
    /// Compile-time code: `#run`, a constant that needed the interpreter, or a metaprogram.
    Running,
    /// IR for the output, then machine code at `-O0`.
    Generating,
    /// Machine code for an optimized build.
    Optimizing,
    Linking,
    /// The interpreted program runs and owns the terminal: no live line.
    Program,
}

/// The phases by number, as `PHASE` stores them.
const PHASES: [Phase; 8] = [
    Phase::Starting,
    Phase::Parsing,
    Phase::Checking,
    Phase::Running,
    Phase::Generating,
    Phase::Optimizing,
    Phase::Linking,
    Phase::Program,
];

impl Phase {
    /// The stage of a build the phase belongs to, as a failure names it.
    fn stage(self) -> &'static str {
        match self {
            Phase::Generating | Phase::Optimizing => "codegen",
            Phase::Linking => "link",
            _ => "front end",
        }
    }
}

/// Whether the counters below are kept: a status is shown.
static LIVE: AtomicBool = AtomicBool::new(false);

static PHASE: AtomicU8 = AtomicU8::new(Phase::Starting as u8);
/// The last phase that was entered after `Starting`, which is where a failed build stopped.
static LAST: AtomicU8 = AtomicU8::new(Phase::Starting as u8);
static FILES: AtomicU32 = AtomicU32::new(0);
static MODULES: AtomicU32 = AtomicU32::new(0);
static PROCEDURES: AtomicU32 = AtomicU32::new(0);

/// Machine code is optimized, so `Generating` machine code reads `Optimizing`.
static OPTIMIZED: AtomicBool = AtomicBool::new(false);

#[inline]
fn live() -> bool {
    LIVE.load(Ordering::Relaxed)
}

/// Whether the counters are kept: a status is shown, or an observer reads them ([`observe`]).
#[inline]
fn counting() -> bool {
    live() || observe::observed()
}

/// A source file was read into the program.
#[inline]
pub fn file_loaded() {
    if counting() {
        FILES.fetch_add(1, Ordering::Relaxed);
    }
}

/// A module was imported for the first time.
#[inline]
pub fn module_created() {
    if counting() {
        MODULES.fetch_add(1, Ordering::Relaxed);
    }
}

/// A procedure body was checked.
#[inline]
pub fn procedure_checked() {
    if counting() {
        PROCEDURES.fetch_add(1, Ordering::Relaxed);
    }
}

/// The last output written: 0 none, 1 unoptimized, 2 optimized.
static WRITTEN: AtomicU8 = AtomicU8::new(0);

/// An output was written, optimized or not. The verdict names the last one written.
pub fn output_written(optimized: bool) {
    WRITTEN.store(1 + u8::from(optimized), Ordering::Relaxed);
}

/// Whether the last output written was optimized; `None` when none was written.
pub fn written_optimized() -> Option<bool> {
    match WRITTEN.load(Ordering::Relaxed) {
        0 => None,
        level => Some(level == 2),
    }
}

/// The machine code about to be generated is optimized.
pub fn set_optimized(optimized: bool) {
    OPTIMIZED.store(optimized, Ordering::Relaxed);
}

/// Puts the previous phase back when dropped.
#[must_use]
pub struct PhaseGuard {
    /// The phase the terminal status goes back to.
    previous: Option<u8>,
    /// The phase an observer was told about.
    observed: Option<(Phase, u32)>,
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        if let Some(previous) = self.previous {
            workspaces::phase_changing();
            PHASE.store(previous, Ordering::Relaxed);
        }

        if let Some((phase, before)) = self.observed {
            observe::left(phase, before);
        }
    }
}

/// Enter `phase` until the guard is dropped. Phases nest: a `#run` inside checking goes back
/// to checking.
#[inline]
pub fn enter(phase: Phase) -> PhaseGuard {
    if !counting() {
        return PhaseGuard {
            previous: None,
            observed: None,
        };
    }

    let observed = observe::observed().then(|| (phase, observe::entered(phase)));

    if !live() {
        return PhaseGuard {
            previous: None,
            observed,
        };
    }

    let mut phase = phase;

    if phase == Phase::Generating && OPTIMIZED.load(Ordering::Relaxed) {
        phase = Phase::Optimizing;
    }

    if phase == Phase::Program {
        before_output();
    } else {
        LAST.store(phase as u8, Ordering::Relaxed);
    }

    workspaces::phase_changing();
    PhaseGuard {
        previous: Some(PHASE.swap(phase as u8, Ordering::Relaxed)),
        observed,
    }
}

/// What the live line shows, sampled from the counters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub files: u32,
    pub procedures: u32,
}

/// `1234567` as `1,234,567`.
pub fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);

    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }

        out.push(c);
    }

    out
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped(n),
        if n == 1 {
            one
        } else {
            many
        }
    )
}

/// What the live line says the compiler is doing: `parsing 38 files`,
/// `checking 5,120 procedures`, `linking`.
///
/// ```
/// use jaic::progress::{Phase, Status, activity};
/// let status = Status {
///     phase: Phase::Checking,
///     files: 38,
///     procedures: 5120,
/// };
/// assert_eq!(activity(&status), "checking 5,120 procedures");
/// ```
pub fn activity(status: &Status) -> String {
    match status.phase {
        Phase::Starting => "starting".into(),
        Phase::Parsing => format!("parsing {}", plural(status.files, "file", "files")),
        Phase::Checking => format!(
            "checking {}",
            plural(status.procedures, "procedure", "procedures")
        ),
        Phase::Running => "running compile-time code".into(),
        Phase::Generating => format!(
            "generating code {}",
            plural(status.procedures, "procedure", "procedures")
        ),
        Phase::Optimizing => format!(
            "optimizing {}",
            plural(status.procedures, "procedure", "procedures")
        ),
        Phase::Linking => "linking".into(),
        Phase::Program => "running".into(),
    }
}

/// One row of the block between the header and the verdict.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A label and its value: `output  target/out/host/debug/hello`.
    Info {
        label: String,
        value: String,
    },
    /// A phase of the build: its time, its share of the build and notes (the backend, the
    /// thread count), shown dim-separated after the share.
    Phase {
        label: String,
        seconds: f64,
        note: Vec<String>,
    },
    /// A part of the phase above it.
    Detail {
        label: String,
        seconds: f64,
    },
    /// A row of the group `group` (the build program, a workspace). The finished block shows
    /// each group as a row with its members under it; `tag` is shown after the group's share.
    Member {
        group: String,
        tag: String,
        label: String,
        seconds: f64,
        note: Vec<String>,
    },
}

impl Line {
    /// The row as text. `whole` is the time the shares are of; `0.0` leaves them out.
    pub fn render(&self, look: Look, whole: f64) -> String {
        match self {
            Line::Info {
                label,
                value,
            } => look.row(label, value, view::WIDE),
            Line::Phase {
                label,
                seconds,
                note,
            } => look.phase(
                label,
                &view::duration(*seconds),
                &view::percent(*seconds, whole),
                &look.joined(note),
            ),
            Line::Detail {
                label,
                seconds,
            } => look.detail(
                label,
                &view::duration(*seconds),
                &view::percent(*seconds, whole),
                "",
            ),
            Line::Member {
                label,
                seconds,
                note,
                ..
            } => look.detail(
                label,
                &view::duration(*seconds),
                &view::percent(*seconds, whole),
                &look.joined(note),
            ),
        }
    }
}

/// The terminal side, behind one lock that only output and the ticker take.
struct Term {
    mode: Mode,
    look: Look,
    started: Option<Instant>,
    /// The live line is on screen.
    drawn: bool,
    /// No redraw before this: something was just written.
    hold_until: Option<Instant>,
    /// `finish`/`abandon` ran: nothing more is drawn.
    done: bool,
    /// The program's last output stopped inside a line: nothing is drawn until it ends one, and
    /// the next row or verdict starts on a line of its own.
    mid_line: bool,
    warnings: usize,
    errors: usize,
    /// The rows between the header and the verdict.
    lines: Vec<Line>,
    /// How many of `lines` are on screen, directly above the live line. A live status prints
    /// each row as it comes, takes them down before other output and prints them again after.
    printed: usize,
    /// Diagnostics found while the status is up; they print after the verdict.
    deferred: Vec<String>,
    /// Tools a build uses (`backend`, `linker`), kept for the phase rows that name them.
    tools: Vec<(String, String)>,
}

static TERM: Mutex<Term> = Mutex::new(Term {
    mode: Mode::Off,
    look: Look::new(false, false),
    started: None,
    drawn: false,
    hold_until: None,
    done: false,
    mid_line: false,
    warnings: 0,
    errors: 0,
    lines: Vec::new(),
    printed: 0,
    deferred: Vec::new(),
    tools: Vec::new(),
});

impl Term {
    /// Takes the rows and the live line off the screen. The cursor is at the start of the line
    /// below the last row, on the live line when it is drawn.
    fn clear(&mut self) -> String {
        let out = if self.printed > 0 {
            format!("\r\x1b[{}A\x1b[J", self.printed)
        } else if self.drawn {
            "\r\x1b[K".to_string()
        } else {
            String::new()
        };

        self.printed = 0;
        self.drawn = false;
        out
    }

    /// Takes the status down for output that is about to be written, and keeps it down for a
    /// moment after. What comes back is to be written before the output.
    fn step_aside(&mut self) -> String {
        self.hold_until = Some(Instant::now() + HOLD_AFTER_OUTPUT);
        self.clear()
    }

    /// Starts a new line when the program's output ended in the middle of one.
    fn finish_line(&mut self) -> &'static str {
        if std::mem::take(&mut self.mid_line) {
            "\n"
        } else {
            ""
        }
    }

    /// The rows that are not on screen yet, as a live status shows them (without shares: the
    /// whole is not known until the end). The live line must be off the screen.
    fn print_rows(&mut self) -> String {
        let mut out = String::new();

        for line in &self.lines[self.printed..] {
            out.push_str(&line.render(self.look, 0.0));
            out.push('\n');
        }

        self.printed = self.lines.len();
        out
    }

    /// What ends the status: the rows with their shares (over the ones on screen, or on their
    /// own when other output took them down), the verdict, then the diagnostics kept back. The
    /// live line must be off the screen.
    fn conclusion(&mut self, verdict: &str) -> String {
        let block = render_block(&self.lines, self.look);
        let mut out = self.finish_line().to_string();

        if self.printed > 0 {
            out.push_str(&format!("\x1b[{}A", self.printed));
        }

        for line in &block {
            if self.mode == Mode::Live {
                out.push_str(&format!("\r{line}\x1b[K\n"));
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }

        if self.printed > 0 {
            // Fewer lines than were on screen when rows were merged: clear what is left.
            out.push_str("\x1b[J");
        }

        self.printed = 0;
        out.push_str(verdict);
        out.push('\n');

        if !self.deferred.is_empty() {
            out.push('\n');

            for text in std::mem::take(&mut self.deferred) {
                out.push_str(&text);
                out.push('\n');
            }
        }

        out
    }
}

/// How long the line stays down after other output.
const HOLD_AFTER_OUTPUT: Duration = Duration::from_millis(400);

fn lock() -> std::sync::MutexGuard<'static, Term> {
    TERM.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Writes to the real standard error, which is not where the program's own output goes while it
/// is relayed ([`capture`]).
fn write_err(text: &str) {
    capture::write_status(text);
}

/// What the program wrote to a terminal, from the relay: the line comes down, the bytes go to
/// the real terminal `real`, and the line comes back once output has been quiet for a moment.
fn relay_output(real: i32, bytes: &[u8]) {
    let mut term = lock();
    let mut out = term.step_aside().into_bytes();

    out.extend_from_slice(bytes);
    term.mid_line = bytes.last() != Some(&b'\n');
    capture::write_relayed(real, &out);
}

/// Starts the status for building `name`: prints the header (`meta` is the dim text after the
/// name) and, when `Live`, starts redrawing the live line.
pub fn start(mode: Mode, name: &str, meta: &str) {
    if mode == Mode::Off {
        return;
    }

    let mut mode = mode;

    // The program's output reaches a terminal through the relay, which takes the live line
    // down for it. Without the relay there is no live line.
    if mode == Mode::Live && capture::install(relay_output).is_err() {
        mode = Mode::Colored;
    }

    let look = Look::stderr(mode.colored());

    {
        let mut term = lock();

        term.mode = mode;
        term.look = look;
        term.started = Some(Instant::now());
        term.done = false;
    }
    write_err(&format!("{}\n", look.header(name, meta)));
    LIVE.store(true, Ordering::Relaxed);
    // Another jaic started by compile-time code shares this terminal: it must not draw too.
    // Set before the compiler starts any thread that could read the environment.
    #[allow(unsafe_code)]
    // SAFETY: called on the compile thread before the compiler, parse workers or compile-time
    // code start; the only other thread (macOS's main thread) is blocked waiting for this one.
    unsafe {
        std::env::set_var("JAIC_PROGRESS", "off");
    }

    if mode == Mode::Live {
        ticker::start();
    }
}

/// Adds a row to the block. A live status shows it now; a plain one prints the block at the end.
fn push(line: Line) {
    let mut term = lock();

    if term.mode == Mode::Off || term.done {
        return;
    }

    term.lines.push(line);

    if term.mode == Mode::Live {
        let mut out = term.finish_line().to_string();

        if term.drawn {
            out.push_str("\r\x1b[K");
            term.drawn = false;
        }

        out.push_str(&term.print_rows());
        write_err(&out);
    }
}

/// An info row: `note("output", "target/out/host/debug/hello")`.
pub fn note(label: &str, value: &str) {
    push(Line::Info {
        label: label.into(),
        value: value.into(),
    });
}

/// A phase of the build that just finished, `seconds` long, with `note`s after its share.
pub fn phase_row(label: &str, seconds: f64, note: Vec<String>) {
    push(Line::Phase {
        label: label.into(),
        seconds,
        note,
    });
}

/// A part of the phase row above, in `seconds`.
pub fn detail_row(label: &str, seconds: f64) {
    push(Line::Detail {
        label: label.into(),
        seconds,
    });
}

/// A row of the group `group` (`tag` is shown after the group's share), `seconds` long, with
/// `note`s after its share.
pub fn member_row(group: &str, tag: &str, label: &str, seconds: f64, note: Vec<String>) {
    push(Line::Member {
        group: group.into(),
        tag: tag.into(),
        label: label.into(),
        seconds,
        note,
    });
}

/// Whether a status is shown, so callers can skip clocking phases nobody sees.
pub fn shown() -> bool {
    lock().mode != Mode::Off
}

/// Redraws the live line from a thread of its own. The browser build has no threads, so
/// there the line is never drawn.
#[cfg(not(target_arch = "wasm32"))]
mod ticker {
    use std::time::{Duration, Instant};

    use super::{
        FILES, LIVE, Ordering, PHASE, PHASES, PROCEDURES, Phase, Status, activity, lock, write_err,
    };

    /// How often the line is redrawn, and how long it waits at the start (a fast build never shows
    /// it).
    const TICK: Duration = Duration::from_millis(80);

    const FIRST_DRAW: Duration = Duration::from_millis(150);

    pub(super) fn start() {
        let spawned = std::thread::Builder::new()
            .name("jaic-progress".into())
            .spawn(|| {
                std::thread::sleep(FIRST_DRAW);
                let mut frame = 0;

                loop {
                    if !tick(&mut frame) {
                        return;
                    }

                    std::thread::sleep(TICK);
                }
            });

        if spawned.is_err() {
            LIVE.store(false, Ordering::Relaxed);
        }
    }

    /// One redraw. Returns whether to keep going.
    fn tick(frame: &mut usize) -> bool {
        let mut term = lock();

        if term.done {
            return false;
        }

        let now = Instant::now();

        if term.hold_until.is_some_and(|until| now < until) || term.mid_line {
            return true;
        }

        let phase = PHASES
            .get(PHASE.load(Ordering::Relaxed) as usize)
            .copied()
            .unwrap_or(Phase::Checking);

        if phase == Phase::Program {
            return true;
        }

        let status = Status {
            phase,
            files: FILES.load(Ordering::Relaxed),
            procedures: PROCEDURES.load(Ordering::Relaxed),
        };
        let seconds = term
            .started
            .map_or(Duration::ZERO, |s| now - s)
            .as_secs_f64();
        let line = term
            .look
            .live(*frame, &activity(&status), seconds, term.warnings);

        *frame += 1;

        let mut out = String::new();

        // Rows that other output took down come back above the line.
        if term.printed < term.lines.len() {
            out.push_str(&term.clear());
            out.push_str(&term.print_rows());
        }

        out.push_str(&format!("\r{line}\x1b[K"));
        write_err(&out);
        term.drawn = true;
        true
    }
}

#[cfg(target_arch = "wasm32")]
mod ticker {
    pub(super) fn start() {
    }
}

/// Erase the live line before something else is written to the terminal, and keep it down
/// for a moment. One relaxed load when there is no status.
#[inline]
pub fn before_output() {
    if live() {
        erase();
    }
}

#[cold]
fn erase() {
    let mut term = lock();
    let cleared = term.step_aside();

    // The rows come down with the line and are printed again after the output, so what is
    // written next never stands between them and the verdict.
    if !cleared.is_empty() {
        write_err(&cleared);
    }
}

/// Takes the line down before a call into foreign code, unless the program's output is relayed
/// ([`capture`]), which does it for the output itself. Where it is not, any foreign code may
/// print.
#[inline]
pub fn before_foreign_call() {
    if live() && !capture::active() {
        erase();
    }
}

/// Gives the terminal back to the program's own standard output and error and passes on what it
/// wrote, in order. The status calls it when it ends; a process that ends some other way calls
/// it first, so no output is lost.
pub fn release() {
    capture::release();
}

/// [`release`] for a crash handler or another exit that may not lock or allocate.
pub(crate) fn release_now() {
    capture::release_now();
}

/// Whether lines for host builds are shown: `-verbose`.
static VERBOSE: AtomicBool = AtomicBool::new(false);

/// `-verbose` shows the tool rows of host builds too.
pub fn set_verbose(on: bool) {
    VERBOSE.store(on, Ordering::Relaxed);
}

/// Whether anything [`tool`] is told can be shown, so a caller need not ask a program what it
/// is (which starts it) when nothing will print the answer.
pub fn shows_tools() -> bool {
    VERBOSE.load(Ordering::Relaxed) || lock().mode != Mode::Off
}

/// Tells the status which tool a build uses. `backend` and `linker` are kept for the `codegen`
/// and `link` rows ([`tool_note`]); any other (`sysroot`, `script`) is a row of its own for a
/// cross or bare-metal build (`always`) or under `-verbose`, which shows it whatever the mode
/// (a pipe, a log).
pub fn tool(label: &str, text: &str, always: bool) {
    let label = label.to_ascii_lowercase();
    let (mode, look) = {
        let mut term = lock();

        if label == "backend" || label == "linker" {
            term.tools.retain(|(name, _)| *name != label);
            term.tools.push((label.clone(), text.to_string()));
        }

        (term.mode, term.look)
    };
    let verbose = VERBOSE.load(Ordering::Relaxed);
    let is_phase_note = label == "backend" || label == "linker";

    if mode == Mode::Off {
        if verbose {
            before_output();
            write_err(&format!("{}\n", look.row(&label, text, view::NARROW)));
        }

        return;
    }

    if !is_phase_note && (always || verbose) {
        note(&label, text);
    }
}

/// The text `tool` was given for `label` (`backend`, `linker`), for the phase row that names it.
pub fn tool_note(label: &str) -> Option<String> {
    lock()
        .tools
        .iter()
        .find(|(name, _)| name == label)
        .map(|(_, text)| text.clone())
}

/// Prints a diagnostic or other text for the user. While a status is up it waits until the
/// verdict is printed, so nothing comes between the status lines; otherwise it prints now.
pub fn report(text: &str) {
    {
        let mut term = lock();

        if term.mode != Mode::Off && !term.done {
            term.deferred.push(text.to_string());
            return;
        }
    }

    before_output();
    write_err(&format!("{text}\n"));
}

/// [`report`] for an error; the verdict counts it.
pub fn report_error(text: &str) {
    lock().errors += 1;
    report(text);
}

/// [`report`] for a warning; the live line and the verdict count it.
pub fn report_warning(text: &str) {
    lock().warnings += 1;
    report(text);
}

/// [`report_warning`] for each of `texts`, written together: one write, not one for each.
pub fn report_warnings(texts: &[String]) {
    if texts.is_empty() {
        return;
    }

    lock().warnings += texts.len();
    report(&texts.join("\n"));
}

/// Ends the status with `✓ built debug [unoptimized] in 0.76 s`: `verb` is `built` or `checked`,
/// `what` the profile (empty for a check) and `tag` the dim text after it.
pub fn finish(verb: &str, what: &str, tag: &str) {
    let Some(elapsed) = stop() else {
        return;
    };
    let (look, warnings) = {
        let mut term = lock();
        let missing = unaccounted(&term.lines, elapsed);

        // Time no row accounts for is said so, not hidden in another row.
        if let Some(missing) = missing.filter(|_| term.mode != Mode::Off) {
            term.lines.push(Line::Phase {
                label: "unaccounted".into(),
                seconds: missing,
                note: Vec::new(),
            });
        }

        (term.look, term.warnings)
    };
    let mut text = verb.to_string();

    if !what.is_empty() {
        text.push(' ');
        text.push_str(&look.bold(what));
    }

    if !tag.is_empty() {
        text.push(' ');
        text.push_str(&look.dim(tag));
    }

    text.push_str(&format!(" in {}", look.bold(&view::seconds(elapsed))));
    conclude(&look.ok(&text, warnings));
}

/// Ends the status without success (the build failed):
/// `× failed in front end after 0.11 s  1 error · 1 warning`.
pub fn abandon() {
    let Some(elapsed) = stop() else {
        return;
    };
    let (look, errors, warnings) = {
        let term = lock();

        (term.look, term.errors, term.warnings)
    };
    let last = PHASES
        .get(LAST.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Phase::Starting);
    let text = format!(
        "failed in {} after {}",
        last.stage(),
        look.bold(&view::seconds(elapsed))
    );

    conclude(&look.failed(&text, errors, warnings));
}

/// Prints the rows that are not on screen yet, the verdict, then the diagnostics kept back.
fn conclude(verdict: &str) {
    let out = lock().conclusion(verdict);

    write_err(&out);
}

/// A row after the verdict, for what happens next: `running hello.jai`.
pub fn after(label: &str, value: &str) {
    let (mode, look) = {
        let term = lock();

        (term.mode, term.look)
    };

    if mode != Mode::Off {
        write_err(&format!("{}\n", look.row(label, value, view::NARROW)));
    }
}

/// Stops drawing and erases the live line. The seconds since `start`, if it was started and
/// not ended already.
fn stop() -> Option<f64> {
    LIVE.store(false, Ordering::Relaxed);
    // The relay needs the lock to pass on what is left.
    release();
    let mut term = lock();

    if term.mode == Mode::Off || term.done {
        return None;
    }

    term.done = true;

    if term.drawn {
        write_err("\r\x1b[K");
        term.drawn = false;
    }

    Some(term.started.map_or(0.0, |s| s.elapsed().as_secs_f64()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(phase: Phase) -> Status {
        Status {
            phase,
            files: 38,
            procedures: 5120,
        }
    }

    #[test]
    fn activities_name_the_phase_and_its_count() {
        let cases = [
            (Phase::Starting, "starting"),
            (Phase::Parsing, "parsing 38 files"),
            (Phase::Checking, "checking 5,120 procedures"),
            (Phase::Running, "running compile-time code"),
            (Phase::Generating, "generating code 5,120 procedures"),
            (Phase::Optimizing, "optimizing 5,120 procedures"),
            (Phase::Linking, "linking"),
        ];

        for (phase, expected) in cases {
            assert_eq!(activity(&status(phase)), expected);
        }

        let one = Status {
            files: 1,
            ..status(Phase::Parsing)
        };

        assert_eq!(activity(&one), "parsing 1 file");
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    #[test]
    fn a_failure_names_the_stage_it_stopped_in() {
        assert_eq!(Phase::Parsing.stage(), "front end");
        assert_eq!(Phase::Running.stage(), "front end");
        assert_eq!(Phase::Generating.stage(), "codegen");
        assert_eq!(Phase::Linking.stage(), "link");
    }

    #[test]
    fn the_block_shares_add_up_to_the_phases() {
        let lines = [
            Line::Phase {
                label: "front end".into(),
                seconds: 0.3,
                note: Vec::new(),
            },
            Line::Phase {
                label: "codegen".into(),
                seconds: 0.1,
                note: vec!["cranelift 0.134.4".into()],
            },
            Line::Detail {
                label: "lower".into(),
                seconds: 0.025,
            },
            Line::Info {
                label: "output".into(),
                value: "target/out".into(),
            },
        ];
        let block = render_block(&lines, Look::new(false, false));

        assert!(block[0].ends_with("75%"), "{block:?}");
        assert!(block[1].contains("25%  cranelift 0.134.4"), "{block:?}");
        assert!(block[2].contains("6%"), "{block:?}");
        assert_eq!(block[3], "  output                 target/out");
    }

    fn live_term() -> Term {
        Term {
            mode: Mode::Live,
            look: Look::new(false, false),
            started: None,
            drawn: false,
            hold_until: None,
            done: false,
            mid_line: false,
            warnings: 0,
            errors: 0,
            lines: Vec::new(),
            printed: 0,
            deferred: Vec::new(),
            tools: Vec::new(),
        }
    }

    fn phase_line(label: &str, seconds: f64) -> Line {
        Line::Phase {
            label: label.into(),
            seconds,
            note: Vec::new(),
        }
    }

    #[test]
    fn the_phases_of_one_workspace_show_in_the_order_they_run() {
        let lines = [
            phase_line("build script", 0.1),
            phase_line("compile-time code", 0.1),
            phase_line("codegen", 0.1),
            phase_line("link", 0.1),
            phase_line("parse", 0.1),
            phase_line("check", 0.1),
        ];
        let rows = render_block(&lines, Look::new(false, false));
        let labels: Vec<&str> = rows
            .iter()
            .map(|row| row.split_whitespace().next().unwrap())
            .collect();

        assert_eq!(
            labels,
            ["build", "parse", "check", "compile-time", "codegen", "link"]
        );
    }

    #[test]
    fn rows_keep_their_shares_when_other_output_comes_between() {
        let mut term = live_term();

        term.lines.push(phase_line("front end", 0.3));
        term.print_rows();
        term.drawn = true;

        // Output from compile-time code: the rows come down with the live line.
        assert_eq!(term.clear(), "\r\x1b[1A\x1b[J");
        assert_eq!(term.printed, 0);

        term.lines.push(phase_line("codegen", 0.1));

        let again = term.print_rows();

        assert_eq!(again.lines().count(), 2, "{again:?}");

        let end = term.conclusion("done");

        assert!(end.starts_with("\x1b[2A"), "{end:?}");
        assert!(end.contains("75%") && end.contains("25%"), "{end:?}");
    }

    #[test]
    fn rows_taken_down_are_printed_with_their_shares_at_the_end() {
        let mut term = live_term();

        term.lines.push(phase_line("front end", 0.3));
        term.lines.push(phase_line("codegen", 0.1));
        term.print_rows();
        term.clear();

        let end = term.conclusion("done");

        assert!(
            !end.contains('A'),
            "no cursor movement over other output: {end:?}"
        );
        assert!(end.contains("75%") && end.contains("25%"), "{end:?}");
        assert!(end.ends_with("done\n"), "{end:?}");
    }

    #[test]
    fn rows_are_shown_in_the_order_a_build_runs_them() {
        let phase = |label: &str| Line::Phase {
            label: label.into(),
            seconds: 0.1,
            note: Vec::new(),
        };
        let lines = [
            Line::Info {
                label: "toolchain".into(),
                value: "x".into(),
            },
            phase("build script"),
            phase("codegen"),
            Line::Detail {
                label: "lower".into(),
                seconds: 0.05,
            },
            phase("link"),
            phase("front end"),
            Line::Info {
                label: "output".into(),
                value: "y".into(),
            },
        ];
        let block = render_block(&lines, Look::new(false, false));
        let labels: Vec<&str> = block
            .iter()
            .map(|line| line.split_whitespace().next().unwrap())
            .collect();

        assert_eq!(
            labels,
            [
                "toolchain",
                "build",
                "front",
                "codegen",
                "lower",
                "link",
                "output"
            ]
        );
    }

    #[test]
    fn a_phase_that_ran_twice_is_one_row_with_the_total() {
        let phase = |label: &str, seconds: f64| Line::Phase {
            label: label.into(),
            seconds,
            note: Vec::new(),
        };
        let lines = [
            phase("compile-time code", 0.25),
            phase("front end", 0.5),
            phase("compile-time code", 0.25),
        ];
        let block = render_block(&lines, Look::new(false, false));

        assert_eq!(block.len(), 2);
        assert!(
            block[1].contains("500 ms") && block[1].contains("50%"),
            "{block:?}"
        );
        assert!(
            block[0].contains("front end") && block[0].contains("50%"),
            "{block:?}"
        );
    }

    #[test]
    fn a_row_without_a_known_whole_has_no_share() {
        let line = Line::Phase {
            label: "link".into(),
            seconds: 0.047,
            note: Vec::new(),
        };

        assert_eq!(
            line.render(Look::new(false, true), 0.0),
            "  link                      47 ms      "
        );
    }

    #[test]
    fn mode_follows_terminal_and_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_string())
            }
        };
        let term: &[(&str, &str)] = &[("TERM", "xterm-256color")];

        assert_eq!(mode_with(true, false, false, env(term)), Mode::Live);
        assert_eq!(mode_with(false, false, false, env(term)), Mode::Off);
        assert_eq!(mode_with(true, true, false, env(term)), Mode::Off);
        assert_eq!(mode_with(true, false, true, env(term)), Mode::Plain);
        let no_color: &[(&str, &str)] = &[("TERM", "xterm"), ("NO_COLOR", "1")];

        assert_eq!(mode_with(true, false, false, env(no_color)), Mode::Plain);
        // CI keeps every redraw, so a terminal there gets lines; they are coloured like diagnostics.
        let ci: &[(&str, &str)] = &[("TERM", "xterm"), ("CI", "true")];

        assert_eq!(mode_with(true, false, false, env(ci)), Mode::Colored);
        let dumb: &[(&str, &str)] = &[("TERM", "dumb")];

        assert_eq!(mode_with(true, false, false, env(dumb)), Mode::Plain);
        let forced: &[(&str, &str)] = &[("JAIC_PROGRESS", "plain")];

        assert_eq!(mode_with(false, false, false, env(forced)), Mode::Plain);
        let live: &[(&str, &str)] = &[("JAIC_PROGRESS", "live")];

        assert_eq!(mode_with(false, false, false, env(live)), Mode::Live);
        assert_eq!(mode_with(false, true, false, env(live)), Mode::Off);
        let colored: &[(&str, &str)] = &[("JAIC_PROGRESS", "plain"), ("FORCE_COLOR", "1")];

        assert_eq!(mode_with(false, false, false, env(colored)), Mode::Colored);
        assert_eq!(mode_with(false, false, true, env(colored)), Mode::Plain);
        let ci_forced: &[(&str, &str)] = &[("TERM", "xterm"), ("CI", "1"), ("FORCE_COLOR", "1")];

        assert_eq!(mode_with(true, false, false, env(ci_forced)), Mode::Colored);
        let off: &[(&str, &str)] = &[("TERM", "xterm"), ("JAIC_PROGRESS", "off")];

        assert_eq!(mode_with(true, false, false, env(off)), Mode::Off);
    }

    fn member(group: &str, tag: &str, label: &str, seconds: f64) -> Line {
        Line::Member {
            group: group.into(),
            tag: tag.into(),
            label: label.into(),
            seconds,
            note: Vec::new(),
        }
    }

    #[test]
    fn members_show_under_a_row_for_their_group_with_its_total() {
        let lines = [
            Line::Info {
                label: "toolchain".into(),
                value: "x".into(),
            },
            // The workspace's rows come first, as a build makes them.
            member("focus", "", "codegen", 3.0),
            Line::Detail {
                label: "lower".into(),
                seconds: 1.0,
            },
            member("focus", "", "parse", 0.5),
            member("focus", "", "type check", 0.5),
            member("first.jai", "build script", "run", 0.3),
            member("first.jai", "build script", "compile", 0.1),
            member("first.jai", "build script", "programs run", 5.6),
        ];
        let block = render_block(&lines, Look::new(false, false));
        let words: Vec<String> = block
            .iter()
            .map(|line| line.trim().split("  ").next().unwrap().to_string())
            .collect();

        // The build program's group first, members in the order a build runs them, a
        // member's own details under it.
        assert_eq!(
            words,
            [
                "toolchain",
                "first.jai",
                "compile",
                "run",
                "programs run",
                "focus",
                "parse",
                "type check",
                "codegen",
                "lower"
            ],
            "{block:#?}"
        );
        // Shares are of the total, so the two groups add up to the whole.
        assert!(
            block[1].contains("60%") && block[1].ends_with("build script"),
            "{block:#?}"
        );
        assert!(block[5].contains("40%"), "{block:#?}");
    }

    #[test]
    fn a_member_made_twice_is_one_row() {
        let lines = [
            member("focus", "", "compile-time code", 0.2),
            member("focus", "", "compile-time code", 0.3),
        ];
        let block = render_block(&lines, Look::new(false, false));

        assert_eq!(block.len(), 2, "{block:#?}");
        assert!(block[0].contains("500 ms"), "{block:#?}");
    }
}
