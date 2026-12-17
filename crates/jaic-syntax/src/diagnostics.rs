//! The diagnostic every part of the toolchain shares: what the compiler, the linter, the language
//! server and the playground report. One [`Diagnostic`] holds a [`Code`] (what kind of problem),
//! a severity, a primary span with its message, and the notes, help and suggestions that go with
//! it. Renderers turn it into terminal text (`render`), LSP diagnostics, or the playground's JSON.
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
