//! Semantic tokens.
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::meta::IdeClass;

use super::{Session, contains};
use crate::analysis::{Span, TokenKind};
use crate::{DocumentUri, Error, SemanticToken, SemanticTokenKind, SymbolKind};

impl Session {
    /// Tokens classified by the syntax layer, refined by the type checker when the session has
    /// an environment: uses of types, procedures, macros, modules, constants and enum members,
    /// `$T` parameters, notes, and the `%` directives of format strings.
    /// The tokens that start within `range`.
    pub fn semantic_tokens_in(
        &self,
        uri: &DocumentUri,
        range: crate::Range,
    ) -> Result<Vec<SemanticToken>, Error> {
        let (uri, doc) = self.document_entry(uri)?;
        let mut tokens = if let Some(kept) = self.kept_tokens(uri) {
            kept
        } else {
            let start = doc.index.byte(&doc.text, range.start);
            let end = doc.index.byte(&doc.text, range.end);

            self.classify_tokens(uri, start..end)?
        };

        tokens.retain(|t| range.start <= t.position && t.position < range.end);
        Ok(tokens)
    }

    /// The semantic tokens of the whole document. Fails when it is not open. While its
    /// program's compile is out of the cache, the tokens its last one gave answer (see
    /// `decorations`).
    pub fn semantic_tokens(&self, uri: &DocumentUri) -> Result<Vec<SemanticToken>, Error> {
        let (uri, doc) = self.document_entry(uri)?;

        if let Some(kept) = self.kept_tokens(uri) {
            return Ok(kept);
        }

        let pieces = match self.spliced_pieces(uri) {
            Some(pieces) => pieces,
            None => Arc::new(self.classify_pieces(uri, 0..usize::MAX)?),
        };
        let tokens = self.pieces_to_tokens(uri, &pieces)?;

        self.keep_tokens(uri, &tokens);
        self.remember_pieces(uri, doc, pieces);
        Ok(tokens)
    }

    /// The pieces of the document's last whole classification with the one body the edit since
    /// is in classified again, when that is all the edit can have changed: the edit lies inside
    /// one procedure body the kept compile replaced (so the compile, and with it what every
    /// other token refers to, is the one the last classification used), the edited text has no
    /// character that could change where a string, a comment or a block ends, and the text
    /// before and after the edit is the text that was classified. Otherwise `None`: the whole
    /// document is classified.
    fn spliced_pieces(&self, uri: &DocumentUri) -> Option<Arc<Vec<Piece>>> {
        let history = self.token_history.borrow().get(uri).cloned()?;
        let doc = self.document(uri).ok()?;

        // Made from a compile that is no longer the one that answers, or from none (the syntax
        // alone): classified again.
        if history.compiles != self.compile_counts().0
            || history.reaching != self.reaching_edits()
            || !self.holds_compile(uri)
        {
            return None;
        }

        // The classification is about the program as the open files made it: another file that
        // differs now (a declaration edited in it, or edited and put back) can change what any
        // name here means.
        let (inputs, ..) = self.compile_inputs(uri, &doc.text)?;

        if Arc::ptr_eq(&history.text, &doc.text) || *history.text == *doc.text {
            return (inputs == history.inputs).then_some(history.pieces);
        }

        if !same_but_for(&history.inputs, &inputs, &history.text, &doc.text) {
            return None;
        }

        if !history.clean || !doc.lexical_damage.is_empty() || !doc.syntax().lexed.errors.is_empty()
        {
            return None;
        }

        let (old, new) = (&*history.text, &*doc.text);
        let mut start = old
            .bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count();

        while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
            start -= 1;
        }

        let room = old.len().min(new.len()) - start;
        let mut tail = old
            .bytes()
            .rev()
            .zip(new.bytes().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();

        while !old.is_char_boundary(old.len() - tail) || !new.is_char_boundary(new.len() - tail) {
            tail -= 1;
        }

        let (removed, added) = (&old[start..old.len() - tail], &new[start..new.len() - tail]);
        let unsafe_edit =
            |text: &str| text.contains(['"', '/', '*', '\\', '#', '`', '{', '}', '@']);

        if unsafe_edit(removed) || unsafe_edit(added) {
            return None;
        }

        let changed = start..new.len() - tail;
        let block = self.checked(uri, |a, placement| {
            if !placement.shift.is_none() {
                return None;
            }

            // The body the compile replaced for this edit, or, once the replaced bodies were
            // taken into the file (`Cache::settle`), the body of the compile that holds it.
            if let Some(block) = placement.replaced_block(changed.clone()) {
                return Some(block);
            }

            if placement.edits.is_some() {
                return None;
            }

            let (_, block) = a.compiler.ide_body_containing(
                placement.file,
                u32::try_from(changed.start).ok()?,
                u32::try_from(changed.end).ok()?,
            )?;

            Some((block.start as usize, block.end as usize))
        })??;

        if self.compile_counts().0 != history.compiles || self.reaching_edits() != history.reaching
        {
            return None;
        }

        let grew = new.len().wrapping_sub(old.len());
        let (from, to) = (block.0, block.1.wrapping_sub(grew));

        if to > old.len() || from > to {
            return None;
        }

        let inner = self.classify_pieces(uri, block.0..block.1).ok()?;
        let mut pieces: Vec<Piece> = history
            .pieces
            .iter()
            .filter(|p| p.span.end <= from)
            .cloned()
            .collect();

        pieces.extend(
            inner
                .into_iter()
                .filter(|p| block.0 <= p.span.start && p.span.end <= block.1),
        );
        pieces.extend(
            history
                .pieces
                .iter()
                .filter(|p| p.span.start >= to)
                .map(|p| {
                    let mut p = p.clone();

                    p.span = Span::new(
                        p.span.start.wrapping_add(grew),
                        p.span.end.wrapping_add(grew),
                    );
                    p
                }),
        );
        Some(Arc::new(pieces))
    }

    /// Remembers the pieces of the whole classification of `doc`, to classify only what an
    /// edit changes next time.
    fn remember_pieces(&self, uri: &DocumentUri, doc: &super::Document, pieces: Arc<Vec<Piece>>) {
        if !self.holds_compile(uri) {
            return;
        }

        let Some((inputs, ..)) = self.compile_inputs(uri, &doc.text) else {
            return;
        };

        let mut history = self.token_history.borrow_mut();

        if history.len() >= 64 {
            history.clear();
        }

        history.insert(
            uri.clone(),
            TokenHistory {
                text: doc.text.clone(),
                pieces,
                compiles: self.compile_counts().0,
                reaching: self.reaching_edits(),
                clean: doc.lexical_damage.is_empty() && doc.syntax().lexed.errors.is_empty(),
                inputs,
            },
        );
    }

    /// The semantic tokens of the pieces that touch `within` (byte offsets).
    fn classify_tokens(
        &self,
        uri: &DocumentUri,
        within: Range<usize>,
    ) -> Result<Vec<SemanticToken>, Error> {
        let pieces = self.classify_pieces(uri, within)?;

        self.pieces_to_tokens(uri, &pieces)
    }

    /// The pieces that touch `within` (byte offsets), each with how it is colored.
    fn classify_pieces(
        &self,
        uri: &DocumentUri,
        within: Range<usize>,
    ) -> Result<Vec<Piece>, Error> {
        let (uri, doc) = self.document_entry(uri)?;
        let touches = |span: Span| span.start <= within.end && span.end >= within.start;
        let text = doc.text.as_ref();
        let analysis = &self
            .analysis_for(uri)
            .expect("opened document has analysis");
        let classes: BTreeMap<usize, (usize, IdeClass)> = self
            .identifier_classes(uri, within.clone())
            .into_iter()
            .map(|(span, class)| (span.start, (span.end, class)))
            .collect();
        let deprecated: HashSet<usize> = self
            .deprecated_uses(uri)
            .into_iter()
            .map(|(span, _)| span.start)
            .collect();
        // `$T` / `$$T`: the name is a type parameter throughout its procedure.
        let mut poly: HashMap<&str, Vec<Span>> = HashMap::default();
        let mut poly_declarations: HashSet<Span> = HashSet::default();

        for parameter in &analysis.type_parameters {
            poly.entry(parameter.name.as_str())
                .or_default()
                .push(parameter.scope);
            poly_declarations.insert(parameter.declaration);
        }

        // Holes of `@Interpolates` literals are code: the `%` and parentheses are operators and the
        // expression's tokens are classified like any others.
        let sites = self.interpolation_sites(uri);
        let hole_tokens: Vec<crate::analysis::Token> = sites
            .iter()
            .flat_map(|s| s.holes.iter().flat_map(|h| h.tokens.iter().copied()))
            .filter(|t| touches(t.span))
            .collect();
        let format_calls = self.format_calls(uri, within.clone());
        let mut cuts: Vec<(Span, SemanticTokenKind)> = format_calls
            .iter()
            .flat_map(|c| c.specs.iter().map(|s| s.span))
            .filter(|s| {
                !sites
                    .iter()
                    .any(|site| site.string.start <= s.start && s.end <= site.string.end)
            })
            .map(|s| (s, SemanticTokenKind::FormatSpecifier))
            .collect();

        for hole in sites.iter().flat_map(|s| &s.holes) {
            for edge in [
                Span::new(hole.whole.start, hole.expr.start),
                Span::new(hole.expr.end, hole.whole.end),
            ] {
                if edge.start < edge.end {
                    cuts.push((edge, SemanticTokenKind::Operator));
                }
            }
        }

        cuts.sort_by_key(|c| c.0.start);
        // The first row declared at each token (a row per token would be a scan per token).
        let mut declared: HashMap<Span, usize> = HashMap::default();

        for (at, row) in analysis.rows.iter().enumerate() {
            if touches(row.selection) {
                declared.entry(row.selection).or_insert(at);
            }
        }

        // (span, kind, declaration, readonly, expand)
        let mut pieces: Vec<(Span, SemanticTokenKind, bool, bool, bool)> = Vec::new();

        let first = analysis
            .tokens
            .partition_point(|t| t.span.end < within.start);
        let last = analysis
            .tokens
            .partition_point(|t| t.span.start <= within.end);

        for token in analysis.tokens[first..last.max(first)]
            .iter()
            .chain(&hole_tokens)
        {
            let row = declared.get(&token.span).map(|&at| &analysis.rows[at]);
            let declaration = row.is_some();
            let readonly = row.is_some_and(|row| row.readonly);
            let piece = |kind| (token.span, kind, declaration, readonly, false);

            match token.kind {
                // `#string WGSL`: the editor highlights the body as that language.
                TokenKind::String
                    if jaic::lexer::here_string_tag(token.spelling(text))
                        .is_some_and(jaic::lexer::names_language) => {}
                TokenKind::String => {
                    let mut at = token.span.start;
                    let first = cuts.partition_point(|s| s.0.start < token.span.start);

                    for &(spec, cut_kind) in cuts[first..]
                        .iter()
                        .take_while(|s| s.0.start < token.span.end)
                        .filter(|s| s.0.end <= token.span.end)
                    {
                        if spec.start > at {
                            pieces.push((
                                Span::new(at, spec.start),
                                SemanticTokenKind::String,
                                false,
                                false,
                                false,
                            ));
                        }

                        pieces.push((spec, cut_kind, false, false, false));
                        at = spec.end;
                    }

                    if at < token.span.end {
                        pieces.push((
                            Span::new(at, token.span.end),
                            SemanticTokenKind::String,
                            false,
                            false,
                            false,
                        ));
                    }
                }
                TokenKind::Keyword => pieces.push(piece(SemanticTokenKind::Keyword)),
                TokenKind::Number => pieces.push(piece(SemanticTokenKind::Number)),
                TokenKind::Directive if token.spelling(text).starts_with('@') => {
                    pieces.push(piece(SemanticTokenKind::Decorator));
                }
                TokenKind::Directive => pieces.push(piece(SemanticTokenKind::Macro)),
                TokenKind::Dot | TokenKind::Punctuation => {
                    pieces.push(piece(SemanticTokenKind::Operator));
                }
                TokenKind::Ident => {
                    let spelling = token.spelling(text);

                    if poly.get(spelling).is_some_and(|scopes| {
                        scopes
                            .iter()
                            .any(|scope| contains(*scope, token.span.start))
                    }) {
                        pieces.push((
                            token.span,
                            SemanticTokenKind::TypeParameter,
                            poly_declarations.contains(&token.span),
                            true,
                            false,
                        ));
                        continue;
                    }

                    let base = match row.map(|row| row.kind) {
                        Some(SymbolKind::Function) => SemanticTokenKind::Function,
                        Some(SymbolKind::Struct | SymbolKind::Enum | SymbolKind::TypeAlias) => {
                            SemanticTokenKind::Type
                        }
                        Some(SymbolKind::Property) => SemanticTokenKind::Property,
                        Some(SymbolKind::Namespace) => SemanticTokenKind::Namespace,
                        Some(SymbolKind::EnumMember) => SemanticTokenKind::EnumMember,
                        Some(SymbolKind::Variable) if row.is_some_and(|row| row.parameter) => {
                            SemanticTokenKind::Parameter
                        }
                        _ => SemanticTokenKind::Variable,
                    };
                    let (kind, constant, expand) = match classes.get(&token.span.start) {
                        Some(&(end, class)) if end == token.span.end => match class {
                            IdeClass::Variable if base == SemanticTokenKind::Parameter => {
                                (base, false, false)
                            }
                            IdeClass::Variable => (SemanticTokenKind::Variable, false, false),
                            IdeClass::Constant => (SemanticTokenKind::Variable, true, false),
                            IdeClass::Function => (SemanticTokenKind::Function, false, false),
                            IdeClass::Macro => (SemanticTokenKind::Function, false, true),
                            IdeClass::Type => (SemanticTokenKind::Type, false, false),
                            IdeClass::Module => (SemanticTokenKind::Namespace, false, false),
                            IdeClass::Field => (SemanticTokenKind::Property, false, false),
                            IdeClass::EnumMember => (SemanticTokenKind::EnumMember, true, false),
                        },
                        _ => (base, false, false),
                    };

                    pieces.push((token.span, kind, declaration, readonly || constant, expand));
                }
            }
        }

        if !hole_tokens.is_empty() {
            pieces.sort_by_key(|p| p.0.start);
        }

        // Code in the Jai code blocks of comments.
        let mut fences = Self::fence_tokens(text);

        fences.retain(|(span, _)| touches(*span));
        let fenced: HashSet<usize> = fences.iter().map(|(span, _)| span.start).collect();

        if !fences.is_empty() {
            pieces.extend(
                fences
                    .into_iter()
                    .map(|(span, kind)| (span, kind, false, false, false)),
            );
            pieces.sort_by_key(|p| p.0.start);
        }

        // Links in doc comments, colored like what they name (a comment has no token of its own).
        let mut links = self.doc_link_tokens(uri);

        links.retain(|(span, ..)| touches(*span));

        if !links.is_empty() {
            pieces.extend(
                links
                    .into_iter()
                    .map(|(span, kind, readonly)| (span, kind, false, readonly, false)),
            );
            pieces.sort_by_key(|p| p.0.start);
        }

        crate::semantic::classified(pieces.len());

        Ok(pieces
            .into_iter()
            .map(|(span, kind, declaration, readonly, expand)| Piece {
                span,
                kind,
                declaration,
                readonly,
                expand,
                deprecated: kind != SemanticTokenKind::Operator && deprecated.contains(&span.start),
                documentation: fenced.contains(&span.start),
                test: kind == SemanticTokenKind::Decorator
                    && matches!(text.get(span.start..span.end), Some("@test" | "@bench")),
            })
            .collect())
    }

    /// `pieces` as the tokens the protocol sends, one per line a piece covers.
    fn pieces_to_tokens(
        &self,
        uri: &DocumentUri,
        pieces: &[Piece],
    ) -> Result<Vec<SemanticToken>, Error> {
        let (_, doc) = self.document_entry(uri)?;
        let text = doc.text.as_ref();
        let mut output = vec![];
        let mut positions = Positions::new(text, &doc.index);

        for &Piece {
            span,
            kind,
            declaration,
            readonly,
            expand,
            deprecated,
            documentation,
            test,
        } in pieces
        {
            let (mut line, mut column) = positions.at(span.start)?;

            if !text.is_char_boundary(span.end) {
                return Err(Error::Position("byte position is outside a UTF-8 boundary"));
            }

            // A piece longer than its line (a block comment, a multiline string) is a token
            // per line.
            while let Some((start, end)) = doc.index.line_range(line as usize) {
                let start = start.max(span.start);
                let end = end.min(span.end);

                if start < end {
                    if output.len() >= self.limits.tokens {
                        return Err(Error::Limit("semantic token line budget exceeded"));
                    }

                    output.push(SemanticToken {
                        position: crate::Position {
                            line,
                            character: column,
                        },
                        length: jaic::source::utf16_len(&text[start..end]),
                        kind,
                        declaration,
                        readonly,
                        expand,
                        deprecated,
                        documentation,
                        test,
                    });
                }

                line += 1;
                column = 0;

                if doc
                    .index
                    .line_range(line as usize)
                    .is_none_or(|(next, _)| next >= span.end)
                {
                    break;
                }
            }
        }

        Ok(output)
    }
}

/// A stretch of the text and how it is colored.
#[derive(Clone)]
pub(crate) struct Piece {
    span: Span,
    kind: SemanticTokenKind,
    declaration: bool,
    readonly: bool,
    expand: bool,
    deprecated: bool,
    documentation: bool,
    test: bool,
}

/// A document's last whole classification, and what it was made from.
#[derive(Clone)]
pub(crate) struct TokenHistory {
    text: Arc<str>,
    pieces: Arc<Vec<Piece>>,
    /// Programs compiled so far then: the same count is the same compile.
    compiles: usize,
    /// Edits that changed more than their own body so far then: the same count means none since.
    reaching: usize,
    /// The text had no lexical error.
    clean: bool,
    /// The text of every open file of the program then.
    inputs: crate::semantic::Buffers,
}

/// Whether the open files `before` and `now` are the same but for the one that held `old` and
/// holds `new`.
fn same_but_for(
    before: &crate::semantic::Buffers,
    now: &crate::semantic::Buffers,
    old: &str,
    new: &str,
) -> bool {
    before.len() == now.len()
        && before.iter().all(|(path, was)| match now.get(path) {
            Some(is) => is == was || (**was == *old.as_bytes() && **is == *new.as_bytes()),
            None => false,
        })
}

/// The line and UTF-16 column of offsets in a text, each found from the one before: in order,
/// a token's costs the text between them, not a search of the lines.
struct Positions<'a> {
    text: &'a str,
    index: &'a crate::position::LineIndex,
    line: u32,
    /// The last offset asked for, and its column.
    byte: usize,
    column: u32,
}

impl<'a> Positions<'a> {
    fn new(text: &'a str, index: &'a crate::position::LineIndex) -> Self {
        Self {
            text,
            index,
            line: 0,
            byte: 0,
            column: 0,
        }
    }

    fn at(&mut self, byte: usize) -> Result<(u32, u32), Error> {
        if byte < self.byte || !self.text.is_char_boundary(byte) {
            let position = self.index.position(self.text, byte)?;

            (self.line, self.byte, self.column) = (position.line, byte, position.character);

            return Ok((position.line, position.character));
        }

        while let Some((start, _)) = self.index.line_range(self.line as usize + 1)
            && start <= byte
        {
            (self.line, self.byte, self.column) = (self.line + 1, start, 0);
        }

        let (_, end) = self
            .index
            .line_range(self.line as usize)
            .expect("the line reached is in the text");
        let counted = byte.min(end);

        if self.byte < counted {
            self.column += jaic::source::utf16_len(&self.text[self.byte..counted]);
        }

        self.byte = byte;
        Ok((self.line, self.column))
    }
}

#[cfg(test)]
mod tests {
    use super::Positions;
    use crate::position::LineIndex;

    #[test]
    fn positions_in_order_are_the_index_positions() {
        let text = "a é\r\nßx 😀 y\n\n  zz\r\n";
        let index = LineIndex::new(text);
        let mut positions = Positions::new(text, &index);
        let bytes: Vec<usize> = (0..=text.len())
            .filter(|&b| text.is_char_boundary(b))
            .collect();

        // In order, with repeats, and after a step back.
        for &byte in bytes.iter().chain(&bytes[2..]).chain(&[2, 2, 0]) {
            let expected = index.position(text, byte).unwrap();

            assert_eq!(
                positions.at(byte).unwrap(),
                (expected.line, expected.character),
                "at {byte}"
            );
        }

        assert!(positions.at(3).is_err(), "inside `é`");
    }
}
