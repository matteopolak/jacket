//! Incremental recovery uses verified lexical boundaries, never old ASTs or types.
use jaic::source::FileId;

use crate::analysis::Span;

pub(crate) fn mask(text: &str, damage: &[Span]) -> Option<String> {
    if damage.is_empty() {
        return None;
    }

    let mut bytes = text.as_bytes().to_vec();

    for span in damage {
        for byte in &mut bytes[span.start..span.end] {
            if !matches!(*byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
    }

    Some(String::from_utf8(bytes).expect("whole lexical regions lie on UTF-8 boundaries"))
}

/// Where `new` differs from `old`: `start..old_end` of `old` became `start..new_end` of `new`,
/// on character boundaries of both.
fn changed(old: &str, new: &str) -> (usize, usize, usize) {
    let (prefix, suffix) = crate::semantic::common_ends(old.as_bytes(), new.as_bytes());
    let start = old.floor_char_boundary(prefix);
    // The bytes after it are the same in both texts, so its edge is a character's in both.
    let old_end = old.ceil_char_boundary(old.len() - suffix);

    (start, old_end, old_end + new.len() - old.len())
}

/// Whether `new`, which is `old` with one stretch changed, lexes without errors, worked out
/// from `old`'s lexing (`lexed`) and a lex of the changed lines alone. `None` when that cannot
/// tell: `old` has lexical errors, or a token or comment spans the edge of the changed lines.
/// A token never spans a line break outside one, and the lexer looks no further back than the
/// byte before a token, so the lines around lex as they did.
pub(crate) fn lexes_clean(old: &str, lexed: &jaic::lexer::Lexed, new: &str) -> Option<bool> {
    if !lexed.errors.is_empty() {
        return None;
    }

    let (prefix, old_end, new_end) = changed(old, new);
    let start = jaic::source::line_start(old, prefix);
    let end = old[old_end..]
        .find('\n')
        .map_or(old.len(), |n| old_end + n + 1);
    let inside = |at: usize| {
        let token = lexed
            .tokens
            .partition_point(|t| (t.span.start as usize) < at);
        let comment = lexed
            .comments
            .partition_point(|c| (c.span.start as usize) < at);

        token
            .checked_sub(1)
            .is_some_and(|i| lexed.tokens[i].span.end as usize > at)
            || comment
                .checked_sub(1)
                .is_some_and(|i| lexed.comments[i].span.end as usize > at)
    };

    if inside(start) || inside(end) {
        return None;
    }

    let lines = &new[start..end - old_end + new_end];

    Some(jaic::lexer::Lexed::new(FileId(0), lines).errors.is_empty())
}

/// Map old verified opaque regions through the actual changed bytes. If an edited
/// region no longer has the same lexical boundaries, omit just that region until
/// repaired. This cannot expose a declaration that used to be inside a comment.
/// `lexed` is `new`'s.
pub(crate) fn update(
    old: &str,
    new: &str,
    lexed: &jaic::lexer::Lexed,
    previous: &[Span],
) -> Vec<Span> {
    // A text whose every literal and comment closes has no lexical damage to omit. Without this a
    // region that kept growing with the typing (a string closed at its edge) would never match a
    // lexical region of the new text and would stay masked.
    if lexed.errors.is_empty() {
        return Vec::new();
    }

    let old_view = mask(old, previous);
    let mut regions: Vec<Span> =
        jaic::lexer::lexical_regions(FileId(0), old_view.as_deref().unwrap_or(old))
            .unwrap_or_default()
            .into_iter()
            .map(|s| Span::new(s.start as usize, s.end as usize))
            .collect();

    regions.extend_from_slice(previous);
    let (start, old_end, new_end) = changed(old, new);
    let map_start = |byte: usize| {
        if byte <= start {
            byte
        } else if byte >= old_end {
            new_end + byte - old_end
        } else {
            start
        }
    };
    let map_end = |byte: usize| {
        if byte < start {
            byte
        } else if byte >= old_end {
            new_end + byte - old_end
        } else {
            new_end
        }
    };
    let mut damage = Vec::new();

    for region in regions {
        let touched = region.start <= old_end && start <= region.end;
        let was_damaged = previous.contains(&region);

        if !touched && !was_damaged {
            continue;
        }

        let mapped = Span::new(map_start(region.start), map_end(region.end));

        if mapped.start < mapped.end {
            damage.push(mapped);
        }
    }

    joined(damage)
}

/// The same bytes as `spans`, with those that overlap joined: one damaged stretch is one region, and
/// one diagnostic.
fn joined(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|s| (s.start, s.end));
    spans.dedup_by(|next, kept| {
        let overlaps = next.start < kept.end;

        if overlaps {
            kept.end = kept.end.max(next.end);
        }

        overlaps
    });
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(old: &str, new: &str) -> Option<bool> {
        let told = lexes_clean(old, &jaic::lexer::Lexed::new(FileId(0), old), new);

        if let Some(clean) = told {
            assert_eq!(
                clean,
                jaic::lexer::Lexed::new(FileId(0), new).errors.is_empty()
            );
        }

        told
    }

    #[test]
    fn overlapping_damage_is_one_region() {
        let spans = [(4, 9), (0, 5), (0, 2), (9, 12), (20, 21)];
        let spans = spans.map(|(start, end)| Span::new(start, end));

        assert_eq!(
            joined(spans.to_vec()),
            [Span::new(0, 9), Span::new(9, 12), Span::new(20, 21)]
        );
    }

    #[test]
    fn an_edit_is_told_clean_from_its_lines() {
        let old = "a := 1;\n/* one\ntwo */\nb := \"s\";\nc := 2;\n";

        assert_eq!(clean(old, &old.replace("c := 2", "count := 2")), Some(true));
        assert_eq!(clean(old, &old.replace("a := 1", "a := \"1")), Some(false));
        assert_eq!(
            clean(old, &old.replace("a := 1", "a := 1 /* x")),
            Some(false)
        );
        assert_eq!(
            clean(
                old,
                &old.replace("c := 2;\n", "c := 2;\n#string END\nx\nEND\n")
            ),
            Some(true)
        );
        assert_eq!(clean(old, &old.replace("one", "uno")), None);
        assert_eq!(clean(old, &old.replace("\"s\"", "\"t\"")), Some(true));
        assert_eq!(clean("a := \"1;\n", "a := \"12;\n"), None);
    }
}
