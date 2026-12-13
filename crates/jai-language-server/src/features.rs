//! Editor features built on the compiler's metaprogramming and call facts
//! (`jaic::ide::meta`) and on the syntax layer: expansion hovers and documents, inlay
//! hints, code actions, format strings, references, signature help, folding, code lenses and
//! workspace symbols.
mod actions;
mod formats;
mod hovers;
mod links;
mod navigation;
mod signature;
mod symbols;

use std::path::Path;
use std::sync::Arc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::meta::{IdeCallInfo, IdeExpansion, IdeExpansionKind};
use jaic::parser::ide_facts;

use crate::analysis::Span;
use crate::semantic;
use crate::session::{Session, contains};
use crate::{DocumentUri, Location, Range, TextEdit};

/// URI scheme of expansion documents.
pub(crate) const EXPANSION_SCHEME: &str = "jai-expansion://";

/// Longest inlay hint label.
const HINT_CHARS: usize = 40;

fn kind_name(kind: IdeExpansionKind) -> &'static str {
    match kind {
        IdeExpansionKind::Insert => "insert",
        IdeExpansionKind::Run => "run",
        IdeExpansionKind::If => "if",
        IdeExpansionKind::Macro => "macro",
    }
}

/// `span`, one of the compile's spans of the document `placement` is about, at its place in the
/// document's text now.
fn to_doc(placement: &semantic::Placement, span: jaic::source::Span) -> Option<jaic::source::Span> {
    let (start, end) = placement.to_doc_range(span)?;

    Some(jaic::source::Span {
        file: placement.file,
        start: u32::try_from(start).ok()?,
        end: u32::try_from(end).ok()?,
    })
}

fn span_of(e: &IdeExpansion) -> Span {
    Span::new(e.span.start as usize, e.span.end as usize)
}

/// The directive word at `at` of `text` (`insert` for `#insert`), if one starts there.
fn directive_at(text: &str, at: usize) -> Option<&str> {
    let rest = text.get(at..)?.strip_prefix('#')?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());

    Some(&rest[..end])
}

fn clip(text: &str, chars: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");

    if one_line.chars().count() > chars {
        let cut: String = one_line.chars().take(chars).collect();
        format!("{cut}…")
    } else {
        one_line
    }
}

/// Rename edits grouped by document URI.
pub(crate) type RenameEdits = Vec<(String, Vec<TextEdit>)>;

impl Session {
    /// `query` on the type-checked program of the document `uri`, with where the compile's
    /// spans of the document are in its text now (`semantic::Placement`): every offset the
    /// query asks about and every span it answers with goes through it. The compile may have
    /// replaced procedure bodies since its check, so an edit inside one body is answered as
    /// soon as that body is checked again.
    ///
    /// Where requests may not compile, an older compile answers through the `Shift` to the
    /// text now: the request never waits for a check. With workers the check of the text as it
    /// is now is asked of them even then, at no cost to this thread, and the client is asked to
    /// fetch its answers again once it lands (see `compiles_landed`).
    pub(crate) fn checked<T>(
        &self,
        uri: &DocumentUri,
        query: impl FnOnce(&mut semantic::Analysis, &semantic::Placement) -> T,
    ) -> Option<T> {
        let text = self.document(uri).ok()?.text.clone();
        let mut query = Some(query);
        let mut checking_anew = false;

        let may_compile = self.may_compile();

        if may_compile || self.semantic.borrow().on_workers() {
            let checking = self.semantic.borrow().checking();
            let _compile = (!may_compile).then(|| self.background());
            let found = self.with_semantic(uri, &text, |a, path| {
                let placement = a.placement(a.file(path)?);

                Some(query.take()?(a, &placement))
            });

            if found.is_some() || may_compile {
                return found;
            }

            checking_anew = self.semantic.borrow().checking() != checking;
        }

        let found = self.on_older_compile(uri, &text, |a, path, shift| {
            let mut placement = a.placement(a.file(path)?);

            placement.shift = shift.clone();
            Some(query.take()?(a, &placement))
        });

        if checking_anew && found.is_some() {
            self.answered_older.set(true);
        }

        found
    }

    /// `span` of an open document as a range, if it lies on character boundaries.
    pub(crate) fn range_of(&self, uri: &DocumentUri, span: Span) -> Option<Range> {
        let doc = self.document(uri).ok()?;

        if span.end > doc.text.len() || span.start > span.end {
            return None;
        }

        doc.index.range(&doc.text, span).ok()
    }

    /// A location in any compiled file (an open document's own index when it is open).
    pub(crate) fn location_in(
        &self,
        path: &str,
        text: &Arc<str>,
        start: usize,
        end: usize,
    ) -> Option<Location> {
        let span = Span::new(start, end);

        // Generated code has no file: it is served as a `jai-generated:` document.
        if let Some(label) = path.strip_prefix('<').and_then(|p| p.strip_suffix('>')) {
            return Some(Location {
                uri: self.generated_uri(label, text),
                range: crate::position::LineIndex::new(text)
                    .range(text, span)
                    .ok()?,
            });
        }

        let target = self.client_uri(Path::new(path))?;
        let range = match self.documents.get(&target) {
            Some(open) if open.same_positions(text) => open.index.range(&open.text, span).ok()?,
            _ => crate::position::LineIndex::new(text)
                .range(text, span)
                .ok()?,
        };

        Some(Location {
            uri: target.as_str().into(),
            range,
        })
    }

    /// `location_in` for each of `found` (a path, its text and a byte range), in order. A path is
    /// resolved once and a text is indexed once, however many of `found` are in it. With `only`,
    /// the places in other documents are left out without being converted.
    pub(crate) fn locations_in(
        &self,
        found: Vec<(String, Arc<str>, usize, usize)>,
        only: Option<&DocumentUri>,
    ) -> Vec<Location> {
        let mut uris: HashMap<String, Option<DocumentUri>> = HashMap::default();
        let mut indexes: HashMap<*const u8, crate::position::LineIndex> = HashMap::default();
        let mut out = Vec::with_capacity(found.len());

        for (path, text, start, end) in found {
            if path.starts_with('<') {
                out.extend(
                    self.location_in(&path, &text, start, end)
                        .filter(|l| only.is_none_or(|u| l.uri == u.as_str())),
                );
                continue;
            }

            let Some(target) = uris
                .entry(path)
                .or_insert_with_key(|path| self.client_uri(Path::new(path)))
                .clone()
            else {
                continue;
            };

            if only.is_some_and(|u| *u != target) {
                continue;
            }

            let span = Span::new(start, end);
            let range = match self.documents.get(&target) {
                Some(open) if open.same_positions(&text) => open.index.range(&open.text, span),
                _ => indexes
                    .entry(text.as_ptr())
                    .or_insert_with(|| crate::position::LineIndex::new(&text))
                    .range(&text, span),
            };

            out.extend(range.ok().map(|range| Location {
                uri: target.as_str().into(),
                range,
            }));
        }

        out
    }

    /// The expansions the check recorded in the document, at their spans in its text now.
    fn expansions(&self, uri: &DocumentUri) -> Vec<IdeExpansion> {
        self.checked(uri, |a, placement| {
            placement
                .parts(0..usize::MAX)
                .into_iter()
                .flat_map(|(part, _)| a.compiler.ide_expansions(part))
                .filter_map(|mut e| {
                    e.span = to_doc(placement, e.span)?;
                    Some(e)
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The calls the check recorded in the document, at their spans in its text now.
    fn calls(&self, uri: &DocumentUri) -> Vec<IdeCallInfo> {
        self.checked(uri, |a, placement| {
            let calls: Vec<IdeCallInfo> = placement
                .parts(0..usize::MAX)
                .into_iter()
                .flat_map(|(part, range)| a.compiler.ide_calls(part, range))
                .collect();

            calls
                .into_iter()
                .filter_map(|mut call| {
                    call.span = to_doc(placement, call.span)?;

                    for arg in &mut call.args {
                        arg.span = to_doc(placement, arg.span)?;
                    }

                    for signature in &mut call.signatures {
                        signature.span = a
                            .doc_span(signature.span)
                            .unwrap_or(jaic::source::Span::NONE);
                    }

                    Some(call)
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The expansion a cursor at `byte` is on: the smallest one containing it.
    fn expansion_at(&self, uri: &DocumentUri, byte: usize) -> Option<IdeExpansion> {
        self.expansions(uri)
            .into_iter()
            .filter(|e| contains(span_of(e), byte))
            .min_by_key(|e| e.span.end - e.span.start)
    }
}

/// The open documents over the environment's file system, for resolving links.
struct OpenFiles<'a> {
    session: &'a Session,
}

impl OpenFiles<'_> {
    fn open(&self, path: &Path) -> bool {
        self.session.open_file_uri(path).is_some()
    }
}

impl jaic::sema::FileSystem for OpenFiles<'_> {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.session.environment.as_ref()?.fs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.open(path)
            || self
                .session
                .environment
                .as_ref()
                .is_some_and(|e| e.fs.is_file(path))
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.session
            .environment
            .as_ref()
            .is_some_and(|e| e.fs.is_dir(path))
    }
}

/// Where the names end that a declaration without a written type introduces (`x := 1`, both
/// names of `a, b := f()`), read from the tokens so it holds wherever the text stopped parsing.
fn inferred_name_ends(
    tokens: &[jaic::lexer::Token],
    within: std::ops::Range<usize>,
) -> HashSet<u32> {
    use jaic::lexer::{P, Tok};

    // The names that end in `within`, with the rest of their `a, b :=` after it.
    let from = tokens.partition_point(|t| (t.span.end as usize) < within.start);
    let mut to = tokens.partition_point(|t| (t.span.start as usize) <= within.end);

    while tokens
        .get(to)
        .is_some_and(|t| matches!(t.tok, Tok::Ident(_) | Tok::Punct(P::Comma)))
    {
        to += 1;
    }

    ide_facts::inferred_name_spans(&tokens[from.min(to)..(to + 1).min(tokens.len())])
        .iter()
        .map(|s| s.end)
        .collect()
}

/// A literal argument (a parameter name hint helps there).
fn literal(source: &str) -> bool {
    let s = source.trim_start_matches('-');

    s.starts_with(|c: char| c.is_ascii_digit())
        || s.starts_with('"')
        || matches!(s, "true" | "false" | "null")
        || s.starts_with(jaic::lexicon::spelled::CHAR)
        || (s.starts_with('.') && s[1..].chars().all(jaic::lexicon::is_identifier_char))
}

/// `#insert` at `span` replaced by its code `text`: as statements (through the `;`) in
/// statement position, else as a parenthesized expression.
fn inline_insert(text: &str, span: Span, code: &str) -> Option<(Span, String)> {
    let before = text[..span.start].trim_end();
    let statement = before.is_empty() || before.ends_with([';', '{', '}']);

    if statement {
        let rest = &text[span.end..];
        let semi = rest.trim_start_matches([' ', '\t']);
        let end = if semi.starts_with(';') {
            span.end + (rest.len() - semi.len()) + 1
        } else {
            span.end
        };
        let line_start = jaic::source::line_start(text, span.start);
        let indent: String = text[line_start..span.start]
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let body = jaic::ide::meta::dedent(code.trim_matches('\n'));
        let body = body
            .lines()
            .collect::<Vec<_>>()
            .join(&format!("\n{indent}"));

        return Some((Span::new(span.start, end), body));
    }

    let code = code.trim().trim_end_matches(';').trim();

    if code.is_empty() {
        return None;
    }

    Some((span, format!("({code})")))
}

/// The call whose argument list the cursor at `byte` is in: the `(` offset, the callee chain
/// (`Module.name` → [Module, name]), the argument index, and the name of a `name =` argument.
fn open_call(text: &str, byte: usize) -> Option<(usize, Vec<&str>, usize, Option<String>)> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut commas = 0usize;
    let mut at = byte.min(bytes.len());
    let mut current_start = byte;
    let limit = byte.saturating_sub(4096);

    while at > limit {
        at -= 1;

        match bytes[at] {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
            b'(' => break,
            b'[' | b'{' | b';' => return None,
            b',' if depth == 0 => {
                if commas == 0 {
                    current_start = at + 1;
                }

                commas += 1;
            }
            b'"' => {
                // Skip back over a string literal on this line.
                let line = jaic::source::line_start(text, at);

                at = text[line..at].rfind('"').map_or(at, |q| line + q);
            }
            _ => {}
        }
    }

    if bytes.get(at) != Some(&b'(') {
        return None;
    }

    if commas == 0 {
        current_start = at + 1;
    }

    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
    let mut chain = Vec::new();
    let mut end = at;

    loop {
        let mut s = end;

        while s > 0 && ident(bytes[s - 1]) {
            s -= 1;
        }

        if s == end || bytes[s].is_ascii_digit() {
            break;
        }

        chain.push(&text[s..end]);

        if s > 0 && bytes[s - 1] == b'.' {
            end = s - 1;
        } else {
            break;
        }
    }

    if chain.is_empty() || matches!(chain[0], "if" | "while" | "for" | "cast" | "case" | "ifx") {
        return None;
    }

    chain.reverse();
    let current = text[current_start..byte].trim_start();
    let named = current.split_once('=').and_then(|(n, rest)| {
        let n = n.trim();

        (!rest.starts_with('=')
            && !n.is_empty()
            && n.chars().all(jaic::lexicon::is_identifier_char))
        .then(|| n.to_string())
    });

    Some((at, chain, commas, named))
}

/// The type written in a parameter snippet (`name: Type = default`), or `None` for `..` varargs.
fn param_type(param: &str) -> Option<&str> {
    let ty = param.split_once(':').map_or(param, |(_, ty)| ty);
    let ty = ty.split_once('=').map_or(ty, |(ty, _)| ty).trim();

    (!ty.starts_with("..")).then_some(ty)
}

/// Which parameters share their type with another one. Only those get name hints: in
/// `print(format: string, args: ..Any)` the literal's role is obvious, in
/// `clamp(x: float, lo: float, hi: float)` it is not.
fn ambiguous_params(params: &[String]) -> Vec<bool> {
    let types: Vec<Option<&str>> = params.iter().map(|p| param_type(p)).collect();

    types
        .iter()
        .map(|ty| ty.is_some_and(|ty| types.iter().filter(|other| **other == Some(ty)).count() > 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_calls_find_the_callee_and_argument() {
        let text = "x := Math.clamp(a, f(b, c), ";
        let (open, chain, arg, named) = open_call(text, text.len()).unwrap();

        assert_eq!(&text[open..=open], "(");
        assert_eq!(chain, ["Math", "clamp"]);
        assert_eq!(arg, 2);
        assert_eq!(named, None);
        let text = "f(1, scale = ";

        assert_eq!(
            open_call(text, text.len()).unwrap().3.as_deref(),
            Some("scale")
        );
        assert!(open_call("if (a", 5).is_none());
    }

    #[test]
    fn inline_insert_keeps_indentation() {
        let text = "f :: () {\n    #insert \"a := 1;\\nb := 2;\";\n}";
        let start = text.find(jaic::lexicon::spelled::INSERT).unwrap();
        let end = text.find(";\n}").unwrap();
        let (span, body) = inline_insert(text, Span::new(start, end), "a := 1;\nb := 2;").unwrap();

        assert_eq!(&text[span.end - 1..span.end], ";");
        assert_eq!(body, "a := 1;\n    b := 2;");
    }

    #[test]
    fn inferred_declarations() {
        let text = "f :: () {\n    x := 1;\n    a, b := g(\",\");\n    y : int = 1;\n    x = 2;\n}\nS :: struct { z := 3; }\n";
        let tokens = jaic::lexer::lex_ide(jaic::source::FileId(0), text).0;
        let ends = inferred_name_ends(&tokens, 0..text.len());
        let end =
            |name: &str, n: usize| (text.match_indices(name).nth(n).unwrap().0 + name.len()) as u32;

        assert!(ends.contains(&end("x", 0)) && ends.contains(&end("a", 0)));
        assert!(ends.contains(&end("b", 0)) && ends.contains(&end("z", 0)));
        assert!(!ends.contains(&end("y", 0)));
        assert_eq!(ends.len(), 4);

        // Asked about `a` alone, its `:=` past the range still counts.
        let a = end("a", 0) as usize;

        assert!(inferred_name_ends(&tokens, a..a).contains(&(a as u32)));
    }
}
