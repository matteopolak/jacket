//! The finding a lint rule reports, whichever tool computed it.
//!
//! `jaic` makes the findings of the rules it owns and `jailint` those it owns; both use this type,
//! so a renderer, an editor and the suppression engine handle them alike.
use std::sync::Arc;

use crate::diagnostics::Level;

/// One replacement in the linted file: bytes `start..end` become `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// Byte range into the file's text that `text` replaces.
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// A suggested change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    /// What the change does (`loop over the elements`).
    pub title: String,
    /// The replacements, in the one file the finding is in.
    pub edits: Vec<Edit>,
    /// Safe to apply without review (`--fix` applies only these).
    pub machine_applicable: bool,
}

/// A labelled source location retained after its compiler is dropped. Text shares the
/// compiler's source allocation, so multiple labels never copy an entire file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondaryLabel {
    /// The file the label is in; it may differ from the finding's file.
    pub path: String,
    /// The whole text of that file.
    pub text: Arc<str>,
    /// Byte range into `text`.
    pub start: usize,
    pub end: usize,
    /// The text shown at the range.
    pub message: String,
}

/// A finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lint {
    /// The name of the rule that reported it.
    pub rule: &'static str,
    /// The level the rule has for this file, after settings and flags.
    pub level: Level,
    pub path: String,
    /// Byte range into the file's text.
    pub start: usize,
    pub end: usize,
    pub message: String,
    /// Text shown under the highlighted range.
    pub label: Option<String>,
    /// Advice, one `help:` line per line; with a fix, the changed code is shown after the first.
    pub help: Option<String>,
    /// Further facts, printed as `note:` lines after the advice.
    pub notes: Vec<String>,
    /// Other places that explain the finding.
    pub secondary: Vec<SecondaryLabel>,
    pub fix: Option<Fix>,
    /// Other changes an editor offers beside `fix`: a choice the author makes. `--fix` applies
    /// none of them, whatever their `machine_applicable` says.
    pub alternatives: Vec<Fix>,
}
