//! How jacket paints its `error:` and `warning:` lines and the colour its status follows. The
//! `jacket` command and `jacket dep` share it, so every command colours alike.
use jaic::progress::Look;

const WARNING: &str = "1;33";
const ERROR: &str = "1;31";
const HINT: &str = "1;36";
const HELP: &str = "1;32";

/// How jacket's output is painted: bold red `error:` and bold yellow `warning:` labels, cyan
/// `note:` and green `help:` lines. With colour off every method returns the plain text, so the
/// lines read the same in logs and tests.
#[derive(Clone, Copy)]
pub struct Style {
    color: bool,
}

impl Style {
    /// Style for standard error: coloured on a terminal unless `NO_COLOR` or `TERM=dumb`
    /// says otherwise; `FORCE_COLOR` forces it.
    pub fn stderr() -> Style {
        use std::io::IsTerminal;

        Style::decide(std::io::stderr().is_terminal(), jacket_config::env::lookup)
    }

    /// Style for standard output, by the same rule as [`Style::stderr`] with standard output's
    /// terminal.
    pub fn stdout() -> Style {
        use std::io::IsTerminal;

        Style::decide(std::io::stdout().is_terminal(), jacket_config::env::lookup)
    }

    /// The look of this style's output on standard output.
    pub fn stdout_look(self) -> Look {
        Look::stdout(self.color)
    }

    /// Style with colour on or off as given.
    pub fn colored(color: bool) -> Style {
        Style {
            color,
        }
    }

    pub fn plain() -> Style {
        Style {
            color: false,
        }
    }

    fn decide(terminal: bool, env: impl Fn(&str) -> Option<String>) -> Style {
        Style {
            color: jaic::render::color_with(jaic::render::ColorChoice::Auto, terminal, env),
        }
    }

    pub fn is_color(self) -> bool {
        self.color
    }

    /// `text` in the SGR style `code` (`"1;32"`), or unchanged when colour is off.
    pub fn paint(self, code: &str, text: &str) -> String {
        Look::new(self.color, false).paint(code, text)
    }

    /// The look of this style's output: its colour and, by the diagnostics renderer's rule,
    /// Unicode or ASCII glyphs.
    pub fn look(self) -> Look {
        Look::stderr(self.color)
    }

    /// `error: message`, with the label in bold red and the `help:` and `note:` lines of
    /// a longer message in the colours jaic's diagnostics use (green, cyan).
    pub fn error(self, message: &str) -> String {
        self.labelled("error:", ERROR, message)
    }

    /// `warning: message`, with the label in bold yellow.
    pub fn warning(self, message: &str) -> String {
        self.labelled("warning:", WARNING, message)
    }

    /// A bare `error: text`, `warning: text`, `note: text` or `help: text` line, as a message
    /// prints under another line: the label coloured by its kind.
    pub fn tagged(self, label: &str, text: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
