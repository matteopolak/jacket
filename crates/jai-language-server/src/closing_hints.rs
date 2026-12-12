//! Inlay hints that name what a closing brace closes (`}` of a long procedure, `// main`), as
//! rust-analyzer's `closingBraceHints` do.
use crate::session::Session;
use crate::{DocumentUri, Error, InlayHint, Position, Range, SymbolKind};

/// Procedures, structs and enums at least this many lines long get a hint
/// (`inlayHints.closingBraceMinLines`); 0 turns them off.
pub(crate) const DEFAULT_MIN_LINES: usize = 25;

impl Session {
    /// Choose how long a declaration must be to get a hint at its closing brace; 0 for never.
    pub fn set_closing_brace_min_lines(&mut self, lines: usize) {
        self.closing_brace_min_lines = lines;
    }

    /// The hints of the type checker (inferred types, argument names, `#run` values) and the
    /// closing-brace names, in document order.
    pub fn inlay_hints(&self, uri: &DocumentUri, range: Range) -> Result<Vec<InlayHint>, Error> {
        if self.config_document(uri).is_some() {
            return self.manifest_inlay_hints(uri, range);
        }

        let mut hints = self.typed_hints(uri, range)?;

        hints.extend(self.closing_brace_hints(uri, range)?);
        hints.sort_by_key(|h| (h.position.line, h.position.character));
        Ok(hints)
    }

    fn closing_brace_hints(
        &self,
        uri: &DocumentUri,
        range: Range,
    ) -> Result<Vec<InlayHint>, Error> {
        if self.closing_brace_min_lines == 0 {
            return Ok(Vec::new());
        }

        let (uri, doc) = self.document_entry(uri)?;
        let Some(analysis) = self.analysis_for(uri) else {
            return Ok(Vec::new());
        };
        // Only declarations whose brace is on the lines asked about are measured.
        let line_start = |line| {
            doc.index.byte(
                &doc.text,
                Position {
                    line,
                    character: 0,
                },
            )
        };
        let lines_asked = line_start(range.start.line)..line_start(range.end.line + 1);
        let mut hints = Vec::new();

        for row in &analysis.rows {
            if !matches!(
                row.kind,
                SymbolKind::Function | SymbolKind::Struct | SymbolKind::Enum
            ) {
                continue;
            }

            // The declaration may end in `;` or trail whitespace after its brace.
            let brace = doc.text[..row.location.end]
                .trim_end()
                .trim_end_matches(';')
                .trim_end();

            if !brace.ends_with('}') || !lines_asked.contains(&(brace.len() - 1)) {
                continue;
            }

            let (Ok(whole), Ok(position)) = (
                doc.index.range(&doc.text, row.location),
                doc.index.position(&doc.text, brace.len()),
            ) else {
                continue;
            };

            if ((whole.end.line - whole.start.line) as usize) < self.closing_brace_min_lines - 1 {
                continue;
            }

            hints.push(InlayHint {
                position,
                label: format!("// {}", row.name.as_str()),
                kind: None,
                padding_left: true,
                padding_right: false,
                tooltip: None,
                text_edit: None,
            });
        }

        Ok(hints)
    }
}
