//! Doc comments in the editor features: what hover, completion and signature help show of a
//! declaration's docs, and the intra-doc links inside the comments (go to definition, hover,
//! `textDocument/documentLink`, semantic tokens). The text-level work is in `docs`; this
//! resolves link names through the type checker and renders for the client's format.
use std::path::Path;
use std::sync::Arc;

use jaic::fxhash::HashMap;
use jaic::ide::meta::IdeSignature;
use jaic::parser::ide_facts::Visibility;

/// A signature's docs, its parameters' docs and the scope of its declaration.
pub(crate) type SignatureDocs = (Option<String>, Vec<Option<String>>, Option<Visibility>);

use crate::analysis::Span;
use crate::docs::{self, Site};
use crate::hover::{Block, HoverText};
use crate::model::{CompletionData, Location};
use crate::semantic::{self, Decl};
use crate::session::Session;
use crate::{DocumentUri, MarkupKind, Range, SemanticTokenKind};

/// Completion lists this short carry their documentation; longer ones leave it to
/// `completionItem/resolve`, so a list of thousands of names costs no more than before.
pub(crate) const EAGER_DOCS: usize = 24;

/// The line numbers of the target files of a batch of links: each file's line starts are
/// found once, however many links lead into it.
#[derive(Default)]
pub(crate) struct TargetLines {
    files: Vec<(Arc<str>, jaic::source::LineIndex)>,
    /// How many line indexes were built, for tests.
    #[cfg(test)]
    built: usize,
}

impl TargetLines {
    /// `file:///path#L<line>` for the byte `start` of `text`, the text of the file at `path`.
    pub(crate) fn url(&mut self, path: &str, text: &Arc<str>, start: usize) -> Option<String> {
        let at = self
            .files
            .iter()
            .position(|(seen, _)| Arc::ptr_eq(seen, text))
            .unwrap_or_else(|| {
                #[cfg(test)]
                {
                    self.built += 1;
                }

                self.files
                    .push((text.clone(), jaic::source::LineIndex::new(text)));
                self.files.len() - 1
            });
        let start = text.floor_char_boundary(start.min(text.len()));
        let line = self.files[at].1.line_of(start) + 1;

        Some(format!(
            "{}#L{line}",
            DocumentUri::from_path(Path::new(path)).ok()?.as_str()
        ))
    }
}

/// How much of the text after a declared name is read to tell what it declares.
const DECLARATION_WINDOW: usize = 256;

/// How an editor should color the declaration a link leads to, from the tokens after its name
/// at `end` in `text`: `name :: struct`, `name :: (`, `name :: #import`, `name ::;`.
fn target_kind(names: usize, text: &str, end: usize) -> (SemanticTokenKind, bool) {
    use jaic::lexer::{P, Tok};
    let rest = text.get(end..).unwrap_or("");
    let window = &rest[..rest.floor_char_boundary(DECLARATION_WINDOW)];
    // A cut in the middle of a token only spoils the last one, which is never needed.
    let lexed = jaic::lexer::lex_ide(jaic::source::FileId(0), window).0;
    let mut tokens = lexed.iter().map(|t| t.tok).filter(|tok| *tok != Tok::Eof);
    let first = tokens.next();

    if first == Some(Tok::Punct(P::ColonColon)) {
        return match tokens.next() {
            Some(Tok::Ident(word))
                if matches!(word.as_str(), "struct" | "enum" | "enum_flags" | "union") =>
            {
                (SemanticTokenKind::Type, false)
            }
            Some(Tok::Directive(name)) if name.as_str() == jaic::lexicon::directive::TYPE => {
                (SemanticTokenKind::Type, false)
            }
            Some(Tok::Directive(name)) if name.as_str() == jaic::lexicon::directive::IMPORT => {
                (SemanticTokenKind::Namespace, false)
            }
            Some(Tok::Ident(word)) if matches!(word.as_str(), "inline" | "no_inline") => {
                (SemanticTokenKind::Function, false)
            }
            Some(Tok::Directive(name)) if name.as_str() == jaic::lexicon::directive::EXPAND => {
                (SemanticTokenKind::Function, false)
            }
            Some(Tok::Punct(P::LParen)) => (SemanticTokenKind::Function, false),
            None | Some(Tok::Punct(P::Semi)) if names > 1 => (SemanticTokenKind::EnumMember, true),
            _ => (SemanticTokenKind::Variable, true),
        };
    }

    if matches!(first, None | Some(Tok::Punct(P::Semi | P::Comma))) {
        return if names > 1 {
            (SemanticTokenKind::EnumMember, true)
        } else {
            (SemanticTokenKind::Variable, false)
        };
    }

    if names > 1 {
        (SemanticTokenKind::Property, false)
    } else {
        (SemanticTokenKind::Variable, false)
    }
}

impl Session {
    /// URLs of the declarations `names` lead to from `scope_at` in the file at `path`.
    fn link_urls(
        &self,
        uri: &DocumentUri,
        path: &str,
        scope_at: usize,
        names: &[Vec<String>],
    ) -> HashMap<Vec<String>, String> {
        if names.is_empty() {
            return HashMap::default();
        }

        let Ok(doc) = self.document(uri) else {
            return HashMap::default();
        };
        let resolve = |a: &mut semantic::Analysis, _: &Path| {
            let mut lines = TargetLines::default();

            Some(
                names
                    .iter()
                    .filter_map(|n| {
                        let (p, t, s, _) = a
                            .resolve_names(Path::new(path), scope_at, n)
                            .into_iter()
                            .next()?;
                        Some((n.clone(), lines.url(&p, &t, s)?))
                    })
                    .collect(),
            )
        };

        self.with_semantic(uri, &doc.text, resolve)
            .unwrap_or_default()
    }

    /// Doc comments written for `kind`: Markdown has untagged fences tagged `jai` and the links
    /// that resolve (from `scope_at` in the file at `path`) turned into real ones; plain text
    /// is the comment as written.
    pub(crate) fn render_docs(
        &self,
        uri: &DocumentUri,
        path: &str,
        scope_at: usize,
        raws: &[String],
        kind: MarkupKind,
    ) -> Vec<String> {
        if kind == MarkupKind::PlainText {
            return raws
                .iter()
                .map(|raw| docs::strip_experimental(raw).0)
                .collect();
        }

        let mut names: Vec<Vec<String>> = Vec::new();

        for raw in raws {
            for name in docs::link_names(raw) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }

        let urls = self.link_urls(uri, path, scope_at, &names);

        raws.iter()
            .map(|raw| docs::markdown(raw, &|n| urls.get(n).cloned()))
            .collect()
    }

    /// The docs of the declaration whose name is `decl`.
    pub(crate) fn declaration_docs(
        &self,
        uri: &DocumentUri,
        decl: &Decl,
        kind: MarkupKind,
    ) -> Option<String> {
        let (path, text, start, _) = decl;
        let raw = docs::declaration(text, *start)?;

        self.render_docs(uri, path, *start, &[raw], kind).pop()
    }

    /// A hover's blocks: the description as code, then the docs of what it describes. Each
    /// overload shows its own docs under its own line.
    pub(crate) fn hover_with_docs(
        &self,
        uri: &DocumentUri,
        value: String,
        layout: Option<String>,
        decls: &[Decl],
        kind: MarkupKind,
    ) -> HoverText {
        let lines: Vec<&str> = value.lines().collect();
        let docs: Vec<Option<String>> = decls
            .iter()
            .map(|d| self.declaration_docs(uri, d, kind))
            .collect();
        let mut blocks = Vec::new();

        if decls.len() > 1 && lines.len() == decls.len() && docs.iter().any(Option::is_some) {
            for (line, doc) in lines.iter().zip(docs) {
                blocks.push(Block::Code((*line).into()));
                blocks.extend(doc.map(Block::Doc));
            }

            return HoverText::new(blocks);
        }

        blocks.push(Block::Code(value.clone()));

        if let Some(layout) = layout {
            blocks.push(Block::Para(vec![crate::hover::Inline::Text(layout)]));
        }

        blocks.extend(docs.into_iter().flatten().next().map(Block::Doc));
        HoverText::new(blocks)
    }

    // Links inside doc comments

    /// What each link of `sites` (in the document `uri`) leads to.
    fn resolve_sites(&self, uri: &DocumentUri, sites: &[Site]) -> Vec<Vec<Decl>> {
        let none = || vec![Vec::new(); sites.len()];

        if sites.is_empty() || self.environment.is_none() {
            return none();
        }

        let Ok(doc) = self.document(uri) else {
            return none();
        };

        self.with_semantic(uri, &doc.text, |a, path| {
            Some(
                sites
                    .iter()
                    .map(|s| a.resolve_names(path, s.scope_at, &s.names))
                    .collect(),
            )
        })
        .unwrap_or_else(none)
    }

    /// The link whose label holds `byte`, with the declarations it leads to.
    fn link_at(&self, uri: &DocumentUri, byte: usize) -> Option<(Site, Vec<Decl>)> {
        let doc = self.document(uri).ok()?;
        let site = doc
            .sites()
            .iter()
            .find(|s| s.label.0 <= byte && byte <= s.label.1)?
            .clone();
        let decls = self.resolve_sites(uri, std::slice::from_ref(&site)).pop()?;

        (!decls.is_empty()).then_some((site, decls))
    }

    /// Hover on a link in a doc comment: the declaration it leads to, with its docs.
    pub(crate) fn doc_link_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
        kind: MarkupKind,
    ) -> Option<(usize, usize, HoverText)> {
        let (site, decls) = self.link_at(uri, byte)?;
        let target = decls.first()?;
        let header = docs::signature_line(&target.1, target.2);
        let text = self.hover_with_docs(uri, header, None, std::slice::from_ref(target), kind);

        Some((site.label.0, site.label.1, text))
    }

    /// Go to definition on a link in a doc comment.
    pub(crate) fn doc_link_definition(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<Vec<Location>> {
        let (_, decls) = self.link_at(uri, byte)?;
        let found: Vec<Location> = decls
            .iter()
            .filter_map(|(path, text, start, end)| self.location_in(path, text, *start, *end))
            .collect();

        (!found.is_empty()).then_some(found)
    }

    /// The links of the document's doc comments that lead somewhere: (label, declaration).
    fn resolved_sites(&self, uri: &DocumentUri) -> Vec<(Site, Decl)> {
        let Ok(doc) = self.document(uri) else {
            return Vec::new();
        };
        let sites = doc.sites().to_vec();
        let resolved = self.resolve_sites(uri, &sites);

        sites
            .into_iter()
            .zip(resolved)
            .filter_map(|(site, decls)| Some((site, decls.into_iter().next()?)))
            .collect()
    }

    /// `textDocument/documentLink` for doc comment links: the label, and the file with the
    /// declaration's line as a `#L` fragment.
    pub(crate) fn doc_comment_links(&self, uri: &DocumentUri) -> Vec<(Range, String)> {
        let mut lines = TargetLines::default();

        self.resolved_sites(uri)
            .into_iter()
            .filter_map(|(site, (path, text, start, _))| {
                let range = self.range_of(uri, Span::new(site.label.0, site.label.1))?;
                Some((range, lines.url(&path, &text, start)?))
            })
            .collect()
    }

    /// Semantic tokens for resolved links: the label colored like the declaration it names.
    pub(crate) fn doc_link_tokens(
        &self,
        uri: &DocumentUri,
    ) -> Vec<(Span, SemanticTokenKind, bool)> {
        self.resolved_sites(uri)
            .into_iter()
            .map(|(site, (_, text, _, end))| {
                let (kind, readonly) = target_kind(site.names.len(), &text, end);
                (Span::new(site.label.0, site.label.1), kind, readonly)
            })
            .collect()
    }

    /// Semantic tokens for the code in Jai code blocks of comments, lexed as code: names a call
    /// follows are functions, capitalized names types (nothing is resolved).
    pub(crate) fn fence_tokens(text: &str) -> Vec<(Span, SemanticTokenKind)> {
        use jaic::lexer::{P, Tok};
        use jaic::lexicon::{Lexeme, classify};
        let mut out = Vec::new();

        for (start, end) in docs::fenced_code(text) {
            let Ok(tokens) = jaic::lexer::lex(jaic::source::FileId(0), &text[start..end]) else {
                continue;
            };

            for (i, token) in tokens.iter().enumerate() {
                let kind = match &token.tok {
                    Tok::Ident(name) if classify(name.as_str()) == Lexeme::Keyword => {
                        SemanticTokenKind::Keyword
                    }
                    Tok::Ident(name) if classify(name.as_str()) == Lexeme::Type => {
                        SemanticTokenKind::Type
                    }
                    Tok::Ident(_)
                        if tokens
                            .get(i + 1)
                            .is_some_and(|t| t.tok == Tok::Punct(P::LParen)) =>
                    {
                        SemanticTokenKind::Function
                    }
                    Tok::Ident(name)
                        if name.as_str().starts_with(|c: char| c.is_ascii_uppercase()) =>
                    {
                        SemanticTokenKind::Type
                    }
                    Tok::Ident(_) => SemanticTokenKind::Variable,
                    Tok::Directive(_) => SemanticTokenKind::Macro,
                    Tok::Note(_) => SemanticTokenKind::Decorator,
                    Tok::Int(_) | Tok::Float(_) => SemanticTokenKind::Number,
                    Tok::Str(_) => SemanticTokenKind::String,
                    Tok::Punct(_) => SemanticTokenKind::Operator,
                    Tok::Eof => continue,
                };
                let span = Span::new(
                    start + token.span.start as usize,
                    start + token.span.end as usize,
                );

                out.push((span, kind));
            }
        }

        out
    }

    // Signature help and completion

    /// The docs of each signature and of each of its parameters, and the scope its declaration
    /// is under when it is a top-level one.
    pub(crate) fn signature_docs(
        &self,
        uri: &DocumentUri,
        signatures: &[IdeSignature],
        kind: MarkupKind,
    ) -> Vec<SignatureDocs> {
        let none = || {
            signatures
                .iter()
                .map(|s| (None, vec![None; s.params.len()], None))
                .collect()
        };
        let Ok(doc) = self.document(uri) else {
            return none();
        };

        // (file, offset of the declaration, the procedure's docs, each parameter's docs)
        type Raw = Option<(
            String,
            usize,
            Option<String>,
            Vec<Option<String>>,
            Option<Visibility>,
        )>;

        let raws: Vec<Raw> = self
            .with_semantic_or_older(uri, &doc.text, |a, _| {
                Some(
                    signatures
                        .iter()
                        .map(|s| {
                            let (path, text, start, _) = a.location(s.span)?;
                            let own = docs::header_open(&text, start)
                                .map(|open| docs::parameters(&text, open))
                                .unwrap_or_default();
                            let params = s
                                .param_names
                                .iter()
                                .map(|n| {
                                    let n = n.trim_start_matches('$');
                                    own.iter().find(|(f, _)| f == n).map(|(_, d)| d.clone())
                                })
                                .collect();

                            let scope = crate::scope_directive::visibility_at(&text, start);

                            Some((path, start, docs::above(&text, start), params, scope))
                        })
                        .collect(),
                )
            })
            .unwrap_or_default();

        if raws.len() != signatures.len() {
            return none();
        }

        raws.into_iter()
            .zip(signatures)
            .map(|(raw, s)| {
                let Some((path, start, proc_doc, params, scope)) = raw else {
                    return (None, vec![None; s.params.len()], None);
                };
                let mut all: Vec<String> = Vec::new();

                all.extend(proc_doc.clone());
                all.extend(params.iter().flatten().cloned());
                let mut rendered = self.render_docs(uri, &path, start, &all, kind).into_iter();
                let proc_doc = proc_doc.and_then(|_| rendered.next());
                let params = params
                    .iter()
                    .map(|p| p.as_ref().and_then(|_| rendered.next()))
                    .collect();

                (proc_doc, params, scope)
            })
            .collect()
    }

    /// The documentation of the declaration a completion item stands for.
    pub fn completion_documentation(&self, data: &CompletionData) -> Option<String> {
        self.completion_documentation_in(data, &mut jaic::fxhash::HashMap::default())
    }

    /// [`Self::completion_documentation`] for the items of one list: `texts` holds the files
    /// already read, so a file is read once however many of the items it declares.
    pub(crate) fn completion_documentation_in(
        &self,
        data: &CompletionData,
        texts: &mut jaic::fxhash::HashMap<String, Option<Arc<str>>>,
    ) -> Option<String> {
        let document = DocumentUri::parse(&data.document).ok()?;
        let text = self.cached_source(&data.path, texts)?;
        let raw = docs::declaration(text, data.offset)?;

        self.render_docs(
            &document,
            &data.path,
            data.offset,
            &[raw],
            MarkupKind::Markdown,
        )
        .pop()
    }

    /// The text of the file at `path`, read once into `texts`.
    fn cached_source<'t>(
        &self,
        path: &str,
        texts: &'t mut jaic::fxhash::HashMap<String, Option<Arc<str>>>,
    ) -> Option<&'t Arc<str>> {
        if !texts.contains_key(path) {
            let file = DocumentUri::from_path(Path::new(path)).ok()?;

            texts.insert(path.to_owned(), self.source(&file).map(Arc::from));
        }

        texts.get(path)?.as_ref()
    }

    /// `detail` with the scope directive of the declaration a completion item stands for in
    /// front; `None` for a declaration that is not top-level, or when `detail` has one.
    pub fn completion_scoped_detail(&self, data: &CompletionData, detail: &str) -> Option<String> {
        self.completion_scoped_detail_in(data, detail, &mut jaic::fxhash::HashMap::default())
    }

    /// [`Self::completion_scoped_detail`] for the items of one list (see
    /// [`Self::completion_documentation_in`]).
    pub(crate) fn completion_scoped_detail_in(
        &self,
        data: &CompletionData,
        detail: &str,
        texts: &mut jaic::fxhash::HashMap<String, Option<Arc<str>>>,
    ) -> Option<String> {
        if detail.starts_with('#') {
            return None;
        }

        let text = self.cached_source(&data.path, texts)?;
        let scope = crate::scope_directive::visibility_at(text, data.declaration?)?;

        Some(crate::scope_directive::prefixed(Some(scope), detail))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str, name: &str, names: usize) -> (SemanticTokenKind, bool) {
        target_kind(names, text, text.find(name).unwrap() + name.len())
    }

    #[test]
    fn a_link_is_colored_like_what_it_declares() {
        use SemanticTokenKind::*;

        assert_eq!(kind("P :: struct { x: s64; }", "P", 1), (Type, false));
        assert_eq!(kind("T :: #type s64;", "T", 1), (Type, false));
        assert_eq!(kind("M :: #import \"Basic\";", "M", 1), (Namespace, false));
        assert_eq!(kind("f :: (a: s64) {}", "f", 1), (Function, false));
        assert_eq!(kind("f :: inline (a: s64) {}", "f", 1), (Function, false));
        assert_eq!(kind("m :: () #expand {}", "m", 1), (Function, false));
        assert_eq!(kind("N :: 4;", "N", 1), (Variable, true));
        assert_eq!(
            kind("A :: enum { first; second; }", "first", 2),
            (EnumMember, true)
        );
        assert_eq!(kind("x : s64 = 1;", "x", 1), (Variable, false));
        assert_eq!(kind("S :: struct { x: s64; }", "x", 2), (Property, false));
    }

    #[test]
    fn links_into_one_file_index_its_lines_once() {
        let target: Arc<str> = Arc::from("a :: 1;\nb :: 2;\nc :: 3;\n");
        let other: Arc<str> = Arc::from("x :: 1;\n");
        let mut lines = TargetLines::default();
        let a = lines.url("/t/a.jai", &target, 0).unwrap();
        let b = lines.url("/t/a.jai", &target, 8).unwrap();
        let c = lines.url("/t/a.jai", &target, 16).unwrap();

        assert!(a.ends_with("#L1") && b.ends_with("#L2") && c.ends_with("#L3"));
        assert_eq!(lines.built, 1);

        lines.url("/t/b.jai", &other, 0).unwrap();
        lines.url("/t/a.jai", &target, 0).unwrap();
        assert_eq!(lines.built, 2);
    }
}
