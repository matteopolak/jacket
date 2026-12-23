//! Lints as text, through `jaic`'s shared diagnostic renderer (`jaic::render`). In the plain
//! layout (output that is not a terminal) a lint keeps its long-standing rustc-like form:
//!
//! ```text
//! warning[index_only_loop]: `i` is only used to index `xs`
//!  --> sum.jai:4:5
//!   |
//! 4 |     for i: 0..xs.count-1 {
//!   |     ^^^^^^^^^^^^^^^^^^^^ loop over `xs` itself
//!   |
//! help: iterate over the elements of `xs` and use `it`
//!   |
//! 4 ~     for xs {
//! 5 ~         total += it;
//!   |
//!   = note: `index_only_loop` is `warn` by default
//!   = note: see https://jacket.matteopolak.com/lint-rules/index_only_loop
//! ```
//!
//! On a terminal it gains context lines, multi-line spans, colour and (with UTF-8) box drawing.
use jaic::diagnostics::{Code, Severity};
pub use jaic::render::Style;
use jaic::render::{Fix, Help, Label, Report};
use jaic::source::{LineIndex, SourcePath};

use crate::{Level, Lint};

/// `lint` in `text` (the file's contents, indexed by `lines`), its path shown as `path`.
/// Callers rendering many lints of one file build the index once.
pub fn render(
    lint: &Lint,
    text: &str,
    lines: &LineIndex,
    path: &str,
    default: Level,
    style: &Style,
) -> String {
    let path = SourcePath::from(path);
    // A compiler warning is named by its code, and the notes about rule levels and pages are
    // not about it.
    let compiler = crate::RULES
        .iter()
        .all(|r| r.name != lint.rule)
        .then(|| Code::parse(lint.rule))
        .flatten();
    let mut report = Report::new(compiler.unwrap_or(Code::LintFinding), lint.message.clone());

    if compiler.is_none() {
        report.name = Some(lint.rule);
    }

    report.severity = match lint.level {
        Level::Deny => Severity::Error,
        _ => Severity::Warning,
    };
    report.compact = false;
    report.primary = Some(Label {
        path: &path,
        text,
        start: lint.start,
        end: lint.end,
        message: lint.label.clone(),
        lines: Some(lines),
    });
    let related_paths: Vec<_> = lint
        .secondary
        .iter()
        .map(|label| {
            // As paths, not text: Windows spells one file with either separator.
            if std::path::Path::new(&label.path) == std::path::Path::new(&lint.path) {
                path.clone()
            } else {
                SourcePath::from(label.path.as_str())
            }
        })
        .collect();

    for (label, path) in lint.secondary.iter().zip(&related_paths) {
        report = report.with_secondary_label(Label {
            path,
            text: &label.text,
            start: label.start,
            end: label.end,
            message: Some(label.message.clone()),
            lines: None,
        });
    }

    // One `help:` per line; the fix is shown under the first.
    for (i, help) in lint.help.iter().flat_map(|h| h.lines()).enumerate() {
        report.help.push(Help {
            message: help.to_string(),
            fix: lint.fix.as_ref().filter(|_| i == 0).map(|fix| Fix {
                text,
                edits: fix
                    .edits
                    .iter()
                    .map(|e| (e.start, e.end, e.text.clone()))
                    .collect(),
                lines: Some(lines),
            }),
        });
    }

    report.notes.extend(lint.notes.iter().cloned());

    if compiler.is_some() {
        return report.render_with(*style);
    }

    if lint.level == default {
        report.notes.push(format!(
            "`{}` is `{}` by default",
            lint.rule,
            default.as_str()
        ));
    }

    report
        .notes
        .push(format!("see {}", crate::rule_url(lint.rule)));
    report.render_with(*style)
}
