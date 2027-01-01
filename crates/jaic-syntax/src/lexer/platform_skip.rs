//! Stepping over the blocks of a file-level `#if` that the platform rules out, as the lexer reads
//! a library file for one target.
use super::Tok;
use super::api::PlatformTarget;
use super::conditions::fold_or;
use super::note::{note_end, skip_string};
use super::punct::P;
use super::scan::Lexer;

/// The bytes `skip_block` acts on: braces, a new line, the start of a string, note or comment, and
/// `#` (a here-string).
static SPECIAL: [bool; 256] = {
    let mut table = [false; 256];

    table[b'{' as usize] = true;
    table[b'}' as usize] = true;
    table[b'\n' as usize] = true;
    table[b'"' as usize] = true;
    table[b'@' as usize] = true;
    table[b'/' as usize] = true;
    table[b'#' as usize] = true;
    table
};

impl Lexer<'_> {
    /// Follows the nesting of braces so a file-level `#if` can be recognized, and steps over
    /// the body of one the platform rules out.
    pub(super) fn track_brace(&mut self, p: P) {
        match p {
            P::DotBrace => {
                self.braces.push(false);
                self.opaque_braces += 1;
            }
            P::RBrace => {
                let picked = self.braces.pop();

                if picked == Some(false) {
                    self.opaque_braces -= 1;
                }

                // The block of an `#if` the platform picked ends: the arms after it are dead.
                self.chain = if picked == Some(true) && self.opaque_braces == 0 {
                    Chain::Picked
                } else {
                    Chain::None
                };
            }
            P::LBrace => {
                let dead = matches!(self.chain, Chain::Else | Chain::Condition);
                let forced = self.forced.take();

                self.chain = Chain::None;

                let decided = if dead && self.opaque_braces == 0 {
                    Some(false)
                } else if self.opaque_braces == 0 {
                    forced.or_else(|| {
                        self.platform
                            .and_then(|target| self.condition_before_brace(target))
                    })
                } else {
                    None
                };

                match decided {
                    Some(false) if self.skip_block() => {
                        if dead {
                            self.chain = Chain::Picked;
                        }
                    }
                    Some(true) => self.braces.push(true),
                    _ => {
                        self.braces.push(false);
                        self.opaque_braces += 1;
                    }
                }
            }
            _ => {}
        }
    }

    /// Follows the arms after a picked `#if` block: `else`, then a `{` or an `#if` and its condition
    /// up to the `{`. Anything else ends the chain.
    pub(super) fn advance_chain(&mut self, tok: Tok) {
        self.chain = match (self.chain, &tok) {
            (Chain::Picked, Tok::Ident(name)) if name.as_str() == "else" => Chain::Else,
            (Chain::Else, Tok::Directive(name)) if name.as_str() == "if" => Chain::Condition,
            (Chain::Else | Chain::Condition, Tok::Punct(P::LBrace)) => self.chain,
            (Chain::Condition, Tok::Punct(P::Semi | P::RBrace)) => Chain::None,
            (Chain::Condition, _) => Chain::Condition,
            _ => Chain::None,
        };
    }

    /// The value of the `#if` condition that ends at the `{` just pushed, when it is only
    /// `OS` and `CPU` tests (`==`, `!=`, `!(..)`, `&&`, `||`, parentheses).
    fn condition_before_brace(&self, target: PlatformTarget) -> Option<bool> {
        let brace = self.out.len().checked_sub(1)?;
        let limit = brace.saturating_sub(64);
        // The latest `#if` in the 64 tokens before the brace.
        let start = self.last_if;

        if start < limit || start >= brace {
            return None;
        }

        let cond = &self.out[start + 1..brace];
        let mut at = 0;
        let value = fold_or(cond, &mut at, target)?;

        (at == cond.len()).then_some(value)
    }

    /// Steps over the rest of a `{` block just pushed, up to its matching `}`, which is pushed.
    /// False (with the position unchanged) when the body holds something this does not
    /// follow exactly as `run` does: a here-string.
    fn skip_block(&mut self) -> bool {
        let src = self.src;
        let mut at = self.at;
        let mut depth = 1usize;
        let mut newline = false;

        while at < src.len() {
            // Most bytes of a block mean nothing here: go on to the next that does.
            at += src[at..]
                .iter()
                .position(|&c| SPECIAL[c as usize])
                .unwrap_or(src.len() - at);

            if at >= src.len() {
                break;
            }

            match src[at] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;

                    if depth == 0 {
                        self.at = at + 1;
                        self.newline = newline;
                        self.push(Tok::Punct(P::RBrace), at);

                        return true;
                    }
                }
                b'\n' => newline = true,
                b'"' => at = skip_string(src, at + 1),
                b'@' => {
                    if src.get(at + 1) == Some(&b'"') {
                        at = skip_string(src, at + 2);
                    } else {
                        at = match note_end(src, at + 1) {
                            Ok(end) | Err((end, _)) => end - 1,
                        };
                    }
                }
                b'/' if src.get(at + 1) == Some(&b'/') => {
                    while at < src.len() && src[at] != b'\n' {
                        at += 1;
                    }

                    continue;
                }
                b'/' if src.get(at + 1) == Some(&b'*') => {
                    at += 2;
                    let mut nesting = 1;

                    while nesting > 0 && at < src.len() {
                        if src[at] == b'/' && src.get(at + 1) == Some(&b'*') {
                            nesting += 1;
                            at += 2;
                        } else if src[at] == b'*' && src.get(at + 1) == Some(&b'/') {
                            nesting -= 1;
                            at += 2;
                        } else {
                            if src[at] == b'\n' {
                                newline = true;
                            }

                            at += 1;
                        }
                    }

                    continue;
                }
                b'#' => {
                    let mut name = at + 1;

                    while matches!(src.get(name), Some(b' ' | b'\t')) {
                        name += 1;
                    }

                    if src[name.min(src.len())..].starts_with(b"string") {
                        return false;
                    }
                }
                _ => {}
            }

            at += 1;
        }

        false
    }
}

/// How far the lexer is into the arms after a picked file-level `#if` block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Chain {
    /// Not after one.
    None,
    /// Just past the `}` of a picked block: an `else` here starts a dead arm.
    Picked,
    /// Just past that `else`: a `{` or `#if` is next.
    Else,
    /// In the condition of a dead `#if`, up to its `{`.
    Condition,
}
