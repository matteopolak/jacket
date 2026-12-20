//! How status looks, for jaic and jacket alike: a header, indented info rows, a live line and a
//! verdict. Every status line either program prints is built here, so both paint alike.
//!
//! ```text
//! ❯ hello  aarch64-apple-darwin · jaic 0.45.0
//!   front end            330 ms
//!   codegen               53 ms  cranelift 0.134.4 · 8 threads
//!   output             target/out/host/debug/hello
//! ✓ built debug [unoptimized] in 0.76 s
//! ```
//!
//! [`Look`] holds the two choices that change the text: colour, and Unicode or ASCII glyphs.
//! Colour is jaic's shared rule (`render::color_with`); Unicode is the diagnostics renderer's
//! layout choice (`render::detect_with`), so a terminal that gets box-drawing diagnostics gets
//! `❯ ✓ ×` too. The live line is only ever drawn on a terminal; this module just builds it.

/// How to paint and spell status lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Whether text is painted with ANSI colours.
    pub color: bool,
    /// Whether glyphs are Unicode (`❯ ✓ ×`) or ASCII (`> + x`).
    pub unicode: bool,
}

/// The glyphs that have an ASCII spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Prompt,
    Ok,
    Fail,
    Skip,
    Dot,
    Faster,
    Slower,
    Same,
    Spread,
    Arrow,
}

/// The column info rows pad their label to, in a build with phase rows.
pub const WIDE: usize = 22;

/// The column the other commands' info rows pad their label to.
pub const NARROW: usize = 10;

const DIM: &str = "2";
const BOLD: &str = "1";
const GREEN: &str = "32";
const RED: &str = "31";
const YELLOW: &str = "33";
const CYAN: &str = "36";

const SPINNER_UNICODE: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_ASCII: [&str; 4] = ["|", "/", "-", "\\"];

impl Look {
    /// Colour and glyphs as given.
    pub const fn new(color: bool, unicode: bool) -> Look {
        Look {
            color,
            unicode,
        }
    }

    /// The look for standard error: `color` as decided by the caller, glyphs as the diagnostics
    /// renderer's layout says.
    pub fn stderr(color: bool) -> Look {
        use std::io::IsTerminal;
        Look::detect_with(
            color,
            std::io::stderr().is_terminal(),
            jacket_config::env::lookup,
        )
    }

    /// The look for standard output: `color` as decided by the caller, glyphs as the diagnostics
    /// renderer's layout says for a terminal on standard output.
    pub fn stdout(color: bool) -> Look {
        use std::io::IsTerminal;
        Look::detect_with(
            color,
            std::io::stdout().is_terminal(),
            jacket_config::env::lookup,
        )
    }

    /// [`Look::stderr`] with the terminal test and the environment given (for tests).
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let env = |key: &str| (key == "JAIC_DIAGNOSTICS").then(|| "unicode".to_string());
    /// assert!(Look::detect_with(false, false, env).unicode);
    /// ```
    pub fn detect_with(color: bool, terminal: bool, env: impl Fn(&str) -> Option<String>) -> Look {
        let layout =
            crate::render::detect_with(crate::render::ColorChoice::Auto, terminal, env).layout;

        Look::new(color, layout == crate::render::Layout::Unicode)
    }

    /// `text` in the SGR style `code`, or unchanged without colour.
    pub fn paint(self, code: &str, text: &str) -> String {
        if self.color && !text.is_empty() {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn dim(self, text: &str) -> String {
        self.paint(DIM, text)
    }

    pub fn bold(self, text: &str) -> String {
        self.paint(BOLD, text)
    }

    pub fn green(self, text: &str) -> String {
        self.paint(GREEN, text)
    }

    pub fn red(self, text: &str) -> String {
        self.paint(RED, text)
    }

    pub fn yellow(self, text: &str) -> String {
        self.paint(YELLOW, text)
    }

    pub fn cyan(self, text: &str) -> String {
        self.paint(CYAN, text)
    }

    /// The glyph in this look's alphabet.
    pub fn glyph(self, glyph: Glyph) -> &'static str {
        let (unicode, ascii) = match glyph {
            Glyph::Prompt => ("❯", ">"),
            Glyph::Ok => ("✓", "+"),
            Glyph::Fail => ("×", "x"),
            Glyph::Skip => ("○", "o"),
            Glyph::Dot => ("·", "."),
            Glyph::Faster => ("▼", "v"),
            Glyph::Slower => ("▲", "^"),
            Glyph::Same => ("≈", "~"),
            Glyph::Spread => ("±", "+/-"),
            Glyph::Arrow => ("→", "->"),
        };

        if self.unicode {
            unicode
        } else {
            ascii
        }
    }

    /// `a · b · c`, the separator dim.
    pub fn joined(self, parts: &[String]) -> String {
        parts.join(&format!(" {} ", self.dim(self.glyph(Glyph::Dot))))
    }

    /// The first line: bold `❯ name`, then dim `meta`.
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let look = Look::new(false, false);
    /// assert_eq!(
    ///     look.header("hello", "aarch64-apple-darwin · jaic 0.45.0"),
    ///     "> hello  aarch64-apple-darwin · jaic 0.45.0"
    /// );
    /// ```
    pub fn header(self, name: &str, meta: &str) -> String {
        let head = format!("{} {name}", self.glyph(Glyph::Prompt));

        if meta.is_empty() {
            self.bold(&head)
        } else {
            format!("{}  {}", self.bold(&head), self.dim(meta))
        }
    }

    /// An info row: indented two spaces, a dim `label` padded to `width`, then `value`.
    ///
    /// ```
    /// use jaic::progress::view::{Look, NARROW};
    /// let look = Look::new(false, true);
    /// assert_eq!(
    ///     look.row("created", "main.jai", NARROW),
    ///     "  created    main.jai"
    /// );
    /// ```
    pub fn row(self, label: &str, value: &str, width: usize) -> String {
        format!("  {} {value}", self.dim(&format!("{label:<width$}")))
    }

    /// A phase row: dim `label`, the time in white, a dim share, then `note`. `share` is empty
    /// until the share is known.
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let look = Look::new(false, true);
    /// assert_eq!(
    ///     look.phase("codegen", "53 ms", "7%", "cranelift 0.134.4"),
    ///     "  codegen                   53 ms    7%  cranelift 0.134.4"
    /// );
    /// ```
    pub fn phase(self, label: &str, time: &str, share: &str, note: &str) -> String {
        let note = if note.is_empty() {
            String::new()
        } else {
            format!("  {note}")
        };

        format!(
            "  {} {time:>8}  {}{note}",
            self.dim(&format!("{label:<WIDE$}")),
            self.dim(&format!("{share:>4}"))
        )
    }

    /// A detail row under a phase: all dim, the label indented two more, then the notes.
    pub fn detail(self, label: &str, time: &str, share: &str, note: &str) -> String {
        let note = if note.is_empty() {
            String::new()
        } else {
            format!("  {note}")
        };

        format!(
            "  {}",
            self.dim(&format!(
                "{:<WIDE$} {time:>8}  {share:>4}{note}",
                format!("  {label}")
            ))
        )
    }

    /// The spinner frame for the tick `frame`.
    pub fn spinner(self, frame: usize) -> &'static str {
        if self.unicode {
            SPINNER_UNICODE[frame % SPINNER_UNICODE.len()]
        } else {
            SPINNER_ASCII[frame % SPINNER_ASCII.len()]
        }
    }

    /// The live line: spinner, `activity`, the seconds so far and, once there are any, the
    /// warning count.
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let look = Look::new(false, false);
    /// assert_eq!(
    ///     look.live(1, "checking 5,120 procedures", 1.24, 2),
    ///     "/ checking 5,120 procedures  1.2 s  2 warnings"
    /// );
    /// ```
    pub fn live(self, frame: usize, activity: &str, seconds: f64, warnings: usize) -> String {
        let mut line = format!(
            "{} {activity}  {}",
            self.cyan(self.spinner(frame)),
            self.dim(&format!("{seconds:.1} s"))
        );

        if warnings > 0 {
            line.push_str("  ");
            line.push_str(&self.yellow(&count(warnings, "warning", "warnings")));
        }

        line
    }

    /// A success verdict: green `✓`, then `text`, then the warning count when there is one.
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let look = Look::new(false, true);
    /// assert_eq!(
    ///     look.ok("built debug [unoptimized] in 0.76 s", 1),
    ///     "✓ built debug [unoptimized] in 0.76 s  1 warning"
    /// );
    /// ```
    pub fn ok(self, text: &str, warnings: usize) -> String {
        let mut line = format!("{} {text}", self.green(self.glyph(Glyph::Ok)));

        if warnings > 0 {
            line.push_str("  ");
            line.push_str(&self.yellow(&count(warnings, "warning", "warnings")));
        }

        line
    }

    /// A failure verdict: red `×`, `text`, then the error and warning counts.
    ///
    /// ```
    /// use jaic::progress::view::Look;
    /// let look = Look::new(false, false);
    /// assert_eq!(
    ///     look.failed("failed in front end after 0.11 s", 1, 1),
    ///     "x failed in front end after 0.11 s  1 error . 1 warning"
    /// );
    /// ```
    pub fn failed(self, text: &str, errors: usize, warnings: usize) -> String {
        let mut parts = Vec::new();

        if errors > 0 {
            parts.push(self.red(&count(errors, "error", "errors")));
        }

        if warnings > 0 {
            parts.push(self.yellow(&count(warnings, "warning", "warnings")));
        }

        let mut line = format!("{} {text}", self.red(self.glyph(Glyph::Fail)));

        if !parts.is_empty() {
            line.push_str("  ");
            line.push_str(&self.joined(&parts));
        }

        line
    }
}

/// `1 warning`, `2 warnings`.
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!(
        "{n} {}",
        if n == 1 {
            one
        } else {
            many
        }
    )
}

/// `43%`, or `<1%` for a share that rounds to nothing, of `whole`; empty when `whole` is not
/// known.
pub fn percent(part: f64, whole: f64) -> String {
    if whole <= 0.0 {
        return String::new();
    }

    let share = 100.0 * part / whole;

    if share > 0.0 && share < 0.5 {
        "<1%".into()
    } else {
        format!("{share:.0}%")
    }
}

/// `0.76 s`, with two decimals.
pub fn seconds(seconds: f64) -> String {
    format!("{seconds:.2} s")
}

/// A phase's time: `1.23 s`, `412 ms`, `4.2 ms`.
pub fn duration(seconds: f64) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.2} s")
    } else if seconds >= 0.01 {
        format!("{:.0} ms", seconds * 1000.0)
    } else {
        format!("{:.1} ms", seconds * 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNICODE: Look = Look::new(false, true);
    const ASCII: Look = Look::new(false, false);
    const COLOR: Look = Look::new(true, true);

    #[test]
    fn the_header_is_bold_with_dim_meta() {
        assert_eq!(UNICODE.header("hello", "a · b"), "❯ hello  a · b");
        assert_eq!(ASCII.header("hello", "a · b"), "> hello  a · b");
        assert_eq!(
            COLOR.header("hello", "a"),
            "\x1b[1m❯ hello\x1b[0m  \x1b[2ma\x1b[0m"
        );
    }

    #[test]
    fn rows_pad_the_label_and_leave_the_value_plain() {
        assert_eq!(
            COLOR.row("output", "x/y", NARROW),
            "  \x1b[2moutput    \x1b[0m x/y"
        );
        assert_eq!(
            ASCII.row("next", "jacket run", NARROW),
            "  next       jacket run"
        );
    }

    #[test]
    fn verdicts_use_the_glyph_of_the_look() {
        assert_eq!(UNICODE.ok("built", 0), "✓ built");
        assert_eq!(ASCII.ok("built", 0), "+ built");
        assert_eq!(UNICODE.failed("failed", 2, 0), "× failed  2 errors");
        assert_eq!(
            ASCII.failed("failed", 1, 1),
            "x failed  1 error . 1 warning"
        );
        assert_eq!(
            COLOR.failed("f", 1, 1),
            "\x1b[31m×\x1b[0m f  \x1b[31m1 error\x1b[0m \x1b[2m·\x1b[0m \x1b[33m1 warning\x1b[0m"
        );
        assert_eq!(UNICODE.failed("failed", 0, 0), "× failed");
    }

    #[test]
    fn the_live_line_spins_and_counts_warnings_once_there_are_some() {
        assert_eq!(
            UNICODE.live(0, "parsing 38 files", 0.04, 0),
            "⠋ parsing 38 files  0.0 s"
        );
        assert_eq!(
            ASCII.live(5, "linking", 2.0, 1),
            "/ linking  2.0 s  1 warning"
        );
        assert_eq!(ASCII.spinner(4), "|");
        assert_eq!(UNICODE.spinner(10), "⠋");
    }

    #[test]
    fn colour_off_has_no_control_codes() {
        for look in [UNICODE, ASCII] {
            let text = [
                look.header("a", "b"),
                look.row("c", "d", WIDE),
                look.phase("e", "1 ms", "9%", "f"),
                look.live(0, "g", 1.0, 1),
                look.failed("h", 1, 1),
            ]
            .join("\n");

            assert!(!text.contains('\x1b'), "{text}");
        }
    }

    #[test]
    fn the_unicode_choice_follows_the_diagnostics_layout() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_string())
            }
        };

        assert!(Look::detect_with(false, true, env(&[("LANG", "en_US.UTF-8")])).unicode);
        assert!(!Look::detect_with(false, true, env(&[("LANG", "C")])).unicode);
        assert!(!Look::detect_with(false, false, env(&[("LANG", "en_US.UTF-8")])).unicode);
        assert!(
            !Look::detect_with(false, true, env(&[("TERM", "dumb"), ("LANG", "x.UTF-8")])).unicode
        );
        assert!(Look::detect_with(false, true, env(&[("WT_SESSION", "1")])).unicode);
        assert!(Look::detect_with(false, false, env(&[("JAIC_DIAGNOSTICS", "unicode")])).unicode);
        assert!(
            !Look::detect_with(
                false,
                true,
                env(&[("JAIC_DIAGNOSTICS", "ascii"), ("LANG", "x.UTF-8")])
            )
            .unicode
        );
    }

    #[test]
    fn phase_rows_line_up() {
        assert_eq!(
            ASCII.phase("front end", "330 ms", "43%", ""),
            "  front end                330 ms   43%"
        );
        assert_eq!(
            ASCII.detail("lower", "6.4 ms", "1%", ""),
            "    lower                  6.4 ms    1%"
        );
    }

    #[test]
    fn counts_and_times_read_at_a_glance() {
        assert_eq!(count(1, "warning", "warnings"), "1 warning");
        assert_eq!(count(0, "warning", "warnings"), "0 warnings");
        assert_eq!(seconds(0.756), "0.76 s");
        assert_eq!(duration(1.234), "1.23 s");
        assert_eq!(duration(0.412), "412 ms");
        assert_eq!(duration(0.0042), "4.2 ms");
        assert_eq!(percent(0.61, 1.0), "61%");
        assert_eq!(percent(0.001, 1.0), "<1%");
        assert_eq!(percent(0.5, 0.0), "");
    }
}
