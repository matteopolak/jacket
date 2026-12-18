//! Syntax-only features: workspace symbols, folding, lenses and polymorphs.
use jaic::fxhash::HashSet;
use jaic::ide::meta::IdeClass;

use super::clip;
use crate::analysis::{Span, TokenKind};
use crate::session::Session;
use crate::{
    CodeLens, Command, DocumentUri, Error, FoldingRange, Location, Position, Range,
    SymbolInformation,
};

impl Session {
    // Syntax-only features

    /// Declarations of every open document, then of the project's other files, whose name
    /// contains `query` (case-insensitive), at most `Limits::symbols` of them.
    pub fn workspace_symbols(&self, query: &str) -> Vec<SymbolInformation> {
        let query = query.to_lowercase();
        let mut out = Vec::new();

        for uri in self.analyses.keys() {
            let Some((analysis, text)) = self.declarations(uri) else {
                continue;
            };
            let doc = &self.documents[uri];
            let shift = crate::semantic::DocMap::between(text.as_bytes(), doc.text.as_bytes());

            for row in &analysis.rows {
                if row.local || !row.name.as_str().to_lowercase().contains(&query) {
                    continue;
                }

                if out.len() >= self.limits.symbols {
                    return out;
                }

                let Some((start, end)) = shift.range_to_doc(row.selection.start, row.selection.end)
                else {
                    continue;
                };
                let Ok(range) = doc.index.range(&doc.text, Span::new(start, end)) else {
                    continue;
                };

                out.push(SymbolInformation {
                    name: row.name.as_str().into(),
                    kind: row.kind,
                    location: Location {
                        uri: uri.as_str().into(),
                        range,
                    },
                    container: row
                        .parent
                        .and_then(|p| analysis.rows.get(p))
                        .map(|p| p.name.as_str().into()),
                });
            }
        }

        // The project's files that are not open: their top-level names, from tokens.
        let room = self.limits.symbols.saturating_sub(out.len());

        out.extend(self.project_symbols(&query, room));
        out
    }

    /// Braces spanning lines, and runs of `#import`/`#load` lines.
    pub fn folding_ranges(&self, uri: &DocumentUri) -> Result<Vec<FoldingRange>, Error> {
        let doc = self.document(uri)?;
        let text = &doc.text;
        let analysis = &self
            .analysis_for(uri)
            .expect("opened document has analysis");
        let line = |byte: usize| doc.index.line(byte);
        let mut out = Vec::new();
        let mut open = Vec::new();

        for token in analysis
            .tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Punctuation)
        {
            match token.spelling(text) {
                "{" | ".{" | "(" | "[" | ".[" => open.push(token.span.start),
                "}" | ")" | "]" => {
                    if let Some(start) = open.pop() {
                        let (a, b) = (line(start), line(token.span.start));

                        if b > a + 1 || (b > a && token.spelling(text) == "}") {
                            out.push(FoldingRange {
                                start_line: a,
                                end_line: b - 1,
                                imports: false,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        let mut run: Option<(u32, u32)> = None;

        for token in &analysis.tokens {
            if token.kind != TokenKind::Directive
                || !matches!(
                    token.spelling(text),
                    jaic::lexicon::spelled::IMPORT | jaic::lexicon::spelled::LOAD
                )
            {
                continue;
            }

            let l = line(token.span.start);

            run = match run {
                Some((a, b)) if l == b + 1 || l == b => Some((a, l)),
                Some((a, b)) => {
                    if b > a {
                        out.push(FoldingRange {
                            start_line: a,
                            end_line: b,
                            imports: true,
                        });
                    }

                    Some((l, l))
                }
                None => Some((l, l)),
            };
        }

        if let Some((a, b)) = run
            && b > a
        {
            out.push(FoldingRange {
                start_line: a,
                end_line: b,
                imports: true,
            });
        }

        out.sort_by_key(|r| (r.start_line, r.end_line));
        out.dedup_by_key(|r| r.start_line);
        Ok(out)
    }

    /// Each polymorphic procedure of the document: its name's range and its instances.
    fn polymorph_rows(&self, uri: &DocumentUri) -> Vec<(Range, Vec<String>, bool)> {
        let Ok(doc) = self.document(uri) else {
            return Vec::new();
        };
        let text = &doc.text;
        let polys = self.workspace_polymorphs(uri);
        let mut out = Vec::new();

        for (span, name, instances, complete) in polys {
            let start = (span.start as usize).min(text.len());
            // The name is earlier on the line: `name :: (x: $T)`.
            let line_start = jaic::source::line_start(text, start);
            let at = text[line_start..start]
                .find(name.as_str())
                .map_or(start, |i| line_start + i);

            if let Some(range) = self.range_of(uri, Span::new(at, at + name.len())) {
                out.push((range, instances, complete));
            }
        }

        out
    }

    /// Over each polymorphic procedure, how many instances checking created and of what, and
    /// over each test the lenses that run it.
    pub fn code_lenses(&self, uri: &DocumentUri) -> Result<Vec<CodeLens>, Error> {
        let mut lenses = self.polymorph_lenses(uri)?;

        lenses.extend(self.test_code_lenses(uri)?);
        lenses.extend(self.run_code_lenses(uri)?);
        lenses.extend(self.cost_code_lenses(uri)?);
        lenses.extend(self.insert_lenses(uri)?);
        lenses.sort_by_key(|lens| lens.range.start);
        Ok(lenses)
    }

    fn polymorph_lenses(&self, uri: &DocumentUri) -> Result<Vec<CodeLens>, Error> {
        self.document(uri)?;
        Ok(self
            .polymorph_rows(uri)
            .into_iter()
            .map(|(range, instances, complete)| {
                let title = match instances.len() {
                    0 => "no polymorphs yet".to_string(),
                    1 => format!("1 polymorph: {}", clip(&instances[0], 60)),
                    n => format!("{n} polymorphs: {}", clip(&instances.join("; "), 80)),
                };
                let title = if complete {
                    title
                } else if instances.is_empty() {
                    "polymorphs unavailable: analysis incomplete".into()
                } else {
                    format!("{title} (analysis incomplete)")
                };

                CodeLens {
                    range,
                    command: Command::at(title, "jai.showPolymorphs", uri.as_str(), range.start),
                }
            })
            .collect())
    }

    /// Instances of the polymorphic procedure named at `position` (for `jai.showPolymorphs`).
    pub fn polymorphs(&self, uri: &DocumentUri, position: Position) -> Vec<String> {
        self.polymorph_rows(uri)
            .into_iter()
            .find(|(range, ..)| range.start <= position && position <= range.end)
            .map(|(_, i, _)| i)
            .unwrap_or_default()
    }

    fn recorded_identifier_classes(
        &self,
        uri: &DocumentUri,
        within: std::ops::Range<usize>,
    ) -> Vec<(Span, IdeClass)> {
        self.checked(uri, |a, placement| {
            placement
                .parts(within)
                .into_iter()
                .flat_map(|(part, range)| a.compiler.ide_classes(part, range))
                .filter_map(|(span, class)| {
                    let (start, end) = placement.to_doc_range(span)?;
                    Some((Span::new(start, end), class))
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// Where the document uses something marked `#deprecated`, by span.
    pub(crate) fn deprecated_uses(&self, uri: &DocumentUri) -> Vec<(Span, Span)> {
        self.checked(uri, |a, placement| {
            a.deprecated_uses(placement.file)
                .into_iter()
                .filter_map(|(start, end)| {
                    let (start, end) = placement.shift.range_to_doc(start, end)?;
                    let span = Span::new(start, end);

                    Some((span, span))
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// Classes of the identifiers the check recorded in the document that touch `within` (byte
    /// offsets), by span.
    pub(crate) fn identifier_classes(
        &self,
        uri: &DocumentUri,
        within: std::ops::Range<usize>,
    ) -> Vec<(Span, IdeClass)> {
        let classes = self.recorded_identifier_classes(uri, within.clone());
        // A callee the check recorded nothing for: its call is still being typed. Asking for the
        // call's target here, not leaving it to a signature help or completion request that may
        // never come, keeps the color from depending on which requests were made.
        let (Ok(doc), Some(analysis)) = (self.document(uri), self.analysis_for(uri)) else {
            return classes;
        };
        let text = doc.text.as_ref();
        let known: HashSet<usize> = classes.iter().map(|(s, _)| s.start).collect();
        let tokens = &analysis.tokens;
        let from = tokens.partition_point(|t| t.span.end < within.start).max(1);
        let to = tokens.partition_point(|t| t.span.start <= within.end);
        let callees: Vec<(Span, u32)> = (from..to.max(from))
            .filter(|&at| {
                tokens[at - 1].kind == TokenKind::Ident
                    && tokens[at].kind == TokenKind::Punctuation
                    && tokens[at].spelling(text) == "("
                    && !known.contains(&tokens[at - 1].span.start)
                    && !cast_modifier(text, &tokens[..at])
            })
            .map(|at| (tokens[at - 1].span, tokens[at].span.start as u32))
            .collect();

        if callees.is_empty() {
            return classes;
        }

        let found = self.checked(uri, |a, placement| {
            let mut found = Vec::new();

            // The callees of each part of the compile (the file, a replaced body), in source
            // order: the classes of a part are a subsequence of its callees.
            for (part, _) in placement.parts(within.clone()) {
                let callees: Vec<_> = callees
                    .iter()
                    .filter_map(|&(span, open)| {
                        placement.shift.range_to_compile(span.start, span.end)?;
                        let (at_part, at) = placement.at(open as usize)?;

                        (at_part == part).then_some((span, at))
                    })
                    .collect();
                let opens: Vec<u32> = callees.iter().map(|&(_, open)| open).collect();
                let mut classes = a
                    .compiler
                    .ide_callee_classes(part, &opens)
                    .into_iter()
                    .peekable();

                for &(span, open) in &callees {
                    if let Some(&(at, class)) = classes.peek()
                        && at == open
                    {
                        found.push((span, class));
                        classes.next();
                    }
                }
            }

            found
        });
        let found = found.unwrap_or_default();
        // Resolving a callee checks the code around it and records what it found, even when it
        // is no procedure (`Shape(1, ` names a type; a top-level `#run` body is checked this
        // way too), so the classes are asked for again.
        let mut classes = self.recorded_identifier_classes(uri, within);
        let known: HashSet<usize> = classes.iter().map(|(s, _)| s.start).collect();

        classes.extend(found.into_iter().filter(|(s, _)| !known.contains(&s.start)));
        classes
    }
}

/// Whether the last of `tokens` names a modifier of a cast (`trunc` in `cast,trunc(u8)`), which
/// is no call.
fn cast_modifier(text: &str, tokens: &[crate::analysis::Token]) -> bool {
    let mut at = tokens.len() - 1;

    while at >= 2 && tokens[at - 1].spelling(text) == "," {
        at -= 2;

        if tokens[at].spelling(text) == "cast" {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::cast_modifier;

    fn ends_in_modifier(text: &str) -> bool {
        let analysis = crate::analysis::Analysis::build(
            text,
            crate::semantic::text_key(text),
            &jaic::parser::Syntax::new(jaic::source::FileId(0), text),
            &crate::DocumentUri::from_path(std::path::Path::new("/a.jai")).unwrap(),
            crate::Limits::default(),
        );
        let tokens = &analysis.tokens;
        let open = tokens
            .iter()
            .rposition(|t| t.spelling(text) == "(")
            .unwrap();

        cast_modifier(text, &tokens[..open])
    }

    #[test]
    fn a_cast_modifier_is_no_callee() {
        assert!(ends_in_modifier("x := cast,trunc(u8) y;"));
        assert!(ends_in_modifier("x := cast,trunc,no_check(u8) y;"));
        assert!(!ends_in_modifier("x := f(a, g(b));"));
        assert!(!ends_in_modifier("x := g(b);"));
    }
}
