//! Edits that change only what differs.
//!
//! A fix often rewrites a whole statement and keeps most of its text: the editor then loses the
//! cursor, folds and selections inside it, and undoing the fix puts the cursor at the top of the
//! file. [`minimize`] splits each edit of an action into the pieces that really change, so the
//! text between them is never part of an edit.
use crate::model::TextEdit;
use crate::position::LineIndex;

/// The largest number of token pairs compared for one edit; a bigger edit is only trimmed at
/// both ends.
const LIMIT: usize = 400_000;

/// Unchanged text shorter than this between two changes joins them into one.
const JOIN: usize = 4;

/// `edits` (made against `text`) as edits that replace only the parts that differ. An edit that
/// cannot be placed in `text` stays as it is.
///
/// ```text
/// replace `if x == {\n case 1; run();\n}` with `if x == 1 {\n run();\n}`
///   -> replace `{\n case 1; ` with `1 {\n `
/// ```
pub(crate) fn minimize(text: &str, index: &LineIndex, edits: Vec<TextEdit>) -> Vec<TextEdit> {
    let mut out = Vec::with_capacity(edits.len());

    for edit in edits {
        let (a, b) = (
            index.byte(text, edit.range.start),
            index.byte(text, edit.range.end),
        );
        let Some(old) = text.get(a..b).filter(|_| a <= b) else {
            out.push(edit);
            continue;
        };
        let hunks = diff(old, &edit.new_text);
        let placed: Option<Vec<TextEdit>> = hunks
            .iter()
            .map(|h| {
                Some(TextEdit {
                    range: crate::Range {
                        start: index.position(text, a + h.old.0).ok()?,
                        end: index.position(text, a + h.old.1).ok()?,
                    },
                    new_text: edit.new_text[h.new.0..h.new.1].to_string(),
                })
            })
            .collect();

        match placed {
            Some(pieces) => out.extend(pieces),
            None => out.push(edit),
        }
    }

    out
}

/// One changed run: byte ranges in the old and in the new text.
#[derive(Debug, PartialEq)]
struct Hunk {
    old: (usize, usize),
    new: (usize, usize),
}

/// Words, runs of blanks and single other characters, as byte ranges.
fn tokens(text: &str) -> Vec<(usize, usize)> {
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Word,
        Blank,
        Other,
    }

    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            Class::Word
        } else if c == ' ' || c == '\t' {
            Class::Blank
        } else {
            Class::Other
        }
    };
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut last = Class::Other;

    for (i, c) in text.char_indices() {
        let now = class(c);

        match out.last_mut() {
            Some(t) if now == last && now != Class::Other => t.1 = i + c.len_utf8(),
            _ => out.push((i, i + c.len_utf8())),
        }

        last = now;
    }

    out
}

/// The changed runs between `old` and `new`, in order.
fn diff(old: &str, new: &str) -> Vec<Hunk> {
    if old == new {
        return Vec::new();
    }

    let (a, b) = (tokens(old), tokens(new));
    let same = |i: usize, j: usize| old[a[i].0..a[i].1] == new[b[j].0..b[j].1];
    let limit = a.len().min(b.len());
    let head = (0..limit).take_while(|&i| same(i, i)).count();
    let tail = (0..limit - head)
        .take_while(|&k| same(a.len() - 1 - k, b.len() - 1 - k))
        .count();
    let (n, m) = (a.len() - head - tail, b.len() - head - tail);
    // Pairs of matched tokens (old index, new index), in order.
    let mut matched: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();

    if n * m <= LIMIT {
        // Longest common subsequence of the middle, by dynamic programming from the end.
        let width = m + 1;
        let mut len = vec![0u32; (n + 1) * width];

        for i in (0..n).rev() {
            for j in (0..m).rev() {
                len[i * width + j] = if same(head + i, head + j) {
                    len[(i + 1) * width + j + 1] + 1
                } else {
                    len[(i + 1) * width + j].max(len[i * width + j + 1])
                };
            }
        }

        let (mut i, mut j) = (0, 0);

        for _ in 0..n + m {
            if i >= n || j >= m {
                break;
            }

            if same(head + i, head + j) {
                matched.push((head + i, head + j));
                i += 1;
                j += 1;
            } else if len[(i + 1) * width + j] >= len[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }

    matched.extend((0..tail).map(|k| (a.len() - tail + k, b.len() - tail + k)));

    // The gaps between matched tokens are the changes.
    let start_of = |t: &[(usize, usize)], k: usize, end: usize| t.get(k).map_or(end, |x| x.0);
    let mut hunks: Vec<Hunk> = Vec::new();
    let (mut ai, mut bi) = (0, 0);

    for &(i, j) in matched.iter().chain(std::iter::once(&(a.len(), b.len()))) {
        if i > ai || j > bi {
            let hunk = Hunk {
                old: (start_of(&a, ai, old.len()), start_of(&a, i, old.len())),
                new: (start_of(&b, bi, new.len()), start_of(&b, j, new.len())),
            };

            // Keep the text between two changes out of them, unless it is too short to matter.
            match hunks.last_mut() {
                Some(prev) if hunk.old.0 - prev.old.1 < JOIN => {
                    prev.old.1 = hunk.old.1;
                    prev.new.1 = hunk.new.1;
                }
                _ => hunks.push(hunk),
            }
        }

        ai = i + 1;
        bi = j + 1;
    }

    hunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &str, new: &str) -> (String, Vec<(String, String)>) {
        let hunks = diff(old, new);
        let mut out = old.to_string();

        for h in hunks.iter().rev() {
            out.replace_range(h.old.0..h.old.1, &new[h.new.0..h.new.1]);
        }

        let shown = hunks
            .iter()
            .map(|h| (old[h.old.0..h.old.1].into(), new[h.new.0..h.new.1].into()))
            .collect();

        (out, shown)
    }

    #[test]
    fn equal_texts_have_no_change() {
        assert!(diff("a b", "a b").is_empty());
    }

    #[test]
    fn a_replaced_word_is_the_only_change() {
        let (out, hunks) = apply("if a and b {", "if a && b {");

        assert_eq!(out, "if a && b {");
        assert_eq!(hunks, [("and".into(), "&&".into())]);
    }

    #[test]
    fn the_body_of_a_rewritten_statement_is_not_part_of_the_edit() {
        let old = "if mode == {\n    case .VERBOSE; print(\"loud\\n\");\n}";
        let new = "if mode == .VERBOSE {\n    print(\"loud\\n\");\n}";
        let (out, hunks) = apply(old, new);

        assert_eq!(out, new);
        assert!(
            hunks
                .iter()
                .all(|(o, n)| !o.contains("print") && !n.contains("print"))
        );
        assert!(
            hunks.iter().map(|(o, _)| o.len()).sum::<usize>() < 25,
            "{hunks:?}"
        );
    }

    #[test]
    fn inserts_and_deletes_are_whole_runs() {
        assert_eq!(apply("", "abc").1, [(String::new(), "abc".to_string())]);
        assert_eq!(apply("abc", "").1, [("abc".to_string(), String::new())]);
        assert_eq!(apply("é x", "é y").0, "é y");
    }

    #[test]
    fn a_very_large_edit_is_trimmed_at_both_ends() {
        let old = format!("a {} z", "q ".repeat(2000));
        let new = format!("b {} y", "r ".repeat(2000));

        assert_eq!(apply(&old, &new).0, new);
    }
}
