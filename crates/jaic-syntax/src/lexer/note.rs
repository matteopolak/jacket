//! Where a note ends, and the quoted text it may hold, which reads as a string literal does.

/// The offset just past the closing quote of a string whose body starts at `at`.
pub(super) fn skip_string(src: &[u8], at: usize) -> usize {
    skip_quoted(src, at, |_| false)
}

/// Where the quoted text that starts at `at`, just past its `"`, is left: at the closing quote,
/// at the first byte that `stops` it, or at the end of `src`. A backslash keeps the byte after it
/// from closing the text, but not from stopping it.
fn skip_quoted(src: &[u8], mut at: usize, stops: impl Fn(u8) -> bool) -> usize {
    while at < src.len() && src[at] != b'"' && !stops(src[at]) {
        if src[at] == b'\\' && src.get(at + 1).is_some_and(|&b| !stops(b)) {
            at += 1;
        }

        at += 1;
    }

    at
}

/// What `note_end` found still open where the note ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenInNote {
    /// A `(`, `[` or `{` that its line does not close.
    Bracket,
    /// A `"` outside every bracket, where whitespace ends the note and so the quoted text.
    Quote,
    /// A `"` inside a bracket, which its line does not close.
    GroupedQuote,
}

/// Where the text of a note ends, given the position just after its `@`. The text stops at
/// whitespace and at a `)`, `]` or `}` that closes nothing the note opened (`,` and `;` are part of the text). A `(`,
/// `[` or `{` starts a group that runs, spaces included, to its closer. Quoted text is one piece,
/// read as in a string literal, whatever brackets it holds.
/// `Err` carries where the scan gave up and what was open there.
pub(super) fn note_end(src: &[u8], from: usize) -> Result<usize, (usize, OpenInNote)> {
    let mut closers: Vec<u8> = Vec::new();
    let mut at = from;

    while at < src.len() {
        let b = src[at];

        if closers.is_empty() {
            if b.is_ascii_whitespace() || matches!(b, b')' | b']' | b'}') {
                break;
            }
        } else if b == b'\n' {
            return Err((at, OpenInNote::Bracket));
        }

        match b {
            b'(' => closers.push(b')'),
            b'[' => closers.push(b']'),
            b'{' => closers.push(b'}'),
            // A closer ends the innermost group of its kind, and any group opened inside it
            // (`@a(.{x=1,)`); one that matches nothing open is plain text.
            b')' | b']' | b'}' => {
                if let Some(i) = closers.iter().rposition(|&c| c == b) {
                    closers.truncate(i);
                }
            }
            b'"' => {
                let grouped = !closers.is_empty();

                at = skip_quoted(src, at + 1, |b| {
                    b == b'\n' || (!grouped && b.is_ascii_whitespace())
                });

                if src.get(at) != Some(&b'"') {
                    let open = if grouped {
                        OpenInNote::GroupedQuote
                    } else {
                        OpenInNote::Quote
                    };

                    return Err((at, open));
                }
            }
            _ => {}
        }

        at += 1;
    }

    if closers.is_empty() {
        Ok(at)
    } else {
        Err((at, OpenInNote::Bracket))
    }
}
