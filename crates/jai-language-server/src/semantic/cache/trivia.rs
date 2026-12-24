//! An edit of white space and comments only: the kept compile takes it by moving its spans.
use jaic::lexer::{Tok, lex_with_trivia};
use jaic::source::FileId;

/// Where the offsets of a text are in one that has the same tokens: what
/// `Compiler::ide_rebase_file` moves a file's spans by.
pub(super) struct Trivia {
    /// Each token's start and end in the two texts, the end of the file included.
    tokens: Vec<((u32, u32), (u32, u32))>,
}

/// A text's tokens, and each comment a tool reads as settings (`jailint:`) with the number of
/// tokens before it.
struct Read<'a> {
    tokens: Vec<(u32, u32)>,
    settings: Vec<(&'a str, usize)>,
}

fn read(text: &str) -> Option<Read<'_>> {
    let (tokens, comments, errors) = lex_with_trivia(FileId(0), text);

    if !errors.is_empty() {
        return None;
    }

    let tokens = tokens.into_parts().0;
    let tokens: Vec<(u32, u32)> = tokens
        .iter()
        .map(|t| match t.tok {
            Tok::Eof => (text.len() as u32, text.len() as u32),
            _ => (t.span.start, t.span.end),
        })
        .collect();
    let settings = comments
        .iter()
        .filter_map(|c| {
            let comment = text.get(c.span.start as usize..c.span.end as usize)?;
            let before = tokens.partition_point(|t| t.1 <= c.span.start);

            comment.contains("jailint:").then_some((comment, before))
        })
        .collect();

    Some(Read {
        tokens,
        settings,
    })
}

impl Trivia {
    /// The edit from `old` to `new`, when both parse, hold the same tokens and settings
    /// comments, and tokens written against each other still are. `None` otherwise: an unclosed
    /// comment that takes in code, code typed or taken out, a text the parser had to recover in
    /// (where it picks up again depends on the lines).
    pub(super) fn between(old: &str, new: &str) -> Option<Self> {
        let (before, after) = (read(old)?, read(new)?);

        if before.tokens.len() != after.tokens.len() || before.settings != after.settings {
            return None;
        }

        let tokens: Vec<_> = before.tokens.into_iter().zip(after.tokens).collect();
        let changed = |&((a, b), (c, d)): &((u32, u32), (u32, u32))| {
            old.as_bytes()[a as usize..b as usize] != new.as_bytes()[c as usize..d as usize]
        };

        if tokens.iter().any(changed)
            || tokens
                .windows(2)
                .any(|w| w[0].0.1 == w[1].0.0 && w[0].1.1 != w[1].1.0)
        {
            return None;
        }

        if [old, new]
            .iter()
            .any(|text| jaic::parser::parse_file(FileId(0), text).is_err())
        {
            return None;
        }

        Some(Self {
            tokens,
        })
    }

    /// Where `offset` of the old text is in the new one.
    pub(super) fn to_new(&self, offset: u32) -> u32 {
        let after = self.tokens.partition_point(|t| t.0.0 <= offset);
        let Some(((start, end), (new_start, new_end))) =
            after.checked_sub(1).map(|at| self.tokens[at])
        else {
            return self.tokens.first().map_or(offset, |t| offset.min(t.1.0));
        };

        if offset <= end {
            return new_start + (offset - start);
        }

        let next = self.tokens.get(after).map_or(u32::MAX, |t| t.1.0);

        (new_end + (offset - end)).min(next)
    }

    /// The first token at or after `offset` of the old text, as its start in both texts.
    pub(super) fn token_from(&self, offset: u32) -> Option<(u32, u32)> {
        let at = self.tokens.partition_point(|t| t.0.0 < offset);

        self.tokens.get(at).map(|t| (t.0.0, t.1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_white_space_and_comments_move_offsets() {
        let old = "a :: 1;\nb :: 2;\n";
        let new = "a :: 1; // one\n\n/* two */ b :: 2;\n";
        let edit = Trivia::between(old, new).unwrap();

        assert_eq!(edit.to_new(0), 0);
        assert_eq!(edit.to_new(7), 7);
        assert_eq!(edit.to_new(8) as usize, new.find("b ::").unwrap());
        assert_eq!(edit.to_new(old.len() as u32) as usize, new.len());

        for changed in [
            "a :: 1;\nb :: 3;\n",
            "a :: 1;\n/*\nb :: 2;\n",
            "a :: 1;\n// b :: 2;\n",
            "a :: 1;\n// jailint: platforms(linux)\nb :: 2;\n",
        ] {
            assert!(Trivia::between(old, changed).is_none(), "{changed}");
        }

        assert!(Trivia::between("a :: (\n", "a :: (\n\n").is_none());
    }
}
