//! jacket's own status lines: the `Running` line after `jacket run` builds, `Creating` after
//! `jacket new`, and the `error:` and `warning:` lines every command prints. Colour follows jaic's
//! rule (`jaic::render::color_with`, which `jaic::progress::mode_with` uses too), so it appears
//! exactly when jaic's `Compiling` and `Finished` lines are coloured.
//!
//! Status goes to standard error. Data (`--format json`, listings meant for pipes) stays on
//! standard output, plain.
use std::ffi::OsString;

pub(crate) use jaic::progress::Verb;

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
const DIM: &str = "2";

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

    /// Style for standard output, for human text that shares it with data.
    pub(crate) fn stdout() -> Style {
        use std::io::IsTerminal;

        Style::decide(std::io::stdout().is_terminal(), jacket_config::env::lookup)
    }

    #[cfg(test)]
    pub(crate) fn plain() -> Style {
        Style {
            color: false,
        }
    }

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

    /// `verb` right-aligned in 12 columns, in the colour of `kind`.
    pub(crate) fn verb(self, kind: Verb, verb: &str) -> String {
        kind.paint(verb, self.color)
    }

    pub(crate) fn dim(self, text: &str) -> String {
        self.paint(DIM, text)
    }

    pub(crate) fn hint(self, text: &str) -> String {
        self.paint(HINT, text)
    }

    /// `verb` right-aligned, then `text`: `   Compiling hello (build.jai)`.
    pub(crate) fn line(self, kind: Verb, verb: &str, text: &str) -> String {
        format!("{} {text}", self.verb(kind, verb))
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

/// Prints `verb` right-aligned in 12 columns, then `text`, like jaic's status lines.
pub(crate) fn print(kind: Verb, verb: &str, text: &str, color: bool) {
    eprintln!("{}", Style::colored(color).line(kind, verb, text));
}

/// Prints a progress line to standard error, coloured when standard error is a terminal.
pub(crate) fn progress(verb: &str, text: &str) {
    eprintln!("{}", Style::stderr().line(Verb::Progress, verb, text));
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
    fn verbs_align_and_paint() {
        let on = Style::colored(true);
        let off = Style::plain();

        assert_eq!(
            on.line(Verb::Progress, "Creating", "program `hello`"),
            "\x1b[1;32m    Creating\x1b[0m program `hello`"
        );
        assert_eq!(
            off.line(Verb::Progress, "Creating", "program `hello`"),
            "    Creating program `hello`"
        );
    }

    #[test]
    fn each_kind_of_line_has_its_own_colour() {
        let on = Style::colored(true);

        assert_eq!(
            on.line(Verb::Progress, "Compiling", "a"),
            "\x1b[1;32m   Compiling\x1b[0m a"
        );
        assert_eq!(
            on.line(Verb::Info, "Toolchain", "a"),
            "\x1b[1;36m   Toolchain\x1b[0m a"
        );
        assert_eq!(
            on.line(Verb::Run, "Running", "a"),
            "\x1b[1;35m     Running\x1b[0m a"
        );
        assert_eq!(
            on.line(Verb::Hint, "Next", "a"),
            "\x1b[1;36m        Next\x1b[0m a"
        );
        assert_eq!(
            Style::plain().line(Verb::Run, "Running", "a"),
            "     Running a"
        );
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
