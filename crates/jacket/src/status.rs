//! jacket's own status: the header, rows, live line and verdict of the commands jacket runs
//! itself ([`Run`]), the `running` row after `jacket run` builds, and the `error:` and `warning:`
//! lines every command prints. Every line is built by `jaic::progress::view`, as jaic's own are.
//! Colour follows jaic's rule (`jaic::render::color_with`, which `jaic::progress::mode_with`
//! uses too), so it appears exactly when jaic's header and verdict are coloured.
//!
//! Status goes to standard error. Data (`--format json`, listings meant for pipes) stays on
//! standard output, plain.
use std::ffi::OsString;

pub(crate) use jacket_dep::style::Style;
use jaic::progress::Look;
use jaic::progress::view::{self, Glyph, NARROW};

/// Whether status lines are printed for a jaic command line, and in colour: `None` for none.
pub(crate) fn lines(argv: &[OsString]) -> Option<bool> {
    use std::io::IsTerminal;
    lines_with(
        argv,
        std::io::stderr().is_terminal(),
        jacket_config::env::lookup,
    )
}

fn lines_with(
    argv: &[OsString],
    terminal: bool,
    env: impl Fn(&str) -> Option<String>,
) -> Option<bool> {
    let flags = argv.iter().take_while(|a| *a != "-" && *a != "--");
    let mut quiet = false;
    let mut no_color = false;

    for flag in flags {
        quiet |= flag == "-quiet" || flag == "--quiet";
        no_color |= flag == "-no_color" || flag == "-msvc_format";
    }

    let mode = jaic::progress::mode_with(terminal, quiet, no_color, env);
    (mode != jaic::progress::Mode::Off).then(|| mode.colored())
}

/// A command's status on standard error: a header, info rows printed as they are known, a live
/// line redrawn in place on a terminal, and a verdict.
///
/// ```text
/// ❯ new program
///   created    jacket.toml
///   next       cd hello && jacket run
/// ✓ created hello
/// ```
pub(crate) struct Run {
    look: Look,
    live: bool,
    started: std::time::Instant,
    frame: std::sync::atomic::AtomicUsize,
    drawn: std::sync::atomic::AtomicBool,
}

impl Run {
    /// Prints the header: `name` in bold, then dim `meta` (`new program`, `test · 4 tests`).
    pub(crate) fn begin(name: &str, meta: &str) -> Run {
        let style = Style::stderr();
        let run = Run {
            look: style.look(),
            live: jaic::progress::mode(false, false) == jaic::progress::Mode::Live,
            started: std::time::Instant::now(),
            frame: std::sync::atomic::AtomicUsize::new(0),
            drawn: std::sync::atomic::AtomicBool::new(false),
        };

        eprintln!("{}", run.look.header(name, meta));
        run
    }

    pub(crate) fn look(&self) -> Look {
        self.look
    }

    fn erase(&self) {
        if self.drawn.swap(false, std::sync::atomic::Ordering::Relaxed) {
            eprint!("\r\x1b[K");
        }
    }

    /// An info row: a dim label, then the value as it is.
    pub(crate) fn row(&self, label: &str, value: &str) {
        self.erase();
        eprintln!("{}", self.look.row(label, value, NARROW));
    }

    /// Any line, as it is (a test's row, a failure's text).
    pub(crate) fn line(&self, text: &str) {
        self.erase();
        eprintln!("{text}");
    }

    /// The live line: `activity` with a spinner and the seconds so far. Does nothing without a
    /// terminal.
    pub(crate) fn live(&self, activity: &str) {
        if !self.live {
            return;
        }

        let seconds = self.started.elapsed().as_secs_f64();
        let frame = self
            .frame
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let line = self.look.live(frame, activity, seconds, 0);

        self.drawn.store(true, std::sync::atomic::Ordering::Relaxed);
        eprint!("\r{line}\x1b[K");
    }

    /// Seconds since `begin`.
    pub(crate) fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The success verdict: `✓ text`.
    pub(crate) fn ok(self, text: &str) {
        self.erase();
        eprintln!("{}", self.look.ok(text, 0));
    }

    /// The failure verdict: `× text`, with the error count when there is one.
    pub(crate) fn failed(self, text: &str, errors: usize) {
        self.erase();
        eprintln!("{}", self.look.failed(text, errors, 0));
    }
}

/// The `running` row `jacket run` prints after the build's verdict: `  running    path`.
pub(crate) fn running(path: &str, color: bool) {
    eprintln!("{}", Look::stderr(color).row("running", path, NARROW));
}

/// An info row on its own, outside a [`Run`] (a note while a command works): `  watching   2
/// folders`.
pub(crate) fn row(label: &str, value: impl std::fmt::Display) {
    eprintln!(
        "{}",
        Style::stderr()
            .look()
            .row(label, &value.to_string(), NARROW)
    );
}

/// `1.23 s`, a time as a verdict gives it.
pub(crate) fn seconds(seconds: f64) -> String {
    view::seconds(seconds)
}

/// A glyph in the current look's alphabet.
pub(crate) fn glyph(glyph: Glyph) -> &'static str {
    Style::stderr().look().glyph(glyph)
}

/// Prints `error: message` to standard error.
pub(crate) fn error(message: impl std::fmt::Display) {
    eprintln!("{}", Style::stderr().error(&message.to_string()));
}

/// Prints `warning: message` to standard error.
pub(crate) fn warning(message: impl std::fmt::Display) {
    eprintln!("{}", Style::stderr().warning(&message.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn follows_jaic_rules() {
        let none = |_: &str| None;
        let term = |key: &str| (key == "TERM").then(|| "xterm".to_string());

        assert_eq!(lines_with(&argv(&["a.jai"]), false, none), None);
        assert_eq!(lines_with(&argv(&["a.jai"]), true, term), Some(true));
        assert_eq!(lines_with(&argv(&["a.jai", "-quiet"]), true, term), None);
        assert_eq!(
            lines_with(&argv(&["a.jai", "--", "-quiet"]), true, term),
            Some(true)
        );
        assert_eq!(
            lines_with(&argv(&["a.jai", "-no_color"]), true, term),
            Some(false)
        );
        let plain = |key: &str| (key == "JAIC_PROGRESS").then(|| "plain".to_string());

        assert_eq!(lines_with(&argv(&["a.jai"]), false, plain), Some(false));
    }
}
