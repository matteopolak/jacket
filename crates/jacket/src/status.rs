//! jacket's own status: the header, rows, live line and verdict of the commands jacket runs
//! itself ([`Run`]), the `running` row after `jacket run` builds, and the `error:` and `warning:`
//! lines every command prints. Every line is built by `jaic::progress::view`, as jaic's own are.
//! Colour follows jaic's rule (`jaic::render::color_with`, which `jaic::progress::mode_with`
//! uses too), so it appears exactly when jaic's header and verdict are coloured.
//!
//! Status goes to standard error. Data (`--format json`, listings meant for pipes) stays on
//! standard output, plain.
use std::ffi::OsString;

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

const WARNING: &str = "1;33";
const ERROR: &str = "1;31";
const HINT: &str = "1;36";
const HELP: &str = "1;32";

/// How jacket's output is painted: verbs by what the line says ([`Verb`]: green progress, cyan
/// information, magenta for handing off to the program, cyan hints), bold red `error:` and bold
/// yellow `warning:` labels, dim detail. With colour off every method returns the plain
/// text, so the lines read the same in logs and tests.
#[derive(Clone, Copy)]
pub(crate) struct Style {
    color: bool,
}

impl Style {
    /// Style for standard error: coloured on a terminal unless `NO_COLOR` or `TERM=dumb`
    /// says otherwise; `FORCE_COLOR` forces it.
    pub(crate) fn stderr() -> Style {
        use std::io::IsTerminal;

        Style::decide(std::io::stderr().is_terminal(), jacket_config::env::lookup)
    }

    #[cfg(test)]
    pub(crate) fn plain() -> Style {
        Style {
            color: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn colored(color: bool) -> Style {
        Style {
            color,
        }
    }

    fn decide(terminal: bool, env: impl Fn(&str) -> Option<String>) -> Style {
        Style {
            color: jaic::render::color_with(jaic::render::ColorChoice::Auto, terminal, env),
        }
    }

    #[cfg(test)]
    pub(crate) fn is_color(self) -> bool {
        self.color
    }

    /// `text` in the SGR style `code` (`"1;32"`), or unchanged when colour is off.
    pub(crate) fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    /// The look of this style's output: its colour and, by the diagnostics renderer's rule,
    /// Unicode or ASCII glyphs.
    pub(crate) fn look(self) -> Look {
        Look::stderr(self.color)
    }

    /// `error: message`, with the label in bold red and the `help:` and `note:` lines of
    /// a longer message in the colours jaic's diagnostics use (green, cyan).
    pub(crate) fn error(self, message: &str) -> String {
        self.labelled("error:", ERROR, message)
    }

    /// `warning: message`, with the label in bold yellow.
    pub(crate) fn warning(self, message: &str) -> String {
        self.labelled("warning:", WARNING, message)
    }

    /// A bare `error: text`, `warning: text`, `note: text` or `help: text` line, as a message
    /// prints under another line: the label coloured by its kind.
    pub(crate) fn tagged(self, label: &str, text: &str) -> String {
        let code = match label {
            "error" => ERROR,
            "warning" => WARNING,
            "help" => HELP,
            _ => HINT,
        };

        format!("{} {text}", self.paint(code, &format!("{label}:")))
    }

    fn labelled(self, label: &str, code: &str, message: &str) -> String {
        let mut lines = message.lines();
        let mut out = format!(
            "{} {}",
            self.paint(code, label),
            lines.next().unwrap_or_default()
        );

        for line in lines {
            out.push('\n');

            match line.split_once(':') {
                Some((word @ ("help" | "note"), rest)) => {
                    out.push_str(&self.paint(
                        if word == "help" {
                            HELP
                        } else {
                            HINT
                        },
                        &format!("{word}:"),
                    ));
                    out.push_str(rest);
                }
                _ => out.push_str(line),
            }
        }

        out
    }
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

    fn color_for(terminal: bool, vars: &[(&str, &str)]) -> bool {
        Style::decide(terminal, |key: &str| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        })
        .is_color()
    }

    #[test]
    fn colour_follows_terminal_and_environment() {
        assert!(color_for(true, &[("TERM", "xterm")]));
        assert!(!color_for(false, &[("TERM", "xterm")]));
        assert!(!color_for(true, &[("TERM", "xterm"), ("NO_COLOR", "1")]));
        assert!(!color_for(true, &[("TERM", "dumb")]));
        assert!(color_for(false, &[("FORCE_COLOR", "1")]));
    }

    #[test]
    fn labels_paint_only_the_label() {
        let on = Style::colored(true);
        let off = Style::plain();

        assert_eq!(
            on.error("bad\nhelp: try again"),
            "\x1b[1;31merror:\x1b[0m bad\n\x1b[1;32mhelp:\x1b[0m try again"
        );
        assert_eq!(
            off.error("bad\nhelp: try again"),
            "error: bad\nhelp: try again"
        );
        assert_eq!(on.warning("w"), "\x1b[1;33mwarning:\x1b[0m w");
        assert_eq!(off.warning("w"), "warning: w");
    }
}
