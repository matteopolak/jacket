//! Diagnostics as text: one renderer for `jaic`'s compile and runtime errors, `jailint`'s
//! lints and the command-line tools' own errors.
//!
//! Four layouts (see `crates/jaic-syntax/src/diagnostics.rs`):
//!
//! - `Plain`, used when stderr is not a terminal (pipes, CI logs, tests): each tool's
//!   long-standing ASCII text. `jaic` writes `path:line:col: error: message` with the line
//!   below it (`Report::compact`); `jailint` writes the rustc-like block with a `-->` line.
//! - `Ascii`: on a terminal without UTF-8, a rustc-like block with line numbers, context
//!   lines, labels and fix previews.
//! - `Unicode`: the same with box-drawing characters.
//! - `Msvc`: one `path(line,col): error: message` line per diagnostic, for editors and build
//!   tools that scan output for that shape (`jaic -msvc_format`). Never coloured.
//!
//! Colour is independent of the layout. The process-wide choice (`set_style`) is made once
//! by each command-line tool; libraries and the language server leave it at `Style::PLAIN`.
//! A caller that renders for someone else (the browser playground, one run per request)
//! uses `with_style`, which applies to its own thread only.
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use window::Window;

use crate::diagnostics::{Code, Severity};
use crate::highlight::{self, Kind};
use crate::source::{LineIndex, SourcePath};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// How a diagnostic is laid out as text; see the module docs.
pub enum Layout {
    /// The long-standing text of each tool, used when stderr is not a terminal.
    Plain,
    Ascii,
    Unicode,
    /// One `path(line,col): error: message` line per diagnostic, never coloured.
    Msvc,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// A layout and whether to colour it.
pub struct Style {
    pub layout: Layout,
    pub color: bool,
}

impl Style {
    /// The style when no tool has chosen another: [`Layout::Plain`], uncoloured.
    pub const PLAIN: Style = Style {
        layout: Layout::Plain,
        color: false,
    };
}

/// Bits 0-1: layout; bit 2: colour.
///
/// Process-wide because diagnostics are rendered from deep inside the checker, interpreter and
/// panic hooks, where no options value reaches; a tool decides once in `main` (`set_style`), and
/// a library user that needs another style for one call uses `with_style` or `render_with`.
static STYLE: AtomicU8 = AtomicU8::new(0);

/// Set the style every later `render` (and `Diagnostic::render`) uses.
pub fn set_style(style: Style) {
    let layout = match style.layout {
        Layout::Plain => 0,
        Layout::Ascii => 1,
        Layout::Unicode => 2,
        Layout::Msvc => 3,
    };

    STYLE.store(layout | (u8::from(style.color) << 2), Ordering::Relaxed);
}

thread_local! {
    /// The style `with_style` set for this thread, over the process-wide one.
    static SCOPED: Cell<Option<Style>> = const { Cell::new(None) };
}

/// The terminal's width in columns, or 0 where diagnostics go to none.
static WIDTH: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The width `with_width` set for this thread, over the process-wide one.
    static SCOPED_WIDTH: Cell<Option<Option<usize>>> = const { Cell::new(None) };
}

/// Run `f` with source lines fitted to a terminal of `width` columns (`None`: no terminal) on
/// this thread.
pub fn with_width<T>(width: Option<usize>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Option<usize>>);

    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED_WIDTH.with(|scoped| scoped.set(self.0));
        }
    }

    let _restore = Restore(SCOPED_WIDTH.with(|scoped| scoped.replace(Some(width))));
    f()
}

fn terminal_width() -> Option<usize> {
    SCOPED_WIDTH.with(Cell::get).unwrap_or_else(|| {
        let width = WIDTH.load(Ordering::Relaxed);

        (width > 0).then_some(width)
    })
}

/// Run `f` with `style` as this thread's style, whatever the process-wide one is; other threads
/// are unaffected, so concurrent callers each get their own.
pub fn with_style<T>(style: Style, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Style>);

    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED.with(|scoped| scoped.set(self.0));
        }
    }

    let _restore = Restore(SCOPED.with(|scoped| scoped.replace(Some(style))));
    f()
}

/// The style `render` uses: this thread's `with_style`, or else the process-wide one.
pub fn style() -> Style {
    if let Some(style) = SCOPED.with(Cell::get) {
        return style;
    }

    let bits = STYLE.load(Ordering::Relaxed);

    Style {
        layout: match bits & 3 {
            1 => Layout::Ascii,
            2 => Layout::Unicode,
            3 => Layout::Msvc,
            _ => Layout::Plain,
        },
        color: bits & 4 != 0,
    }
}

/// A `--color` value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    /// The choice spelled `auto`, `always` or `never`; `None` for any other text.
    pub fn parse(value: &str) -> Option<ColorChoice> {
        match value {
            "auto" => Some(ColorChoice::Auto),
            "always" => Some(ColorChoice::Always),
            "never" => Some(ColorChoice::Never),
            _ => None,
        }
    }

    /// The last valid `--color` in a tool's arguments, read before the rest are parsed so
    /// that errors about them are styled too. `names` are the option's spellings (`--color`,
    /// and `-color` for jaic); `name value` and `name=value` both count. Arguments after a
    /// `-` or `--` belong to someone else and are not read. Invalid values are left for the
    /// tool's own parser to report.
    pub fn from_args(args: &[String], names: &[&str]) -> ColorChoice {
        let mut choice = ColorChoice::Auto;
        let mut args = args.iter().take_while(|a| *a != "-" && *a != "--");

        while let Some(arg) = args.next() {
            let value = match arg.split_once('=') {
                Some((name, value)) if names.contains(&name) => Some(value),
                None if names.contains(&arg.as_str()) => args.next().map(String::as_str),
                _ => None,
            };

            if let Some(c) = value.and_then(ColorChoice::parse) {
                choice = c;
            }
        }

        choice
    }
}

/// The style for diagnostics on stderr, from `choice` (`--color`) and the environment.
pub fn detect(choice: ColorChoice) -> Style {
    use std::io::IsTerminal;
    detect_with(
        choice,
        std::io::stderr().is_terminal(),
        jacket_config::env::lookup,
    )
}

/// Whether output to a stream is coloured: the one colour rule of every jacket tool.
///
/// `--color always|never` wins; otherwise `NO_COLOR` (any value) turns it off,
/// `CLICOLOR_FORCE` / `FORCE_COLOR` (set, not `0`) turn it on, and else it is on for a
/// `terminal` whose `TERM` is not `dumb`. On Windows, `auto` colours only consoles known to
/// understand ANSI sequences (Windows Terminal, `ConEmu`, ANSICON, a `TERM`).
///
/// ```
/// use jaic_syntax::render::{ColorChoice, color_with};
/// let env = |key: &str| (key == "FORCE_COLOR").then(|| "1".to_string());
/// assert!(color_with(ColorChoice::Auto, false, env));
/// assert!(!color_with(ColorChoice::Never, true, env));
/// ```
pub fn color_with(
    choice: ColorChoice,
    terminal: bool,
    env: impl Fn(&str) -> Option<String>,
) -> bool {
    let forced = |key: &str| env(key).is_some_and(|v| !v.is_empty() && v != "0");

    match choice {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto if env("NO_COLOR").is_some() => false,
        ColorChoice::Auto if forced("CLICOLOR_FORCE") || forced("FORCE_COLOR") => true,
        ColorChoice::Auto => terminal && !dumb_terminal(&env) && ansi_console(&env),
    }
}

/// Whether `TERM` says the terminal takes no control codes.
pub fn dumb_terminal(env: impl Fn(&str) -> Option<String>) -> bool {
    env("TERM").as_deref() == Some("dumb")
}

/// Whether the console understands ANSI sequences: always outside Windows; on Windows, the
/// consoles known to (Windows Terminal, `ConEmu`, ANSICON, any with a `TERM`).
pub fn ansi_console(env: impl Fn(&str) -> Option<String>) -> bool {
    !cfg!(windows)
        || env("WT_SESSION").is_some()
        || env("ANSICON").is_some()
        || env("ConEmuANSI").as_deref() == Some("ON")
        || env("TERM").is_some()
}

/// Choose the style of the process's diagnostics on stderr from `choice` (`--color`) and the
/// environment, and make them link file names where the terminal takes links. A command-line
/// tool calls this once at start.
pub fn init(choice: ColorChoice) -> Style {
    use std::io::IsTerminal;

    let style = detect(choice);

    set_style(style);

    if std::io::stderr().is_terminal() {
        let columns = jacket_config::env::lookup(jacket_config::env::COLUMNS.name)
            .and_then(|value| value.parse().ok())
            .filter(|columns| *columns > 0)
            .or_else(terminal::stderr_columns);

        WIDTH.store(columns.unwrap_or(0), Ordering::Relaxed);
    }

    set_hyperlinks(hyperlinks_with(
        style,
        std::io::stderr().is_terminal(),
        jacket_config::env::lookup,
    ));
    style
}

/// `detect` with the terminal test and the environment given (for tests).
///
/// - Colour: [`color_with`].
/// - Layout: `JAIC_DIAGNOSTICS=plain|ascii|unicode` wins; otherwise `Plain` when stderr is
///   not a terminal (or `TERM=dumb`), `Unicode` for a UTF-8 locale or Windows Terminal, and
///   `Ascii` for other terminals.
pub fn detect_with(
    choice: ColorChoice,
    terminal: bool,
    env: impl Fn(&str) -> Option<String>,
) -> Style {
    let color = color_with(choice, terminal, &env);
    let dumb = dumb_terminal(&env);
    let utf8 = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|key| env(key).filter(|v| !v.is_empty()))
        .is_some_and(|v| {
            let v = v.to_ascii_lowercase();
            v.contains("utf-8") || v.contains("utf8")
        });
    let layout = match env(jacket_config::env::DIAGNOSTICS.name).as_deref() {
        Some("plain") => Layout::Plain,
        Some("ascii") => Layout::Ascii,
        Some("unicode") => Layout::Unicode,
        _ if !terminal || dumb => Layout::Plain,
        _ if utf8 || env("WT_SESSION").is_some() => Layout::Unicode,
        _ => Layout::Ascii,
    };

    Style {
        layout,
        color,
    }
}

/// What kind of line a header introduces: a report's severity, or one of its child lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Error,
    Warning,
    Note,
    Help,
}

impl From<Severity> for Tone {
    fn from(severity: Severity) -> Tone {
        match severity {
            Severity::Error => Tone::Error,
            Severity::Warning => Tone::Warning,
            Severity::Note => Tone::Note,
        }
    }
}

impl Tone {
    fn as_str(self) -> &'static str {
        match self {
            Tone::Error => "error",
            Tone::Warning => "warning",
            Tone::Note => "note",
            Tone::Help => "help",
        }
    }

    fn color(self) -> &'static str {
        match self {
            Tone::Error => "1;31",
            Tone::Warning => "1;33",
            Tone::Note => "1;36",
            Tone::Help => "1;32",
        }
    }
}

/// A place in a source file, with the file's text.
#[derive(Clone, Debug)]
pub struct Label<'a> {
    pub path: &'a SourcePath,
    pub text: &'a str,
    /// Byte range in `text`.
    pub start: usize,
    pub end: usize,
    pub message: Option<String>,
    /// The line index of `text`, when the caller has one (`SourceFile::lines`). Without it
    /// the renderer builds one for each report, which is a pass over the text: a caller
    /// rendering many reports from one large file keeps its own and passes it here.
    pub lines: Option<&'a LineIndex>,
}

impl<'a> Label<'a> {
    fn index(&self) -> Cow<'a, LineIndex> {
        lines_of(self.text, self.lines)
    }
}

/// `given`, or an index built from `text`.
fn lines_of<'a>(text: &str, given: Option<&'a LineIndex>) -> Cow<'a, LineIndex> {
    given.map_or_else(|| Cow::Owned(LineIndex::new(text)), Cow::Borrowed)
}

/// A fix to show under its help line: the replaced ranges of `text` and their new text.
#[derive(Clone, Debug)]
pub struct Fix<'a> {
    pub text: &'a str,
    /// (start, end, replacement), byte ranges of `text`.
    pub edits: Vec<(usize, usize, String)>,
    /// The line index of `text`, as in [`Label::lines`].
    pub lines: Option<&'a LineIndex>,
}

#[derive(Clone, Debug)]
/// A help line with an optional fix to preview under it.
pub struct Help<'a> {
    pub message: String,
    pub fix: Option<Fix<'a>>,
}

#[derive(Clone, Debug)]
/// Everything one diagnostic shows: severity, code, message, places, notes and help. Build it
/// with [`Report::new`] and the chained methods, then call [`Report::render`].
pub struct Report<'a> {
    pub severity: Severity,
    /// `[name]` after the severity.
    pub code: Code,
    /// What `[name]` shows instead of the code's own name: the rule of a `jailint` finding.
    pub name: Option<&'static str>,
    pub message: String,
    /// Where it happened; `None` for problems without a place in a file.
    pub primary: Option<Label<'a>>,
    /// Related places. In the plain compact layout each prints as its own `note:`.
    pub secondary: Vec<Label<'a>>,
    /// `note:` text without a place.
    pub notes: Vec<String>,
    pub help: Vec<Help<'a>>,
    /// Plain layout: `jaic`'s `path:line:col: error: message` form (rather than `-->`).
    pub compact: bool,
}

impl<'a> Report<'a> {
    /// The name printed in brackets.
    fn shown_name(&self) -> &'static str {
        self.name.unwrap_or_else(|| self.code.name())
    }

    /// A report of `code` with `message` and no place, notes or help. Its severity is the code's.
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Report {
            severity: code.severity(),
            code,
            name: None,
            message: message.into(),
            primary: None,
            secondary: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
            compact: true,
        }
    }

    /// A report from plain text: the first line and any lines up to the first `help: ` or
    /// `note: ` line are the message; each `help: `/`note: ` line after that is one of those.
    pub fn from_text(code: Code, text: &str) -> Self {
        let mut report = Report::new(code, "");
        let mut message: Vec<&str> = Vec::new();

        for line in text.trim_end().lines() {
            if let Some(help) = line.strip_prefix("help: ").filter(|_| !message.is_empty()) {
                report = report.help(help);
            } else if let Some(note) = line.strip_prefix("note: ").filter(|_| !message.is_empty()) {
                report = report.note(note);
            } else if report.help.is_empty() && report.notes.is_empty() {
                message.push(line);
            } else if let Some(last) = report.help.last_mut() {
                last.message = format!("{}\n{line}", last.message);
            } else if let Some(last) = report.notes.last_mut() {
                *last = format!("{last}\n{line}");
            }
        }

        report.message = message.join("\n");
        report
    }

    #[must_use]
    /// Adds a help line with no fix.
    pub fn help(mut self, message: impl Into<String>) -> Self {
        self.help.push(Help {
            message: message.into(),
            fix: None,
        });
        self
    }

    #[must_use]
    /// Adds a note with no place.
    pub fn note(mut self, message: impl Into<String>) -> Self {
        self.notes.push(message.into());
        self
    }

    /// An explicitly labelled secondary location uses the shared snippet in plain output too.
    /// Located notes retain the historical compact rendering unless a caller asks for labels.
    #[must_use]
    pub fn with_secondary_label(mut self, label: Label<'a>) -> Self {
        self.secondary.push(label);
        self.compact = false;
        self
    }

    /// The report in the current style (`style`).
    pub fn render(&self) -> String {
        self.render_with(style())
    }

    /// The report as text in `style`, whatever [`style`] says.
    pub fn render_with(&self, style: Style) -> String {
        let mut r = Renderer {
            paint: Paint(style.color && style.layout != Layout::Msvc),
            glyphs: if style.layout == Layout::Unicode {
                &UNICODE
            } else {
                &ASCII
            },
            plain: style.layout == Layout::Plain,
            severity_color: Tone::from(self.severity).color(),
            out: String::new(),
        };

        if style.layout == Layout::Msvc {
            r.msvc(self);
        } else if r.plain && self.compact {
            r.compact(self);
        } else {
            r.block(self);
        }

        r.out
    }
}

/// Longest stretch of changed code shown under a help.
const MAX_FIX_LINES: usize = 8;

/// Lines shown around each label outside the plain layout.
const CONTEXT_LINES: usize = 1;

/// Lines of a long multi-line label shown at its start and end.
const SPAN_EDGE_LINES: usize = 2;

/// Spaces a tab stands for outside the plain layout.
const TAB_WIDTH: usize = 4;

struct Glyphs {
    /// Top of a snippet, before `path:line:col`.
    open: &'static str,
    close: &'static str,
    /// The gutter beside source lines, and beside annotations.
    bar: &'static str,
    note_bar: &'static str,
    gap: &'static str,
    primary: char,
    secondary: char,
    /// A multi-line label's connector: first line, lines after, the closing annotation.
    span_start: &'static str,
    span_mid: &'static str,
    span_end: &'static str,
    span_line: char,
    ellipsis: &'static str,
}

const ASCII: Glyphs = Glyphs {
    open: "-->",
    close: "",
    bar: "|",
    note_bar: "|",
    gap: "...",
    primary: '^',
    secondary: '-',
    span_start: "/",
    span_mid: "|",
    span_end: "\\",
    span_line: '_',
    ellipsis: "...",
};

const UNICODE: Glyphs = Glyphs {
    open: "╭─[",
    close: "╰─",
    bar: "│",
    note_bar: "·",
    gap: "┆",
    primary: '━',
    secondary: '─',
    span_start: "╭",
    span_mid: "│",
    span_end: "╰",
    span_line: '─',
    ellipsis: "…",
};

#[derive(Clone, Copy)]
struct Paint(bool);

impl Paint {
    fn on(self, code: &str, text: &str) -> String {
        if self.0 && !text.is_empty() {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

impl Paint {
    /// `code` (a line of Jai source) with its tokens coloured. The colours are plain ANSI
    /// foregrounds that leave the severity and label colours, drawn on other lines, readable.
    fn code(self, code: &str) -> String {
        self.code_in(code, || 0)
    }

    /// `code`, a line that starts inside as many open block comments as `depth` says. Plain text
    /// does not ask: counting them reads the file up to the line.
    fn code_in(self, code: &str, depth: impl FnOnce() -> usize) -> String {
        if !self.0 {
            return code.to_string();
        }

        let depth = depth();

        let mut out = String::with_capacity(code.len() * 2);

        for (a, b, kind) in highlight::pieces_in_comment(code, depth) {
            let color = match kind {
                Kind::Keyword | Kind::Directive => "35",
                Kind::Type => "36",
                Kind::Str => "32",
                Kind::Number | Kind::Note => "33",
                Kind::Comment => "90",
                Kind::Word | Kind::Other => "",
            };

            out.push_str(&if color.is_empty() {
                code[a..b].to_string()
            } else {
                self.on(color, &code[a..b])
            });
        }

        out
    }
}

const GUTTER: &str = "34";
const SECONDARY: &str = "1;34";

struct Renderer {
    paint: Paint,
    glyphs: &'static Glyphs,
    plain: bool,
    /// The colour of the report's severity, for its primary label.
    severity_color: &'static str,
    out: String,
}

/// The number of lines `text` shows: a final newline does not start another.
fn line_count(text: &str, lines: &LineIndex) -> usize {
    lines.line_count() - usize::from(text.ends_with('\n'))
}

impl Renderer {
    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn header(&mut self, severity: Tone, code: Option<&str>, message: &str) -> String {
        let head = match code {
            Some(code) => format!("{}[{code}]", severity.as_str()),
            None => severity.as_str().to_string(),
        };

        format!(
            "{}{}",
            self.paint.on(severity.color(), &head),
            self.paint.on("1", &format!(": {message}"))
        )
    }

    /// `jaic`'s plain form: each located item as `path:line:col: kind: message`, its line
    /// indented by four, and carets under the range on that line.
    fn compact(&mut self, report: &Report) {
        let items = std::iter::once((
            Tone::from(report.severity),
            &report.message,
            report.primary.as_ref(),
        ))
        .chain(report.secondary.iter().map(|l| {
            (
                Tone::Note,
                l.message.as_ref().unwrap_or(&report.message),
                Some(l),
            )
        }));

        for (n, (severity, message, label)) in items.into_iter().enumerate() {
            let code = (n == 0).then(|| report.shown_name());
            let Some(label) = label else {
                let head = self.header(severity, code, message);

                self.line(&head);

                continue;
            };
            let lines = label.index();
            let (line, col) = lines.line_col(label.text, label.start);
            let head = self.header(severity, code, message);
            let location = format!("{}:{line}:{col}: ", shown(label.path));

            self.line(&format!("{location}{head}"));
            // A label past the end of its text (a stale span) still renders, with an empty line.
            let (start, end) = lines.line_range(line - 1).unwrap_or((0, 0));
            let source = &label.text[start..end];
            let first = label.start.clamp(start, end);
            let width = label.text[first..label.end.clamp(first, end)]
                .chars()
                .count();
            let width = width.clamp(1, (source.chars().count() + 1).saturating_sub(col).max(1));
            // A note points at a declaration: show the line from there.
            let window = Window::new(
                source,
                (col - 1, col - 1 + width),
                severity == Tone::Note,
                window::budget(terminal_width(), 4, true),
                ASCII.ellipsis,
            );
            let (from, to) = window.mark(col - 1, col - 1 + width);

            self.line(&format!("    {}", window.text));
            let pad: String = window
                .text
                .chars()
                .take(from)
                .map(|c| {
                    if c == '\t' {
                        '\t'
                    } else {
                        ' '
                    }
                })
                .collect();
            let carets = self.paint.on(severity.color(), &"^".repeat(to - from));

            self.line(&format!("    {pad}{carets}"));
        }

        for note in &report.notes {
            let head = self.header(Tone::Note, None, note);

            self.line(&head);
        }

        for help in &report.help {
            let head = self.header(Tone::Help, None, &help.message);

            self.line(&head);
        }
    }

    /// The `-msvc_format` form: `path(line,col): severity: message` for each located item, notes
    /// and help at the primary place (or bare when the report has none).
    fn msvc(&mut self, report: &Report) {
        let place = |label: Option<&Label>| {
            label.map_or(String::new(), |l| {
                let (line, col) = l.index().line_col(l.text, l.start);
                format!("{}({line},{col}): ", crate::display_path(&l.path.to_path()))
            })
        };
        let flat = |text: &str| text.replace('\n', " ");
        let head = format!("{}[{}]", report.severity.as_str(), report.shown_name());
        let at = place(report.primary.as_ref());

        self.line(&format!("{at}{head}: {}", flat(&report.message)));

        for label in &report.secondary {
            let message = label.message.as_ref().unwrap_or(&report.message);

            self.line(&format!("{}note: {}", place(Some(label)), flat(message)));
        }

        for note in &report.notes {
            self.line(&format!("{at}note: {}", flat(note)));
        }

        for help in &report.help {
            self.line(&format!("{at}note: help: {}", flat(&help.message)));
        }
    }

    /// The block form: header, `-->` line, numbered source lines with labels, then notes and
    /// help.
    fn block(&mut self, report: &Report) {
        let head = self.header(
            report.severity.into(),
            Some(report.shown_name()),
            &report.message,
        );

        self.line(&head);
        let mut labels: Vec<(&Label, bool)> = report.primary.iter().map(|l| (l, true)).collect();

        labels.extend(report.secondary.iter().map(|l| (l, false)));
        let width = self.gutter_width(&labels);
        // One section per file, the primary label's first.
        let mut files: Vec<&SourcePath> = Vec::new();

        for (label, _) in &labels {
            if !files.contains(&label.path) {
                files.push(label.path);
            }
        }

        let g = self.glyphs;
        let blank = " ".repeat(width);
        let bar = self.paint.on(GUTTER, g.bar);

        for (i, path) in files.iter().enumerate() {
            let in_file: Vec<(&Label, bool)> = labels
                .iter()
                .copied()
                .filter(|(l, _)| l.path == *path)
                .collect();
            // The primary label's place heads its file; any other file is headed by its
            // topmost label, since the snippet lists the lines in source order.
            let (first, _) = in_file
                .iter()
                .copied()
                .find(|(_, primary)| *primary)
                .or_else(|| in_file.iter().copied().min_by_key(|(l, _)| l.start))
                .unwrap_or(in_file[0]);
            let (line, col) = first.index().line_col(first.text, first.start);
            let path = shown(path);

            if self.plain || g.close.is_empty() {
                let arrow = if i == 0 {
                    g.open
                } else {
                    ":::"
                };

                self.line(&format!(
                    "{blank}{} {path}:{line}:{col}",
                    self.paint.on(GUTTER, arrow)
                ));
                self.line(&format!("{blank} {bar}"));
            } else {
                let open = self.paint.on(GUTTER, g.open);

                self.line(&format!(
                    "{blank} {open}{path}:{line}:{col}{}",
                    self.paint.on(GUTTER, "]")
                ));
            }

            self.snippet(&in_file, width);

            if self.plain || g.close.is_empty() {
                self.line(&format!("{blank} {bar}"));
            } else {
                self.line(&format!("{blank} {}", self.paint.on(GUTTER, g.close)));
            }
        }

        let note_head = |r: &Renderer, severity: Tone, text: &str| {
            let indent = if labels.is_empty() {
                String::new()
            } else {
                format!("{blank} {} ", r.paint.on(GUTTER, "="))
            };
            let continuation = " ".repeat(indent_width(&indent, r.paint.0));
            let mut lines = text.lines();
            let mut out = format!(
                "{indent}{}: {}",
                r.paint.on("1", severity.as_str()),
                lines.next().unwrap_or("")
            );

            for rest in lines {
                out.push('\n');
                out.push_str(&continuation);
                out.push_str(rest);
            }

            out
        };

        for help in &report.help {
            match &help.fix {
                Some(fix) if !fix.edits.is_empty() && !labels.is_empty() => {
                    self.line(&format!(
                        "{}: {}",
                        self.paint.on(Tone::Help.color(), "help"),
                        help.message
                    ));
                    self.line(&format!("{blank} {bar}"));

                    for (n, mark, code) in
                        changed_lines(fix.text, &lines_of(fix.text, fix.lines), &fix.edits)
                    {
                        let paint = match mark {
                            '-' => "31",
                            '+' => "32",
                            _ => GUTTER,
                        };
                        let code = if self.plain {
                            code
                        } else {
                            expand_tabs(&code)
                        };

                        self.line(&format!(
                            "{} {} {}",
                            self.paint.on(GUTTER, &format!("{n:>width$}")),
                            self.paint.on(paint, &mark.to_string()),
                            self.paint.code(&code)
                        ));
                    }

                    self.line(&format!("{blank} {bar}"));
                }
                _ => {
                    let text = note_head(self, Tone::Help, &help.message);

                    self.line(&text);
                }
            }
        }

        for note in &report.notes {
            let text = note_head(self, Tone::Note, note);

            self.line(&text);
        }
    }

    fn gutter_width(&self, labels: &[(&Label, bool)]) -> usize {
        // The plain layout counts no context lines, as jailint has always laid it out.
        let context = if self.plain {
            0
        } else {
            CONTEXT_LINES
        };

        labels
            .iter()
            .map(|(l, _)| {
                let lines = l.index();
                let (line, _) = lines.line_col(l.text, l.start);
                let (end, _) = lines.line_col(l.text, l.end.max(l.start));

                end.max(line + MAX_FIX_LINES) + context
            })
            .max()
            .unwrap_or(1)
            .to_string()
            .len()
    }

    /// The numbered lines of one file with its labels.
    fn snippet(&mut self, labels: &[(&Label, bool)], width: usize) {
        let g = self.glyphs;
        let text = labels[0].0.text;
        let lines = labels[0].0.index();
        let total = line_count(text, &lines);
        let context = if self.plain {
            0
        } else {
            CONTEXT_LINES
        };
        // The one label drawn across lines (outside the plain layout, which shows a
        // label's first line only).
        let spans: Vec<(usize, usize, usize, usize)> = labels
            .iter()
            .map(|(l, _)| {
                let (a, ac) = lines.line_col(text, l.start);
                let (b, bc) =
                    lines.line_col(text, l.end.max(l.start + 1).saturating_sub(1).max(l.start));

                (a, ac, b, bc)
            })
            .collect();
        let multi = if self.plain {
            None
        } else {
            spans.iter().position(|s| s.2 > s.0)
        };
        // The lines to show: around each label; a long multi-line label shows its edges.
        let mut shown: Vec<usize> = Vec::new();

        for (i, s) in spans.iter().enumerate() {
            let end = if Some(i) == multi {
                s.2
            } else {
                s.0
            };
            let mut add = |from: usize, to: usize| {
                for n in from.max(1)..=to.min(total) {
                    shown.push(n);
                }
            };

            if end - s.0 > 2 * SPAN_EDGE_LINES + 1 {
                add(s.0.saturating_sub(context), s.0 + SPAN_EDGE_LINES - 1);
                add(end + 1 - SPAN_EDGE_LINES, end + context);
            } else {
                add(s.0.saturating_sub(context), end + context);
            }
        }

        shown.sort_unstable();
        shown.dedup();
        let bar = self.paint.on(GUTTER, g.bar);
        let note_bar = self.paint.on(GUTTER, g.note_bar);
        let blank = " ".repeat(width);
        let connector_width = if multi.is_some() {
            2
        } else {
            0
        };
        let mut previous = 0;

        for &n in &shown {
            if previous != 0 && n > previous + 1 {
                self.line(&format!(
                    "{} {}",
                    " ".repeat(width),
                    self.paint.on(GUTTER, g.gap)
                ));
            }

            previous = n;
            let (start, end) = lines
                .line_range(n.max(1) - 1)
                .unwrap_or((text.len(), text.len()));
            let source = &text[start..end];
            // Labels on this line: (first column, last column + 1, label, primary), columns
            // in characters of the shown text.
            let mut marks: Vec<(usize, usize, &Label, bool)> = Vec::new();

            for (i, (label, primary)) in labels.iter().enumerate() {
                let s = spans[i];

                if Some(i) == multi || s.0 != n {
                    continue;
                }

                let from = label.start.clamp(start, end);
                let to = label.end.clamp(from, end);
                let a = display_width(&text[start..from], self.plain);
                let b = a + display_width(&text[from..to], self.plain).max(1);

                marks.push((a, b, label, *primary));
            }

            // The span the window shows: the marks, or where a multi-line label ends.
            let span = marks
                .iter()
                .map(|m| (m.0, m.1))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                .or_else(|| {
                    let m = multi.filter(|&m| spans[m].2 == n)?;
                    let to = labels[m].0.end.clamp(start, end);
                    let column = display_width(&text[start..to], self.plain);

                    Some((column.saturating_sub(1), column))
                })
                .unwrap_or((0, 0));
            let whole = if self.plain {
                source.trim_end().to_string()
            } else {
                expand_tabs(source.trim_end())
            };
            let window = Window::new(
                &whole,
                span,
                !marks.is_empty() && marks.iter().all(|m| !m.3),
                window::budget(terminal_width(), width + 3 + connector_width, self.plain),
                g.ellipsis,
            );
            let connector = match multi.map(|m| spans[m]) {
                Some(s) if n == s.0 => format!("{} ", self.paint.on(SECONDARY, g.span_start)),
                Some(s) if n > s.0 && n <= s.2 => {
                    format!("{} ", self.paint.on(SECONDARY, g.span_mid))
                }
                Some(_) => "  ".to_string(),
                None => String::new(),
            };
            let number = self.paint.on(GUTTER, &format!("{n:>width$}"));
            let line = format!(
                "{number} {bar} {connector}{}",
                self.paint
                    .code_in(&window.text, || highlight::open_comment_depth(text, start))
            );

            self.line(line.trim_end());
            // Primary label first, then the others left to right.
            marks.sort_by_key(|m| (!m.3, m.0));

            for (a, b, label, primary) in marks {
                let (a, b) = window.mark(a, b);
                let pad: String = if self.plain {
                    window
                        .text
                        .chars()
                        .take(a)
                        .map(|c| {
                            if c == '\t' {
                                '\t'
                            } else {
                                ' '
                            }
                        })
                        .collect()
                } else {
                    " ".repeat(a)
                };
                let (mark, color) = if primary {
                    (
                        if self.plain {
                            '^'
                        } else {
                            g.primary
                        },
                        self.severity_color,
                    )
                } else {
                    (
                        if self.plain {
                            '-'
                        } else {
                            g.secondary
                        },
                        SECONDARY,
                    )
                };
                let mut underline = self.paint.on(color, &mark.to_string().repeat(b - a));

                if let Some(message) = &label.message {
                    underline.push(' ');
                    underline.push_str(&self.paint.on(color, message));
                }

                let side = if self.plain {
                    &bar
                } else {
                    &note_bar
                };
                let lead = if connector_width > 0 {
                    match multi.map(|m| spans[m]) {
                        Some(s) if n >= s.0 && n < s.2 => {
                            format!("{} ", self.paint.on(SECONDARY, g.span_mid))
                        }
                        _ => "  ".to_string(),
                    }
                } else {
                    String::new()
                };

                self.line(&format!("{blank} {side} {lead}{pad}{underline}"));
            }

            // After a multi-line label's last line: close it, under its end.
            if let Some(m) = multi
                && spans[m].2 == n
            {
                let (label, primary) = labels[m];
                let column =
                    display_width(&text[start..label.end.clamp(start, end).max(start)], false);
                let last = window.mark(column.saturating_sub(1), column.max(1)).1;
                let color = if primary {
                    self.severity_color
                } else {
                    SECONDARY
                };
                let mut close =
                    format!("{}{}", g.span_end, g.span_line.to_string().repeat(last + 1));

                if let Some(message) = &label.message {
                    close.push(' ');
                    close.push_str(message);
                }

                self.line(&format!(
                    "{blank} {note_bar} {}",
                    self.paint.on(color, &close)
                ));
            }
        }
    }
}

/// Characters `text` takes on screen (tabs as `TAB_WIDTH` spaces unless `plain`).
fn display_width(text: &str, plain: bool) -> usize {
    if plain {
        text.chars().count()
    } else {
        text.chars()
            .map(|c| {
                if c == '\t' {
                    TAB_WIDTH
                } else {
                    1
                }
            })
            .sum()
    }
}

fn expand_tabs(text: &str) -> String {
    text.replace('\t', &" ".repeat(TAB_WIDTH))
}

/// Visible width of `text` (ANSI colour sequences take none).
fn indent_width(text: &str, colored: bool) -> usize {
    if !colored {
        return text.chars().count();
    }

    let mut width = 0;
    let mut chars = text.chars();

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            width += 1;
        }
    }

    width
}

/// The code a fix changes, as (line number, mark, text). When the fix keeps the number of
/// lines in a changed hunk, those lines as fixed (`~`); otherwise the removed lines (`-`)
/// then the added lines (`+`). Unchanged lines are omitted. At most `MAX_FIX_LINES` of each.
/// `lines` indexes `text`.
pub fn changed_lines(
    text: &str,
    lines: &LineIndex,
    edits: &[(usize, usize, String)],
) -> Vec<(String, char, String)> {
    // Only the lines the edits touch: copying and splitting the whole file for every fix made
    // rendering a linter's thousands of fixes quadratic.
    let first = edits.iter().map(|e| e.0).min().unwrap_or(0).min(text.len());
    let last = edits
        .iter()
        .map(|e| e.1)
        .max()
        .unwrap_or(0)
        .clamp(first, text.len());
    let start = lines.line_start(first);
    let end = lines.line_end(last).max(last);
    let base = lines.line_of(start);
    let window: Vec<_> = edits
        .iter()
        .map(|(a, b, new)| (a - start, b - start, new.clone()))
        .collect();
    let mut out = changed_lines_in(&text[start..end], &window);

    for (line, ..) in &mut out {
        if let Ok(n) = line.parse::<usize>() {
            *line = (n + base).to_string();
        }
    }

    out
}

fn changed_lines_in(text: &str, edits: &[(usize, usize, String)]) -> Vec<(String, char, String)> {
    let mut edits = edits.to_vec();

    edits.sort_by_key(|e| e.0);
    let mut fixed = text.to_string();

    for (start, end, new) in edits.iter().rev() {
        fixed.replace_range(*start..*end, new);
    }

    // Compare line contents, not their terminators: a deletion can leave an unchanged
    // boundary line at the end of this window, without its original newline.
    let old: Vec<&str> = text.lines().collect();
    let new: Vec<&str> = fixed.lines().collect();
    let mut out = Vec::new();
    let mut removed = 0;
    let mut added = 0;
    let hunks = if old.len() == new.len() {
        // Equal-length fixes use replacement lines; line moves within a branch swap
        // would otherwise turn a compact preview into interleaved additions/deletions.
        vec![similar::DiffOp::Replace {
            old_index: 0,
            old_len: old.len(),
            new_index: 0,
            new_len: new.len(),
        }]
    } else {
        similar::capture_diff_slices(similar::Algorithm::Myers, &old, &new)
    };

    for op in hunks {
        if op.tag() == similar::DiffTag::Equal {
            continue;
        }

        let old_range = op.old_range();
        let new_range = op.new_range();
        // Keep the compact replacement form for a hunk with the same line count.
        let replacement = old_range.len() == new_range.len();
        let old_start = old_range.start;
        let new_start = new_range.start;

        if !replacement {
            for n in old_range {
                if removed < MAX_FIX_LINES {
                    out.push(((n + 1).to_string(), '-', old[n].trim_end().to_string()));
                } else if removed == MAX_FIX_LINES {
                    out.push(("...".into(), '-', String::new()));
                }

                removed += 1;
            }
        }

        for n in new_range {
            if replacement && old[old_start + n - new_start] == new[n] {
                continue;
            }

            let mark = if replacement {
                '~'
            } else {
                '+'
            };

            if added < MAX_FIX_LINES {
                out.push(((n + 1).to_string(), mark, new[n].trim_end().to_string()));
            } else if added == MAX_FIX_LINES {
                out.push(("...".into(), mark, String::new()));
            }

            added += 1;
        }
    }

    // Line-ending-only edits still need a preview (for example, adding the final newline).
    // They have no changed line contents, so show just their touched lines as replacements.
    if out.is_empty() && text != fixed {
        let index = LineIndex::new(text);
        let mut touched = Vec::new();

        for (start, end, _) in &edits {
            touched
                .extend(index.line_of(*start)..=index.line_of(end.saturating_sub(1).max(*start)));
        }

        touched.sort_unstable();
        touched.dedup();

        for n in touched.into_iter().take(MAX_FIX_LINES) {
            if let Some(line) = old.get(n) {
                out.push(((n + 1).to_string(), '~', line.trim_end().to_string()));
            }
        }
    }

    out
}

/// A file name as the user sees it: relative to where the command started
/// (`crate::set_display_base`), when that is near; a link to the file where the terminal
/// takes them ([`set_hyperlinks`]); the MSVC form never links.
fn shown(path: &SourcePath) -> String {
    let file = path.to_path();
    let text = crate::display_path(&file);

    if links::on() {
        return hyperlink(&file_url(&file), &text);
    }

    text
}

pub use links::{file_url, hyperlink, hyperlinks_with, set_hyperlinks, with_hyperlinks};

mod links;
mod terminal;
mod window;

#[cfg(test)]
mod tests;
