//! Hover contents. Each hover is built once as a list of blocks and then written in the
//! format the client asked for: Markdown (code in fenced `jai` blocks, sections after a
//! thematic break with an emphasized label) or plain text (the same content with a
//! `─── label ───` line between sections).
use crate::MarkupKind;

/// Inline text of a paragraph or a format row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Inline {
    Text(String),
    Code(String),
}

/// One row of a format-string hover: a `%` and what it prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FormatRow {
    /// The specifier under the cursor (marked when there is more than one).
    pub(crate) current: bool,
    pub(crate) spec: String,
    pub(crate) target: Vec<Inline>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// Jai source: a signature, a declaration, produced code, a `#run` value.
    Code(String),
    /// Text a program printed.
    Output(String),
    /// A line of prose.
    Para(Vec<Inline>),
    /// Prose set apart from the code above it (a blank line before it in plain text).
    Note(Vec<Inline>),
    FormatRows(Vec<FormatRow>),
    /// A declaration's doc comment, already written for the client's format.
    Doc(String),
    /// Starts a new section, such as `expands to` or `prints`.
    Section(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HoverText {
    pub(crate) blocks: Vec<Block>,
}

impl HoverText {
    pub(crate) fn new(blocks: Vec<Block>) -> Self {
        Self {
            blocks,
        }
    }

    /// The sections after the first divider (what a macro produced, say), if any.
    pub(crate) fn sections(&self) -> &[Block] {
        let first = self
            .blocks
            .iter()
            .position(|b| matches!(b, Block::Section(_)));
        first.map_or(&[], |at| &self.blocks[at..])
    }

    pub(crate) fn render(&self, kind: MarkupKind) -> String {
        match kind {
            MarkupKind::PlainText => self.plain(),
            MarkupKind::Markdown => self.markdown(),
        }
    }

    fn plain(&self) -> String {
        let mut lines: Vec<String> = Vec::new();

        for block in &self.blocks {
            match block {
                Block::Code(text) => lines.push(wrap_signatures(text)),
                Block::Output(text) => lines.push(text.clone()),
                Block::Para(inline) => lines.push(plain_inline(inline)),
                Block::Note(inline) => lines.push(format!("\n{}", plain_inline(inline))),
                Block::FormatRows(rows) => {
                    let width = rows
                        .iter()
                        .map(|r| r.spec.chars().count())
                        .max()
                        .unwrap_or(1);

                    for row in rows {
                        let marker = if row.current {
                            "▸"
                        } else {
                            " "
                        };

                        lines.push(format!(
                            "{marker} {:<width$} → {}",
                            row.spec,
                            plain_inline(&row.target)
                        ));
                    }
                }
                Block::Doc(text) => lines.push(format!("\n{text}")),
                Block::Section(label) => lines.push(format!("─── {label} ───")),
            }
        }

        lines.join("\n")
    }

    fn markdown(&self) -> String {
        let mut parts: Vec<String> = Vec::new();

        for block in &self.blocks {
            match block {
                Block::Code(text) => parts.push(fenced("jai", &wrap_signatures(text))),
                Block::Output(text) => parts.push(fenced("text", text)),
                Block::Para(inline) | Block::Note(inline) => parts.push(markdown_inline(inline)),
                Block::FormatRows(rows) => parts.push(
                    rows.iter()
                        .map(|row| {
                            let spec = code_span(&row.spec);
                            let spec = if row.current {
                                format!("**{spec}**")
                            } else {
                                spec
                            };

                            format!("- {spec} → {}", markdown_inline(&row.target))
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                Block::Doc(text) => parts.push(text.clone()),
                Block::Section(label) => parts.push(format!("---\n\n*{}*", escape(label))),
            }
        }

        parts.join("\n\n")
    }
}

fn plain_inline(inline: &[Inline]) -> String {
    inline
        .iter()
        .map(|part| match part {
            Inline::Text(t) | Inline::Code(t) => t.as_str(),
        })
        .collect()
}

fn markdown_inline(inline: &[Inline]) -> String {
    let mut out = String::new();

    for part in inline {
        match part {
            Inline::Text(t) => out.push_str(&escape(t)),
            Inline::Code(t) => out.push_str(&code_span(t)),
        }
    }

    // A paragraph starting with `-`, `+` or `=` could read as a list or a heading underline.
    if out.starts_with(['-', '+', '=']) {
        out.insert(0, '\\');
    }

    out
}

/// Backslash-escapes the characters that could start emphasis, code, links, HTML, tables
/// or strikethrough. Escaping any ASCII punctuation is valid `CommonMark`, so the rendered
/// text is unchanged.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '|' | '~' | '#'
        ) {
            out.push('\\');
        }

        out.push(c);
    }

    out
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// An inline code span holding `text` verbatim: the fence is longer than any run of
/// backticks inside, and padded when the text starts or ends with one.
pub(crate) fn code_span(text: &str) -> String {
    let text = text.replace('\n', " ");
    let ticks = "`".repeat(longest_backtick_run(&text) + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };

    format!("{ticks}{pad}{text}{pad}{ticks}")
}

/// A fenced code block that no line of `text` can close early.
pub(crate) fn fenced(language: &str, text: &str) -> String {
    let ticks = "`".repeat((longest_backtick_run(text) + 1).max(3));
    format!("{ticks}{language}\n{text}\n{ticks}")
}

/// A signature line longer than this many characters is broken across lines.
const SIGNATURE_WIDTH: usize = 80;

/// Breaks each declaration header line of `code` that is wider than [`SIGNATURE_WIDTH`]:
/// one parameter per line, indented four spaces with a trailing comma, then `)` and the
/// results on their own line (results that still don't fit continue on indented lines).
/// Lines that are not headers, and headers that fit, are unchanged.
///
/// ```text
/// print :: (
///     format_string: string,
///     args: ..Any,
/// ) -> bytes_printed: s64
/// ```
pub(crate) fn wrap_signatures(code: &str) -> String {
    code.lines()
        .map(wrap_signature)
        .collect::<Vec<_>>()
        .join("\n")
}

/// `line`'s tokens, and for each bracket token the index of its closing one (`None` for the other
/// tokens, and for a bracket the line never closes); `None` when `line` does not lex.
fn bracketed(line: &str) -> Option<(Vec<jaic::lexer::Token>, Vec<Option<usize>>)> {
    use jaic::lexer::{P, Tok};
    let mut tokens: Vec<_> = jaic::lexer::lex(jaic::source::FileId(0), line)
        .ok()?
        .iter()
        .copied()
        .collect();

    tokens.retain(|t| t.tok != Tok::Eof);
    let mut closing = vec![None; tokens.len()];
    let mut open = Vec::new();

    for (at, token) in tokens.iter().enumerate() {
        match token.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                open.push(at);
            }
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => closing[open.pop()?] = Some(at),
            _ => {}
        }
    }

    Some((tokens, closing))
}

/// The text of each run of `tokens[from..to]` between commas outside any bracket, without
/// empty runs.
fn split_top_level<'a>(
    line: &'a str,
    (tokens, closing): (&[jaic::lexer::Token], &[Option<usize>]),
    from: usize,
    to: usize,
) -> Vec<&'a str> {
    use jaic::lexer::{P, Tok};
    let mut parts = Vec::new();
    let mut start = from;
    let mut push = |first: usize, end: usize| {
        if first < end {
            parts.push(&line[tokens[first].span.start as usize..tokens[end - 1].span.end as usize]);
        }
    };
    let mut at = from;

    while at < to {
        match tokens[at].tok {
            Tok::Punct(P::Comma) => {
                push(start, at);
                start = at + 1;
            }
            // Over the brackets: what is inside belongs to the run.
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                at = closing[at].unwrap_or(at);
            }
            _ => {}
        }

        at += 1;
    }

    push(start, to);
    parts
}

fn wrap_signature(line: &str) -> String {
    use jaic::lexer::{P, Tok};

    if line.chars().count() <= SIGNATURE_WIDTH {
        return line.to_string();
    }

    let Some((tokens, closing)) = bracketed(line) else {
        return line.to_string();
    };
    let Some(open) = tokens.iter().position(|t| t.tok == Tok::Punct(P::LParen)) else {
        return line.to_string();
    };
    // Only `name :: (` and `name :: struct (`: a call in produced code is left alone.
    let kind = open.checked_sub(1).filter(|&at| match tokens[at].tok {
        Tok::Ident(name) => matches!(name.as_str(), "struct" | "union" | "inline"),
        Tok::Directive(name) => name.as_str() == "type",
        _ => false,
    });
    let is_header = kind
        .unwrap_or(open)
        .checked_sub(1)
        .is_some_and(|at| tokens[at].tok == Tok::Punct(P::ColonColon))
        && !tokens[..open].iter().any(|t| matches!(t.tok, Tok::Str(_)));

    if !is_header {
        return line.to_string();
    }

    let Some(close) = closing[open] else {
        return line.to_string();
    };
    let lexed = (tokens.as_slice(), closing.as_slice());
    let params = split_top_level(line, lexed, open + 1, close);

    if params.is_empty() {
        return line.to_string();
    }

    let mut out = format!("{}(\n", &line[..tokens[open].span.start as usize]);

    for param in params {
        out.push_str(&format!("    {param},\n"));
    }

    out.push(')');

    let tail = &line[tokens[close].span.end as usize..];

    match tokens.get(close + 1) {
        Some(arrow)
            if arrow.tok == Tok::Punct(P::Arrow) && tail.chars().count() + 1 > SIGNATURE_WIDTH =>
        {
            let results = split_top_level(line, lexed, close + 2, tokens.len());

            out.push_str(" -> ");
            out.push_str(&results.join(",\n    "));
        }
        _ => out.push_str(tail),
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_signature_stays_on_one_line() {
        let line = "f :: (a: s64, b: s64) -> s64";

        assert_eq!(wrap_signatures(line), line);
    }

    #[test]
    fn a_long_signature_puts_each_parameter_on_its_own_line() {
        let line = "print :: (format_string: string, args: ..Any, to_standard_error := false) -> bytes_printed: s64";

        assert_eq!(
            wrap_signatures(line),
            "print :: (\n    format_string: string,\n    args: ..Any,\n    to_standard_error := false,\n) -> bytes_printed: s64"
        );
    }

    #[test]
    fn commas_inside_brackets_and_strings_do_not_split() {
        let line = "make :: (origin := Vec2.{1, 2}, name := \"a, b)\", f: (x: s64, y: s64) -> s64, t: [4] s64) -> Thing";

        assert_eq!(
            wrap_signatures(line),
            "make :: (\n    origin := Vec2.{1, 2},\n    name := \"a, b)\",\n    f: (x: s64, y: s64) -> s64,\n    t: [4] s64,\n) -> Thing"
        );
    }

    #[test]
    fn long_results_continue_on_indented_lines() {
        let line = "f :: (a: s64, b: s64) -> first_long_result_name: [] string, second_long_result_name: [] string, third: s64";

        assert_eq!(
            wrap_signatures(line),
            "f :: (\n    a: s64,\n    b: s64,\n) -> first_long_result_name: [] string,\n    second_long_result_name: [] string,\n    third: s64"
        );
    }

    #[test]
    fn every_line_of_an_overload_list_is_wrapped_on_its_own() {
        let long = "g :: (aaaaaaaaaaaaaaaa: s64, bbbbbbbbbbbbbbbbbbbb: s64, cccccccccccccccccc: s64, ddddddddddd: s64)";
        let wrapped = wrap_signatures(&format!("{long}\nh :: (a: s64)"));

        assert!(
            wrapped.starts_with("g :: (\n    aaaaaaaaaaaaaaaa: s64,"),
            "{wrapped}"
        );
        assert!(wrapped.ends_with("\n)\nh :: (a: s64)"), "{wrapped}");
    }

    #[test]
    fn calls_in_produced_code_are_not_wrapped() {
        let line = "value :: compute(aaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbb, cccccccccccccccccc, ddddddddddd, eeeee);";

        assert_eq!(wrap_signatures(line), line);
    }

    #[test]
    fn spans_and_fences_outlast_backticks_inside() {
        assert_eq!(code_span("x"), "`x`");
        assert_eq!(code_span("`total"), "`` `total ``");
        assert_eq!(code_span("a``b"), "```a``b```");
        assert_eq!(fenced("jai", "`x += 1;"), "```jai\n`x += 1;\n```");
        assert_eq!(
            fenced("jai", "s := \"```\";"),
            "````jai\ns := \"```\";\n````"
        );
    }

    #[test]
    fn prose_is_escaped() {
        assert_eq!(
            escape("a *b* [c](d) <e> _f_"),
            r"a \*b\* \[c\](d) \<e\> \_f\_"
        );
        assert_eq!(markdown_inline(&[Inline::Text("- x".into())]), r"\- x");
    }

    #[test]
    fn sections_render_as_breaks_or_divider_lines() {
        let hover = HoverText::new(vec![
            Block::Code("f :: () #expand".into()),
            Block::Section("expands to".into()),
            Block::Code("x += 1;".into()),
        ]);

        assert_eq!(
            hover.render(MarkupKind::PlainText),
            "f :: () #expand\n─── expands to ───\nx += 1;"
        );
        assert_eq!(
            hover.render(MarkupKind::Markdown),
            "```jai\nf :: () #expand\n```\n\n---\n\n*expands to*\n\n```jai\nx += 1;\n```"
        );
    }
}
