//! The semantic tokens and type hints of each open document, kept past the compile they came
//! from.
//!
//! The cache keeps a couple of large compiles. With more programs than that on screen, every
//! request for one of the others lacked its compile: it was answered from the syntax alone and
//! wanted a compile, the compile pushed another program's out and asked the editor to fetch
//! its tokens again, and that program's answer lacked its compile in turn. The editor kept
//! redrawing every file between the two answers. Now a document's answers made from a compile
//! of its program answer while that compile is out of the cache: with nothing changed since,
//! as they are; after a change elsewhere, until the compile the request then asks for is in.
use std::collections::BTreeMap;
use std::sync::Arc;

use super::Session;
use crate::semantic::DocMap;
use crate::{DocumentUri, InlayHint, Range, SemanticToken, TextEdit};

/// Type hint answers kept per document: one per range the editor showed.
const KEPT_HINT_RANGES: usize = 8;

/// Documents whose answers are kept, open or recently closed (a document dragged to another
/// window is closed and opened again).
const KEPT_DOCUMENTS: usize = 64;

/// What a document's last answers from its own program's compile were.
#[derive(Default)]
pub(crate) struct KeptDecorations {
    by_document: BTreeMap<DocumentUri, Kept>,
    good_hints: BTreeMap<DocumentUri, GoodHints>,
}

/// The type hints a document had the last time its text parsed, as byte offsets in that text.
struct GoodHints {
    text: Arc<str>,
    ranges: Vec<(Range, Vec<(usize, InlayHint)>)>,
}

struct Kept {
    /// The inputs they were made from (`Session::semantic_revision`).
    revision: u64,
    /// The document's text they are about: they answer only for it.
    text: u64,
    tokens: Option<Vec<SemanticToken>>,
    hints: Vec<(Range, Vec<InlayHint>)>,
}

/// How a kept answer stands against the inputs now.
enum Fit {
    /// Made from these inputs.
    Current,
    /// Made before another file changed: right until the compile it asks for is in.
    Older,
}

impl KeptDecorations {
    /// The answers kept for `uri` that are about `text`.
    fn about(&self, uri: &DocumentUri, text: u64, revision: u64) -> Option<(&Kept, Fit)> {
        let kept = self.by_document.get(uri).filter(|k| k.text == text)?;
        let fit = if kept.revision == revision {
            Fit::Current
        } else {
            Fit::Older
        };

        Some((kept, fit))
    }

    /// The entry for answers about `text` made from the inputs of `revision`.
    fn entry(&mut self, uri: &DocumentUri, text: u64, revision: u64) -> &mut Kept {
        if !self.by_document.contains_key(uri) && self.by_document.len() >= KEPT_DOCUMENTS {
            self.by_document.pop_first();
        }

        let kept = self.by_document.entry(uri.clone()).or_insert_with(|| Kept {
            revision,
            text,
            tokens: None,
            hints: Vec::new(),
        });

        if kept.revision != revision || kept.text != text {
            *kept = Kept {
                revision,
                text,
                tokens: None,
                hints: Vec::new(),
            };
        }

        kept
    }
}

impl Session {
    /// Whether answers about `uri` would now come from no compile of its program as it stands:
    /// requests may not compile and the cache holds none for these inputs. Only then is a kept
    /// answer worth more than a new one.
    fn decorations_lack_compile(&self, uri: &DocumentUri) -> bool {
        !self.may_compile() && !self.holds_compile(uri)
    }

    /// A kept answer about `uri` as it is now, by `pick`, when its compile is gone. One made
    /// before another file changed also asks for the compile that brings it up to date.
    fn kept<T>(&self, uri: &DocumentUri, pick: impl FnOnce(&Kept) -> Option<T>) -> Option<T> {
        if !self.decorations_lack_compile(uri) {
            return None;
        }

        let doc = self.document(uri).ok()?;
        let kept = self.kept_decorations.borrow();
        let (kept, fit) = kept.about(uri, doc.key.0, self.semantic_revision())?;
        let answer = pick(kept)?;

        if matches!(fit, Fit::Older) {
            self.want_compile(uri, &doc.text);
        }

        Some(answer)
    }

    /// Keeps an answer about `uri`, by `store`, when it came from a compile of its program as
    /// it stands.
    fn keep(&self, uri: &DocumentUri, store: impl FnOnce(&mut Kept)) {
        if !self.holds_compile(uri) {
            return;
        }

        let Ok(doc) = self.document(uri) else {
            return;
        };
        let text = doc.key.0;
        let revision = self.semantic_revision();

        store(
            self.kept_decorations
                .borrow_mut()
                .entry(uri, text, revision),
        );
    }

    /// The tokens kept for `uri` (see `kept`).
    pub(crate) fn kept_tokens(&self, uri: &DocumentUri) -> Option<Vec<SemanticToken>> {
        self.kept(uri, |kept| kept.tokens.clone())
    }

    /// Keeps `tokens` for `uri` (see `keep`).
    pub(crate) fn keep_tokens(&self, uri: &DocumentUri, tokens: &[SemanticToken]) {
        self.keep(uri, |kept| kept.tokens = Some(tokens.to_vec()));
    }

    /// The type hints kept for `range` of `uri` (see `kept`).
    pub(crate) fn kept_hints(&self, uri: &DocumentUri, range: Range) -> Option<Vec<InlayHint>> {
        self.kept(uri, |kept| {
            kept.hints
                .iter()
                .find(|(r, _)| *r == range)
                .map(|(_, hints)| hints.clone())
        })
    }

    /// Keeps the type hints of `range` of `uri` (see `keep`).
    pub(crate) fn keep_hints(&self, uri: &DocumentUri, range: Range, hints: &[InlayHint]) {
        self.keep(uri, |kept| {
            kept.hints.retain(|(r, _)| *r != range);

            if kept.hints.len() >= KEPT_HINT_RANGES {
                kept.hints.remove(0);
            }

            kept.hints.push((range, hints.to_vec()));
        });
    }
}

impl Session {
    /// The hints of the last text of `uri` that parsed, moved to where its text is now, for
    /// `range`. While the text has a syntax error its check says nothing of the declarations
    /// around the edit, so hints change only when the text parses again. A hint inside the
    /// edited stretch has no place in the new text and goes.
    pub(crate) fn hints_of_last_parse(
        &self,
        uri: &DocumentUri,
        range: Range,
    ) -> Option<Vec<InlayHint>> {
        let doc = self.document(uri).ok()?;

        if doc.ide_syntax().strict() {
            return None;
        }

        let kept = self.kept_decorations.borrow();
        let good = kept.good_hints.get(uri)?;
        let (_, hints) = good.ranges.iter().find(|(r, _)| *r == range)?;
        let shift = DocMap::between(good.text.as_bytes(), doc.text.as_bytes());
        let mut moved = Vec::new();

        for (at, hint) in hints {
            let Some(at) = shift.to_doc(*at, crate::semantic::Bias::After) else {
                continue;
            };
            let Ok(position) = doc.index.position(&doc.text, at) else {
                continue;
            };

            // The edit a hint offers is an insertion where the hint is shown.
            let text_edit = hint.text_edit.as_ref().map(|edit| TextEdit {
                range: Range {
                    start: position,
                    end: position,
                },
                new_text: edit.new_text.clone(),
            });

            moved.push(InlayHint {
                position,
                text_edit,
                ..hint.clone()
            });
        }

        Some(moved)
    }

    /// Remembers the hints of `range` of `uri` while its text parses (see `hints_of_last_parse`).
    pub(crate) fn remember_hints_of_parse(
        &self,
        uri: &DocumentUri,
        range: Range,
        hints: &[InlayHint],
    ) {
        let Ok(doc) = self.document(uri) else {
            return;
        };

        if !doc.ide_syntax().strict() || !self.holds_compile(uri) {
            return;
        }

        let at = hints
            .iter()
            .map(|h| (doc.index.byte(&doc.text, h.position), h.clone()))
            .collect();
        let mut kept = self.kept_decorations.borrow_mut();
        let good = kept
            .good_hints
            .entry(uri.clone())
            .or_insert_with(|| GoodHints {
                text: doc.text.clone(),
                ranges: Vec::new(),
            });

        // Ranges asked of another text are about it, not this one.
        if *good.text != *doc.text {
            good.text = doc.text.clone();
            good.ranges.clear();
        }

        good.ranges.retain(|(r, _)| *r != range);

        if good.ranges.len() >= KEPT_HINT_RANGES {
            good.ranges.remove(0);
        }

        good.ranges.push((range, at));
    }
}
