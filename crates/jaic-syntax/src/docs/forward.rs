//! Docs forwarded through aliases: `hello :: Impl.hello;` with no comment of its own shows the
//! docs of what it names. The rule lives here and nothing else decides it: the language server
//! and `jaic -doc_comments` both ask [`docs_site`] where a declaration's docs are, and only
//! differ in how they find what a path names (the type checker, or the library's own files).
use std::sync::Arc;

use super::{P, Tok, trivia, valid};
use crate::lexer::{Lexed, Token};
use crate::source::FileId;

/// How many aliases are followed before giving up, so a cycle ends.
const MAX_HOPS: usize = 8;

/// What a path names, for [`docs_site`]. `F` identifies a file.
pub trait Resolver<F> {
    /// The text of `file`.
    fn text(&mut self, file: &F) -> Option<Arc<str>>;

    /// The declaration the names `path` lead to from the declaration at `at` of `file`: its file
    /// and the offset of its name.
    fn resolve(&mut self, file: &F, at: usize, path: &[String]) -> Option<(F, usize)>;
}

/// The names of what the constant declared at `at` only renames (`Impl.hello` for
/// `hello :: Impl.hello;`), or `None` when it is anything else.
///
/// `at` starts a token (a declaration's name does), so lexing from there finds the tokens the
/// whole file's lexing has: the few bytes after the name decide, where lexing the file costs
/// milliseconds per megabyte the first time a text is asked about.
pub fn alias_target(text: &str, at: usize) -> Option<Vec<String>> {
    if !valid(text, at) {
        return None;
    }

    let mut end = (at + WINDOW).min(text.len());

    while !text.is_char_boundary(end) {
        end += 1;
    }

    let lexed = Lexed::new(FileId(0), &text[at..end]);
    // A token is certain when it ends before the first error and, in a window that cuts the
    // text, before the cut (a name there may go on).
    let mut certain = lexed.errors.iter().map(|e| e.span.start as usize).min();

    if end < text.len() {
        certain = Some(certain.map_or(end - at, |c| c.min(end - at)));
    }

    if let Some(found) = alias_in(&lexed.tokens, 0, 0, certain) {
        return found;
    }

    let t = trivia(text);
    let first = t.tokens.partition_point(|k| (k.span.start as usize) < at);

    alias_in(&t.tokens, first, at, None).flatten()
}

/// How many bytes after a declared name are lexed first to tell whether it is an alias.
const WINDOW: usize = 256;

/// [`alias_target`] read from `tokens`, whose token `first` should be the name, at `at`: `None`
/// when a token it needs does not end before `certain`.
fn alias_in(
    tokens: &[Token],
    first: usize,
    at: usize,
    certain: Option<usize>,
) -> Option<Option<Vec<String>>> {
    let get = |i: usize| {
        tokens
            .get(i)
            .filter(|t| certain.is_none_or(|c| (t.span.end as usize) < c))
    };
    let name = get(first)?;

    if name.span.start as usize != at || !matches!(name.tok, Tok::Ident(_)) {
        return Some(None);
    }

    if get(first + 1)?.tok != Tok::Punct(P::ColonColon) {
        return Some(None);
    }

    let mut path = Vec::new();
    let mut i = first + 2;

    loop {
        let Tok::Ident(part) = &get(i)?.tok else {
            return Some(None);
        };

        path.push(part.as_str().to_owned());

        match &get(i + 1)?.tok {
            Tok::Punct(P::Dot) => i += 2,
            Tok::Punct(P::Semi) => return Some(Some(path)),
            _ => return Some(None),
        }
    }
}

/// Where the docs of the declaration at `at` of `file` are written: there when it has docs of its
/// own, else at what it renames (and so on along a chain of aliases), else there all the same.
pub fn docs_site<F: Clone + PartialEq>(
    resolver: &mut dyn Resolver<F>,
    file: F,
    at: usize,
) -> (F, usize) {
    let start = (file.clone(), at);
    let (mut file, mut at) = (file, at);

    for hop in 0..MAX_HOPS {
        let Some(text) = resolver.text(&file) else {
            break;
        };

        let alias = alias_target(&text, at);

        // A declaration that renames nothing has its docs where it is or none: the start
        // either way, so its comments need no reading.
        if hop == 0 && alias.is_none() {
            break;
        }

        super::share(&text);

        if super::declaration(&text, at).is_some() {
            return (file, at);
        }

        let Some(path) = alias else {
            break;
        };
        let Some(next) = resolver.resolve(&file, at, &path) else {
            break;
        };

        if next == (file.clone(), at) {
            break;
        }

        (file, at) = next;
    }

    start
}
