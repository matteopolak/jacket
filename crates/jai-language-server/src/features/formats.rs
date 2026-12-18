//! Format-call hovers and expansion documents.
use std::path::Path;

use jaic::ide::meta::IdeExpansionKind;

use super::{EXPANSION_SCHEME, clip, kind_name, span_of};
use crate::analysis::Span;
use crate::hover::{Block, FormatRow, HoverText, Inline};
use crate::session::{Session, contains};
use crate::{DocumentUri, Error, Expansion, Location, Position};

impl Session {
    /// The calls of the document with a literal format string whose callee is declared
    /// `@PrintLike`, of those whose format string touches `within` (byte offsets): from the
    /// compile's resolved callee, else (no compile available) from this document's own
    /// `@PrintLike` declarations.
    pub(crate) fn format_calls(
        &self,
        uri: &DocumentUri,
        within: std::ops::Range<usize>,
    ) -> Vec<crate::format::FormatCall> {
        let Some(analysis) = self.analysis_for(uri) else {
            return Vec::new();
        };

        if analysis.format_calls.is_empty() {
            return Vec::new();
        }

        let touches = |c: &&crate::format::FormatCall| {
            c.string.start <= within.end && c.string.end >= within.start
        };

        let formats = self
            .checked(uri, |a, placement| {
                let mut formats = std::collections::BTreeSet::new();
                let calls = placement
                    .parts(within.clone())
                    .into_iter()
                    .flat_map(|(part, range)| a.compiler.ide_calls(part, range));

                for call in calls {
                    let Some(param) = call.format_param else {
                        continue;
                    };

                    for arg in call
                        .args
                        .iter()
                        .filter(|arg| !arg.named && arg.param == param)
                    {
                        if let Some((start, _)) = placement.to_doc_range(arg.span) {
                            formats.insert(start);
                        }
                    }
                }

                formats
            })
            .unwrap_or_default();

        analysis
            .format_calls
            .iter()
            .filter(touches)
            .filter(|call| formats.contains(&call.string.start))
            .cloned()
            .collect()
    }

    /// Hover over the format string of a `@PrintLike` call: each `%` with the argument it
    /// formats and that argument's type, the one under the cursor marked.
    pub(crate) fn format_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let doc = self.document(uri).ok()?;
        let text = &doc.text;
        let syntax = self.analysis_for(uri)?;

        // Which of the calls format is the type checker's to say; outside every format string
        // it is not asked.
        if !syntax
            .format_calls
            .iter()
            .any(|c| c.string.start <= byte && byte < c.string.end)
        {
            return None;
        }

        let calls = self.format_calls(uri, byte..byte);
        let call = calls
            .iter()
            .find(|c| c.string.start <= byte && byte < c.string.end)?;
        let semantic = self
            .calls(uri)
            .into_iter()
            .filter(|c| {
                c.span.start as usize <= call.string.start && call.string.end <= c.span.end as usize
            })
            .min_by_key(|c| c.span.end - c.span.start);
        let type_of = |arg: Span| -> Option<String> {
            semantic
                .as_ref()?
                .args
                .iter()
                .find(|a| a.span.start as usize == arg.start)?
                .ty
                .clone()
        };
        let mut blocks = vec![Block::Code(clip(
            &text[call.string.start..call.string.end],
            120,
        ))];

        if call.specs.is_empty() {
            blocks.push(Block::Para(vec![Inline::Text(
                "No format arguments.".into(),
            )]));
        }

        let rows = call
            .specs
            .iter()
            .map(|spec| {
                let target = match spec.index {
                    None => Inline::Text("prints nothing".into()),
                    Some(i) => match call.args.get(i) {
                        Some(arg) => {
                            let source = clip(&text[arg.start..arg.end], 60);

                            Inline::Code(match type_of(*arg) {
                                Some(ty) => format!("{source}: {ty}"),
                                None => source,
                            })
                        }
                        None if call.spread => {
                            Inline::Text(format!("argument {} of the spread", i + 1))
                        }
                        None => Inline::Text(format!("missing argument {}", i + 1)),
                    },
                };

                FormatRow {
                    current: contains(spec.span, byte) && call.specs.len() > 1,
                    spec: text[spec.span.start..spec.span.end].to_string(),
                    target: vec![target],
                }
            })
            .collect::<Vec<_>>();

        if !rows.is_empty() {
            blocks.push(Block::FormatRows(rows));
        }

        Some((call.string.start, call.string.end, HoverText::new(blocks)))
    }

    // Expansion documents and code actions

    fn expansion_uri(&self, uri: &DocumentUri, at: Position) -> String {
        format!(
            "{EXPANSION_SCHEME}{}?{}:{}",
            uri.as_str().trim_start_matches("file://"),
            at.line,
            at.character
        )
    }

    /// The generated code of the `#insert`, `#run`, `#if` or macro call at `position`.
    pub fn expansion(
        &self,
        uri: &DocumentUri,
        position: Position,
    ) -> Result<Option<Expansion>, Error> {
        let doc = self.document(uri)?;
        let byte = doc.index.byte(&doc.text, position);
        let Some(e) = self.expansion_at(uri, byte) else {
            return Ok(None);
        };
        let Some(range) = self.range_of(uri, span_of(&e)) else {
            return Ok(None);
        };
        let name = Path::new(uri.path())
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let place = format!(
            "{name}:{}:{}",
            range.start.line + 1,
            range.start.character + 1
        );
        let what = match e.kind {
            IdeExpansionKind::Macro => format!("the call of {} at {place}", e.detail),
            kind => format!("the #{} at {place}", kind_name(kind)),
        };
        let body = match e.kind {
            IdeExpansionKind::Run => {
                let mut out = if let Some((label, note)) = super::hovers::cut_short(&e.effects) {
                    format!("// {what} ({label}).\n// {note}\n")
                } else if let Some(why) = super::hovers::needs_build(&e.effects) {
                    format!(
                        "// {what} needs the build ({why}).\n// {}\n",
                        super::hovers::needs_build_note(&why)
                    )
                } else {
                    let mut value = format!("// Value of {what} ({}):\n", e.detail);

                    for note in [
                        super::hovers::clock_note(&e.effects),
                        super::hovers::ran_note(&e.effects),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        value.push_str(&format!("// {note}\n"));
                    }

                    value.push_str(&e.texts.join("\n"));
                    value
                };

                if !e.output.is_empty() {
                    out.push_str("\n\n// Printed at compile time:\n");

                    for line in e.output.trim_end().lines() {
                        out.push_str("// ");
                        out.push_str(line);
                        out.push('\n');
                    }
                }

                out
            }
            IdeExpansionKind::If => format!(
                "// The condition of {what} is {}.\n",
                e.texts.join(" for some instances and ")
            ),
            _ => {
                let mut out = format!("// Expansion of {what}\n");

                for (i, t) in e.texts.iter().enumerate() {
                    if e.texts.len() > 1 {
                        out.push_str(&format!("\n// Instance {}:\n", i + 1));
                    }

                    out.push_str(t);
                    out.push('\n');
                }

                out
            }
        };

        // The text an `#insert` generated is the document as it is: its lines are the lines a
        // debugger stops at, and its address names the text, as the debugger does.
        let (address, body) = match (e.kind, e.texts.first()) {
            (IdeExpansionKind::Insert, Some(text)) => (
                jaic::generated::uri(
                    uri.as_str().trim_start_matches("file://"),
                    range.start.line,
                    range.start.character,
                    text,
                ),
                text.clone(),
            ),
            _ => (self.expansion_uri(uri, range.start), body),
        };

        Ok(Some(Expansion {
            uri: address,
            source: Location {
                uri: uri.as_str().into(),
                range,
            },
            kind: kind_name(e.kind),
            text: body,
        }))
    }

    /// The text of a `jai-expansion:` document.
    pub fn expansion_source(&self, uri: &str) -> Option<String> {
        let site = jaic::generated::parse(uri)?;
        let document = DocumentUri::parse(&format!("file://{}", site.file)).ok()?;
        let position = Position {
            line: site.line,
            character: site.character,
        };
        let made = self.expansion(&document, position).ok()??;

        // An address with a hash names one text; a compile that made another has none for it.
        if let Some(hash) = site.hash
            && jaic::generated::parse(&made.uri).and_then(|made| made.hash) != Some(hash)
        {
            return None;
        }

        Some(made.text)
    }

    /// Over each `#insert` of the document, "Show generated code" with the size of what the
    /// last compile made of it, or the reason there is none yet.
    pub(crate) fn insert_lenses(&self, uri: &DocumentUri) -> Result<Vec<crate::CodeLens>, Error> {
        let doc = self.document(uri)?;
        let Ok(tokens) = jaic::lexer::lex(jaic::source::FileId(0), &doc.text) else {
            return Ok(Vec::new());
        };
        let made = self.expansions(uri);

        Ok(tokens
            .iter()
            .filter(|token| token.tok.directive() == Some(jaic::lexicon::directive::INSERT))
            .filter_map(|token| {
                let start = token.span.start as usize;
                let range = self.range_of(uri, Span::new(start, token.span.end as usize))?;
                let expansion = made
                    .iter()
                    .find(|e| e.kind == IdeExpansionKind::Insert && e.span.start as usize == start);
                let title = match expansion.and_then(|e| e.texts.first()) {
                    Some(text) if text.trim().is_empty() => "No code generated".to_string(),
                    Some(text) => match text.lines().count() {
                        1 => "Show generated code (1 line)".to_string(),
                        n => format!("Show generated code ({n} lines)"),
                    },
                    None => "Generated code not available yet".to_string(),
                };

                let lens = |title: String, command: &str| crate::CodeLens {
                    range,
                    command: crate::Command::at(title, command, uri.as_str(), range.start),
                };
                let mut lenses = vec![lens(title, "jai.showExpansion")];

                if expansion.is_some() {
                    lenses.push(lens("Open to the side".into(), "jai.showExpansionBeside"));
                }

                Some(lenses)
            })
            .flatten()
            .collect())
    }
}
