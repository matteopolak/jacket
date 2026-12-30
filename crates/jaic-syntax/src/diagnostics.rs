//! The diagnostic every part of the toolchain shares: what the compiler, the linter, the language
//! server and the playground report. One [`Diagnostic`] holds a [`Code`] (what kind of problem),
//! a severity, a primary span with its message, and the notes, help and suggestions that go with
//! it. Renderers turn it into terminal text (`render`), LSP diagnostics, or the playground's JSON.
//!
//! Every message `jaic`, `jailint` and `jailsp` show: compile errors, warnings, lints, runtime check failures and command-line mistakes. This module is the style guide and the map of how they are produced.
//!
//! ```text
//! bounds.jai:4:5: error[runtime-error]: runtime error: array bounds check failed: index 3 is outside an array of 3 elements
//! note: call stack (innermost first):
//!     `get` at bounds.jai:4
//!     `main` at bounds.jai:9
//! help: valid indices are 0 up to the array's count minus one; check the index or the array's length first
//! ```
//! ## Style guide
//!
//! Say what is wrong in the user's terms, point at the user's own code (the wrong argument, not the whole call), and add a `help:` with a concrete fix, or a `note:` with the why.
//!
//! - Layout: `error[code]:` / `warning[code]:`, location, snippet, `note:`, `help:`. Only the headline carries the code.
//! - Start in lowercase, no trailing period. Extra sentences go in separate `note:`/`help:` lines.
//! - Quote names, types and code with backticks: ``unknown identifier `countr` ``.
//! - A help that is a code change is a `Suggestion` (`with_suggestion`, `with_replacement`); advice is `with_help`.
//! - Prefer things the user can type (`-import_dir ../libs`, `#import "Basic";`). Keep internal names out (`__` procedures, `name#N` suffixes).
//!
//! ## Diagnostic types and codes
//!
//! - One type, `Diagnostic` (`jaic-syntax`), serves every tool: a `code`, severity, span, message, label, notes, help lines and suggestions. Severity comes from the code.
//! - Every code is defined once in `crates/jaic-syntax/src/diagnostics/catalog.rs` with a summary, an optional `explain` and `example`. `Code::TypeMismatch` in Rust is `error[type-mismatch]` for users, `-A`/`-W`/`-D` and `jacket explain`.
//! - Lint rules are in the registry (`jaic::lints`; see jailint); the compiler warnings that are rules, `deprecated_use` and `unreachable_statements`, are named in `snake_case` and keep their old `kebab-case` names as `former`. Rejected constructs have fixed names.
//! - `-A <code>` hides a warning, `-W` warns (default), `-D` makes it an error; `-D warnings` works on the group of warnings; the last flag wins. A flag can name any rule in the registry, a category or `compiler`. `jaic` reads `[lint]` levels (`[lint.rules]`, `[[lint.overrides]]`) from the `jacket.toml` nearest the main file under the flags, and `// jailint: allow(...)` comments silence a warning like a lint finding.
//! - `jacket explain <code>` prints a code's text; with no argument it lists all codes.
//! - A `Suggestion` is one fix as edits, read by the CLI, quick fixes and the playground alike. Fix previews compare the edited line contents: unchanged lines are omitted, equal-length replacement hunks show `~`, removed lines show `-`, and added lines show `+`. A branch removal that starts after the preceding statement therefore shows only the removed branch. Line-ending-only edits keep a `~` preview of the touched lines.
//! - Secondary labels (`with_secondary_label(span, text)`) mark other places that explain the error, such as where a pointer was taken. They render as `---` underlines in the same snippet as the primary span, even in `plain`; editors show them as related information. Notes stay `note:` lines.
//! - Suggestions and secondary labels share one optional box (`Diagnostic::details`), so a parser `Result<_, Diagnostic>` stays small. Read them with `suggestions()` / `secondary_labels()`; `clear_suggestions()` drops fixes and keeps labels.
//! - Rendering (`render.rs`, one renderer for all tools): `plain` when not a terminal (stable; tests match it), `ascii`, `unicode`, and `msvc` for `-msvc_format`. `jailsp` and the playground always use plain.
//! - File names in messages go through `jaic_syntax::display_path`: relative to the directory the tool started in (`set_display_base`) when the file is inside it, else `<stdlib>/Basic/arrays.jai` for a file of the active standard library (`set_display_stdlib`, called by `jaic`, `jailint` and `jailsp` with the root they resolve), else `<folder>/Json/module.jai` for a file of another module search folder (`set_display_modules`, called by `jaic`), else relative when up to two levels above the directory, else the absolute path. A standard library under the working directory therefore shows relative. The renderer wraps each file name in an OSC 8 link to the absolute `file://` path when `render::init` found a terminal with colour in a block or compact layout (`hyperlinks_with`); the MSVC layout, pipes and `NO_COLOR` get the bare name. A report section for a file other than the primary one is headed by that file's topmost label, since its lines print in source order. The JSON and LSP file fields keep full paths.
//! - Warnings print before any error and do not change the exit status unless denied. Format strings are checked against argument counts for print-like procedures.
//! - Runtime failures: the interpreter returns a `Trap` with the unwound frames, and `trap_diagnostic` makes the innermost user frame the location. Wording lives in `ir::check_message`, keyed by `ir::CheckReason`, and executables print the same text.
//! - A fault inside foreign code run by `-interp` or `#run` is caught by a signal handler (`interp/crash.rs`) that prints the call and exits 121. Wild-pointer loads in compile-time code are caught by `interp/guard.rs` (macOS arm64, Linux x86-64/arm64).
//! - An error found while expanding an `#expand` macro is reported at the macro call, with a note "in the expansion of `name`" at the place in the macro body (`at_macro_call` in `sema/calls/macro_expand.rs`). Nested expansions end at the outermost call. Errors in the arguments keep their own place. A macro that returns from its caller (`` `return ``) into a procedure that needs a value gets a `help:` saying so.
//! - Code lexed or parsed from a substring (string interpolation) remaps spans afterwards; remap secondary labels too (`map_secondary_spans`).
//! - Command-line mistakes are diagnostics with the codes `cli-usage` and `cli-failure`, with closest-match suggestions.
//! - A call that no overload takes ends its message with the count (`no overload of `f` matches these arguments among 5 overloads`, `no `operator ==` for `Foo` and `u8` among 14 overloads`) and notes at most three candidates, each with why it nearly matched: a pointer level apart (`*T` given, `T` wanted, or the reverse), a number type, an `#as` base that would match, one argument more or fewer, a named argument the overload lacks or needs, or a literal member that does not fit. Candidates that miss by more get no note. Procedure calls, operators and `for_expansion` share one ranking (`sema/calls/near_miss.rs`). A single procedure keeps its `in call to` message.
//! - A type mismatch that names two types printing the same (two copies of a module each declare `Vec2`) gets a note at each declaration, so its file and line print like any location: call arguments, assignments, initializers, returns, struct fields and array elements (`type mismatch`), operands, casts and conversions. Any diagnostic that names two types calls `with_declaration_notes` (`sema/calls/cost.rs`) with a role for each. It looks through pointers and arrays and covers structs, enums and distinct types.
//! - `Types::name` shortens long string arguments of polymorphic structs; `Types::full_name` keeps them.
//!
//! ### Build warnings
//!
//! Warnings about the build as a whole have no source location. They take `-A`, `-W` and `-D` like the rest.
//!
//! | Code | When |
//! | --- | --- |
//! | `unapplied-build-profile` | a build profile changed a setting, workspaces wrote output, and none of them received the profile through `apply_build_profile` |
//!
//! ### Exit status
//!
//! `jaic`: 0 success (`-interp`: the program's own status), 1 compile, runtime, build or link error, 2 command-line mistake, 3 a build found no `main`, 4 a native build with a `jaic` that has no native backend, 120 memory limit (`JAIC_MEMORY_LIMIT`), 121 native crash under the interpreter, 101 internal error. `jailint`: 1 for a `deny` finding, 2 for a command-line or `jacket.toml` mistake.
//!
//! ## Adding and changing diagnostics
//!
//! - New diagnostic: add a variant in the right catalog area (name the problem, not the message), build it at the narrowest span the user wrote, add help or notes. A test must name the code.
//! - Code never matches message text: sema and editors react to `Diagnostic::code` and `data` (`Data::Scope`, `Data::Module`, `Data::Operator`, `Data::Local`). Rewording is free, but update tests that match text (`tests/corpus/manifest.json`, `parser/tests.rs`, CLI and language-server tests).
//! - Renaming or removing a code deletes the old name everywhere; `-A`/`-D` report it as an unknown code.
//! - New runtime check: an `ir::CheckReason` variant with wording in `ir::check_message`, raised with `Interp::check_trap`. Helps key off `Trap::kind`.
//! - Lint findings carry labels as `Finding::secondary`; `jailint` maps spans in generated `#insert` code back to the insert site and shares the file text (`SecondaryLabel`).
//! - When removing a statement, include its indentation and line ending only if that line contains no other code or comments. For example, removing standalone `x = x;` removes the line; removing `x = x; // keep` preserves the comment. Keep CRLF line endings intact.
//! - The plain layout must stay byte-for-byte stable (`tests/lint/*/bad.snap`). Tools call `render::set_style(detect(choice))` once.
//!
//! ## Colour and layout
//!
//! - `--color auto|always|never`; `NO_COLOR`; `CLICOLOR_FORCE`/`FORCE_COLOR`; `TERM=dumb` (plain, no colour).
//! - With colour on, the Jai code under an error, warning, note or help is coloured by token: keywords and directives magenta, types cyan, strings green, numbers and `@notes` yellow, comments grey. Names stay uncoloured. Each line is read on its own, so a block comment that began on an earlier line is not known to a later one. `jaic_syntax::highlight` splits the code.
//! - `JAIC_DIAGNOSTICS=plain|ascii|unicode` forces a layout; a UTF-8 locale or `WT_SESSION` picks `unicode` on a terminal.
//!
//! ## Related code
//!
//! `similar` (line-sequence comparison), `diagnostics/catalog.rs`, `render.rs`, `suggest.rs`, `crates/jaic/src/sema/suggestions.rs`, `crates/jaic/src/sema/trap_report.rs`, `interp::Trap`, `stdlib/Runtime_Support/module.jai`.
use std::fmt;

use crate::source::{Applicability, SourceMap, Span, Suggestion, Suggestions};

mod catalog;
mod levels;
pub use catalog::Code;
pub use levels::{Level, Levels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// How serious a diagnostic is when it is reported.
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    /// The word a renderer prints: `error`, `warning` or `note`.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

/// What a diagnostic carries for the code that handles it, beyond its message: the editor's quick
/// fixes read it. Which variant a code uses is documented where the diagnostic is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Data {
    #[default]
    None,
    /// An unknown name: the index of the sema scope the lookup started from, for the "did you
    /// mean" help worked out when the error is rendered.
    Scope(u32),
    /// `Module.name` with no such export: the index of the sema module, for the help worked out
    /// when the error is rendered (the modules that declare the name).
    Module(u32),
    /// An operator that nothing in reach declares for its operands: the index of what sema noted
    /// about it, for the help worked out when the error is rendered (the modules that declare it).
    Operator(u32),
    /// A local variable in a compile-time expression: the index of its sema entity, for the help
    /// worked out when the error is rendered (a struct declared without the word `struct`).
    Local(u32),
    /// A call-mismatch about one argument: which way it failed, so overload ranking and the notes
    /// added for it do not read the message.
    Argument(ArgumentFault),
    /// "expected X, found Y" where Y is this punctuation.
    FoundPunct(crate::lexer::P),
    /// A type mismatch or a loop over a value where one side is `bool`.
    Bool(BoolRole),
}

/// Which side of a mismatch is `bool`. See [`Data::Bool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolRole {
    /// A `bool` was given where something else is wanted, or iterated over.
    Given,
    /// Something else was given where a `bool` is wanted.
    Wanted,
}

impl BoolRole {
    /// The role `bool` plays between the type of a value and the type wanted for it, when it
    /// plays one: `given` and `wanted` say whether each is `bool`.
    pub fn of(given: bool, wanted: bool) -> Option<BoolRole> {
        match (given, wanted) {
            (true, false) => Some(BoolRole::Given),
            (false, true) => Some(BoolRole::Wanted),
            _ => None,
        }
    }
}

/// How an argument failed to fit its parameter. See [`Data::Argument`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentFault {
    /// The argument's type does not convert to the parameter's type.
    TypeMismatch,
    /// An argument with no type of its own (`.{...}`, `.[...]`, `.NAME`) that the parameter's type
    /// cannot take, with no reason beyond that.
    CannotInfer,
    /// As [`ArgumentFault::CannotInfer`], and the message goes on to say why.
    CannotInferBecause,
    /// An array argument whose kind (fixed, resizable or view) the parameter's array pattern does
    /// not take.
    ArrayKind,
    /// Two arguments bound the polymorphic variable `$name` to different values.
    Conflict(crate::intern::Sym),
}

/// Optional diagnostic details share one allocation to keep parser errors small.
#[derive(Clone, Debug, Default)]
pub struct DiagnosticDetails {
    suggestions: Suggestions,
    secondary: Vec<(Span, String)>,
}

#[derive(Clone, Debug)]
/// One problem the toolchain reports: its code, severity, place and message, with the notes, help
/// and fixes that go with it. Built by [`Diagnostic::new`] and the `with_*` methods.
pub struct Diagnostic {
    /// What kind of problem it is.
    pub code: Code,
    pub severity: Severity,
    pub span: Span,
    pub message: String,
    /// Code-specific detail for editor quick fixes.
    pub data: Data,
    /// Text under the primary span's carets in snippet layouts. Boxed, as `fixes`
    /// is, to keep `Result<_, Diagnostic>` small.
    pub label: Option<Box<str>>,
    /// Related locations; a note whose span has no file (`Span::NONE`) prints as text only.
    /// Outside the plain layout, a located note is a label in the snippet.
    pub notes: Vec<(Span, String)>,
    /// `help:` lines printed last: how to fix the problem, when that is clear.
    pub help: Vec<String>,
    /// Suggestions and explicit secondary labels, allocated only when present. Use the
    /// accessors so removing a suggestion never removes source labels.
    pub details: Option<Box<DiagnosticDetails>>,
}

/// Two diagnostics are equal when they report the same thing in the same place: code, severity,
/// span, message, label, notes and help. The editor `data` and the suggestions are not compared.
impl<Cx: ?Sized> structeq::StructEq<Cx> for Diagnostic {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        self.code == other.code
            && self.severity == other.severity
            && self.span.struct_eq(&other.span, cx)
            && self.message == other.message
            && self.label == other.label
            && self.notes.struct_eq(&other.notes, cx)
            && self.help == other.help
    }
}

impl Diagnostic {
    /// A diagnostic of `code`, an error or a warning as the code says.
    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: code.severity(),
            span,
            message: message.into(),
            data: Data::None,
            label: None,
            notes: Vec::new(),
            help: Vec::new(),
            details: None,
        }
    }

    /// Report the same problem under another code.
    #[must_use]
    pub fn with_code(mut self, code: Code) -> Self {
        self.code = code;
        self
    }

    #[must_use]
    /// Sets [`Diagnostic::data`].
    pub fn with_data(mut self, data: Data) -> Self {
        self.data = data;
        self
    }

    #[must_use]
    /// Sets the text shown under the primary span's carets in snippet layouts.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into().into_boxed_str());
        self
    }

    #[must_use]
    /// Adds a labelled location that renders as part of the snippet in every layout.
    pub fn with_secondary_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.details
            .get_or_insert_default()
            .secondary
            .push((span, message.into()));
        self
    }

    /// The locations added by [`Diagnostic::with_secondary_label`].
    pub fn secondary_labels(&self) -> &[(Span, String)] {
        self.details
            .as_deref()
            .map_or(&[], |details| &details.secondary)
    }

    /// Remap labels when a lexer/parser reports against a substring of the real source.
    pub fn map_secondary_spans(&mut self, mut map: impl FnMut(Span) -> Span) {
        if let Some(details) = &mut self.details {
            for (span, _) in &mut details.secondary {
                *span = map(*span);
            }
        }
    }

    /// Rewrite every span the diagnostic holds: its own, its notes', its secondary labels' and
    /// the edits of its suggestions.
    pub fn spans_mut(&mut self, map: &mut dyn FnMut(&mut Span)) {
        map(&mut self.span);

        for (span, _) in &mut self.notes {
            map(span);
        }

        if let Some(details) = &mut self.details {
            for (span, _) in &mut details.secondary {
                map(span);
            }

            for suggestion in &mut details.suggestions.0 {
                for edit in &mut suggestion.edits {
                    if let crate::source::Edit::Replace {
                        span, ..
                    } = edit
                    {
                        map(span);
                    }
                }
            }
        }
    }

    #[must_use]
    /// Adds a note about `span`. A `Span::NONE` span makes it a plain text note.
    pub fn with_note(mut self, span: Span, message: impl Into<String>) -> Self {
        self.notes.push((span, message.into()));
        self
    }

    #[must_use]
    /// Adds a `help:` line.
    pub fn with_help(mut self, message: impl Into<String>) -> Self {
        self.help.push(message.into());
        self
    }

    /// The changes that fix the problem, in the order they were added.
    pub fn suggestions(&self) -> &[Suggestion] {
        self.details
            .as_deref()
            .map_or(&[], |details| &details.suggestions.0)
    }

    /// Remove fixes without losing explicit source labels.
    pub fn clear_suggestions(&mut self) {
        if let Some(details) = &mut self.details {
            details.suggestions.0.clear();
        }
    }

    /// A change that fixes the problem (see [`Suggestion`]).
    #[must_use]
    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.details
            .get_or_insert_default()
            .suggestions
            .0
            .push(suggestion);
        self
    }

    /// A suggestion to replace `span` with `text`, titled for the `help:` line. A guess the
    /// author should check ([`Applicability::MaybeIncorrect`]).
    #[must_use]
    pub fn with_replacement(
        self,
        title: impl Into<String>,
        span: Span,
        text: impl Into<String>,
    ) -> Self {
        let text = text.into();
        let action = format!("Replace with `{text}`");

        self.with_suggestion(
            Suggestion::replace(title, span, text, Applicability::MaybeIncorrect)
                .with_action(action),
        )
    }

    /// The diagnostic as text, in the process-wide style (`crate::render::style`).
    pub fn render(&self, sources: &SourceMap) -> String {
        self.report(sources).render()
    }

    /// The diagnostic in the shared renderer's terms.
    pub fn report<'a>(&'a self, sources: &'a SourceMap) -> crate::render::Report<'a> {
        use crate::render::{Fix, Help, Label, Report};
        let label = |span: Span, message: Option<String>| {
            has_location(sources, span).then(|| {
                let file = sources.get(span.file);

                Label {
                    path: &file.path,
                    text: &file.text,
                    start: span.start as usize,
                    end: span.end as usize,
                    message,
                    lines: Some(file.lines()),
                }
            })
        };
        let mut report = Report::new(self.code, self.message.clone());

        report.severity = self.severity;
        report.primary = label(self.span, self.label.as_deref().map(String::from));

        for (span, message) in self.secondary_labels() {
            match label(*span, Some(message.clone())) {
                Some(label) => report = report.with_secondary_label(label),
                None => report.notes.push(message.clone()),
            }
        }

        for (span, note) in &self.notes {
            match label(*span, Some(note.clone())) {
                Some(l) => report.secondary.push(l),
                None => report.notes.push(note.clone()),
            }
        }

        for suggestion in self.suggestions().iter().filter(|s| s.listed) {
            let edits: Vec<(usize, usize, String)> = suggestion
                .replacements()
                .map(|(span, text)| (span.start as usize, span.end as usize, text.to_string()))
                .collect();
            // The changed line is shown for edits in one file, none of them an import.
            let file = suggestion.replacements().next().map(|(span, _)| span.file);
            let fix = file
                .filter(|&f| {
                    suggestion.imports().next().is_none()
                        && suggestion
                            .replacements()
                            .all(|(span, _)| span.file == f && has_location(sources, span))
                })
                .map(|f| Fix {
                    text: &sources.get(f).text,
                    edits,
                    lines: Some(sources.get(f).lines()),
                });

            report.help.push(Help {
                message: suggestion.title.clone(),
                fix,
            });
        }

        for help in &self.help {
            report.help.push(Help {
                message: help.clone(),
                fix: None,
            });
        }

        report
    }
}

/// Whether `span` names a place in a file (`Span::NONE` does not).
fn has_location(sources: &SourceMap, span: Span) -> bool {
    sources.try_get(span.file).is_some()
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

#[cfg(test)]
mod tests;
