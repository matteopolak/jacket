//! Lexing an edited text from the lexing of the text before it: the lines the edit touches are
//! lexed again, and the tokens and comments before and after them are the old ones, the later
//! ones moved by how much the text grew.
use super::scan::Lexer;
use super::{Comment, Tok, Token, TokenList};
use crate::source::FileId;

/// The number of literal values a lexing may hold beyond the tokens that point at them, before
/// the garbage the relexings leave (the values of the tokens they replaced) is cleared by lexing
/// the whole text.
const SPARE_LITERALS: usize = 1024;

/// Where a relexing replaced tokens: the old tokens `first..old_next` became the new tokens
/// `first..new_next`, the ones before are the same, and the ones from `old_next` on are the same
/// but moved `growth` bytes (and `new_next - old_next` places in the list).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splice {
    pub first: usize,
    pub old_next: usize,
    pub new_next: usize,
    pub growth: i64,
}

/// What [`relex`] made.
pub struct Relexed {
    /// The tokens, with the end marker.
    pub tokens: TokenList,
    pub comments: Vec<Comment>,
    pub splice: Splice,
}

/// The tokens (with the end marker) and the comments of `new`, made from those of `old`, the
/// lexing of `old_text`, when both lex without error: `None` otherwise, or when the lines the
/// edit touches cannot be told apart from what is around them (a multi-line token or comment is
/// moved over, see below), and the whole text is to be lexed.
///
/// The edit is the bytes between the longest common prefix and suffix of the two texts. The
/// lexing starts at the start of the line it begins in and ends at the start of the line after
/// the one it ends in (a line comment cannot reach past that, and a token that starts there is
/// lexed the same on its own as in the whole text): a token or comment that crosses either
/// place moves it out to its own end, so lexing starts and stops between tokens.
pub fn relex(
    file: FileId,
    old: &TokenList,
    comments: &[Comment],
    old_text: &str,
    new: &str,
) -> Option<Relexed> {
    let (before, after) = (old_text.as_bytes(), new.as_bytes());
    let end_marker = old.last().filter(|t| t.tok == Tok::Eof)?;
    let tokens = &old[..old.len() - 1];
    let front = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let back = before[front..]
        .iter()
        .rev()
        .zip(after[front..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let changed_end = before.len() - back;
    let growth = after.len() as i64 - before.len() as i64;
    // Where lexing starts in the text: the line the edit begins in, or the start of the token
    // or comment that holds that place.
    let mut start = before[..front]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |at| at + 1);

    while let Some(from) = crossing(tokens, comments, start) {
        start = from;
    }

    // Where it stops: the start of the line after the one the edit ends in.
    let mut stop = line_after(before, changed_end);

    while let Some(to) = crossing_end(tokens, comments, stop) {
        stop = line_after(before, to);
    }

    let new_stop = usize::try_from(stop as i64 + growth).ok()?;

    if new_stop < start || new_stop > after.len() || start > before.len() {
        return None;
    }

    let first = tokens.partition_point(|t| (t.span.start as usize) < start);
    let next = tokens.partition_point(|t| (t.span.start as usize) < stop);
    let mut lx = Lexer::within(file, new, start..new_stop, (new_stop - start) / 3 + 16);

    lx.comments = Some(Vec::new());
    // Whether a line break lies between the token before and where lexing starts.
    lx.set_newline(
        first
            .checked_sub(1)
            .is_none_or(|i| before[tokens[i].span.end as usize..start].contains(&b'\n')),
    );

    if !lx.recover().is_empty() {
        return None;
    }

    let made_comments = lx.comments.take().unwrap_or_default();
    let (mut made, literals) = lx.finish().into_parts();

    // The end marker of the part is not the text's.
    if made.last().is_some_and(|t| t.tok == Tok::Eof) {
        made.pop();
    }

    let moved = |token: &Token| {
        let mut token = *token;

        token.span.start = (i64::from(token.span.start) + growth) as u32;
        token.span.end = (i64::from(token.span.end) + growth) as u32;
        token
    };
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len() + made.len());

    out.extend_from_slice(&tokens[..first]);

    let at = out.len();

    out.extend_from_slice(&made);
    out.extend(tokens[next..].iter().map(moved));
    let mut end = moved(end_marker);

    // No token after the part: whether a line break comes after the last one is the part's.
    if next == tokens.len() {
        end.newline_before = out
            .last()
            .is_none_or(|last| after[last.span.end as usize..].contains(&b'\n'));
    }

    out.push(end);

    let mut list_literals = old.literals().clone();

    list_literals.append(literals, &mut out[at..at + made.len()]);

    if list_literals
        .lens()
        .iter()
        .map(|&n| n as usize)
        .sum::<usize>()
        > out.len() + SPARE_LITERALS
    {
        return None;
    }

    let mut all_comments: Vec<Comment> = comments
        .iter()
        .filter(|c| (c.span.start as usize) < start)
        .copied()
        .collect();

    all_comments.extend(made_comments);
    all_comments.extend(
        comments
            .iter()
            .filter(|c| (c.span.start as usize) >= stop)
            .map(|c| {
                let mut moved = *c;

                moved.span.start = (i64::from(c.span.start) + growth) as u32;
                moved.span.end = (i64::from(c.span.end) + growth) as u32;
                moved
            }),
    );

    Some(Relexed {
        tokens: TokenList::from_parts(out, list_literals),
        comments: all_comments,
        splice: Splice {
            first,
            old_next: next,
            new_next: at + made.len(),
            growth,
        },
    })
}

/// The start of the line after the one holding byte `at` (the end of the text when it is the last).
fn line_after(text: &[u8], at: usize) -> usize {
    text[at.min(text.len())..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |n| at + n + 1)
}

/// The start of the token or comment that has byte `at` strictly inside it, if there is one.
fn crossing(tokens: &[Token], comments: &[Comment], at: usize) -> Option<usize> {
    let held = tokens.partition_point(|t| (t.span.start as usize) < at);
    let token = held
        .checked_sub(1)
        .map(|i| &tokens[i])
        .filter(|t| t.span.end as usize > at)
        .map(|t| t.span.start as usize);
    let held = comments.partition_point(|c| (c.span.start as usize) < at);
    let comment = held
        .checked_sub(1)
        .map(|i| &comments[i])
        .filter(|c| c.span.end as usize > at)
        .map(|c| c.span.start as usize);

    token.into_iter().chain(comment).min()
}

/// The end of the token or comment that has byte `at` strictly inside it (or its first byte
/// before `at` is the line break the lexing was to stop at), if there is one.
fn crossing_end(tokens: &[Token], comments: &[Comment], at: usize) -> Option<usize> {
    let held = tokens.partition_point(|t| (t.span.start as usize) < at);
    let token = held
        .checked_sub(1)
        .map(|i| &tokens[i])
        .filter(|t| t.span.end as usize > at)
        .map(|t| t.span.end as usize);
    let held = comments.partition_point(|c| (c.span.start as usize) < at);
    let comment = held
        .checked_sub(1)
        .map(|i| &comments[i])
        .filter(|c| c.span.end as usize > at)
        .map(|c| c.span.end as usize);

    token.into_iter().chain(comment).max()
}
