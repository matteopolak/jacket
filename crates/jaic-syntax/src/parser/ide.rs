//! Editor-only recovery. Never used by the strict compiler entry points.
use super::{
    Diagnostic, File, FileId, P, PResult, Parser, PlatformTarget, Span, Stmt, Tok, TokenList,
};
use crate::diagnostics::Code;

/// The result of an editor parse: the tree built from whatever could be read, the tokens it came
/// from, and the lexical and syntax errors together.
pub struct IdeParse {
    pub file: File,
    /// Shared, so what keeps them beside the tree (an editor's analysis) takes no copy.
    pub tokens: std::sync::Arc<TokenList>,
    pub diagnostics: Vec<Diagnostic>,
    /// Where each rescan of a multiline literal began; the rescan reports its own lexical errors.
    pub rescans: Vec<u32>,
    /// The strict parser read the tokens: no recovery was needed.
    pub strict: bool,
}

impl IdeParse {
    /// A rescan can prove that an earlier lexical error was caused by a quote on
    /// another line, rather than by this now-verified literal itself. Only a literal the rescan
    /// read counts: an error inside a literal the first lex kept (an unknown escape) stands.
    pub fn recovered_literal_at(&self, byte: u32) -> bool {
        recovered_literal_at(&self.rescans, &self.tokens, byte)
    }
}

/// [`IdeParse::recovered_literal_at`], for a parse's rescans and tokens.
pub(super) fn recovered_literal_at(rescans: &[u32], tokens: &TokenList, byte: u32) -> bool {
    rescans.iter().any(|&from| byte >= from)
        && tokens
            .iter()
            .any(|t| matches!(t.tok, Tok::Str(_)) && t.span.start <= byte && byte < t.span.end)
}

/// Parses `text` for the editor, recovering from errors so every part of the file that can be read
/// becomes part of the tree. Lexical errors come first in the diagnostics, except those inside
/// a string literal the rescan verified.
pub fn parse_file_ide(file: FileId, text: &str) -> IdeParse {
    let (tokens, diagnostics) = crate::lexer::lex_ide(file, text);
    let mut parsed = parse_tokens_ide(file, text, tokens);
    let diagnostics: Vec<_> = diagnostics
        .into_iter()
        .filter(|d| !parsed.recovered_literal_at(d.span.start))
        .collect();

    parsed.diagnostics.splice(0..0, diagnostics);
    parsed
}

/// The callee of each call whose `(` is at one of `opens`, as the parser reads it before its
/// unfinished arguments (complex receivers included): one lex and one parse of the file,
/// however many are asked for. A `(` that opens no call is missing from the result. No source
/// is rewritten, only the callees are cloned, and strict parsing never sets this hook.
pub fn parse_callees_ide(
    file: FileId,
    text: &str,
    opens: &[u32],
) -> crate::fxhash::HashMap<u32, crate::ast::Expr> {
    let (tokens, _) = crate::lexer::lex_ide(file, text);
    let mut parser = Parser::new(text, tokens);

    parser.recovery = Some(Vec::new());
    parser.ide_call_opens = opens.iter().copied().collect();
    parser.index_ide_braces();

    if parser.parse_file_stmts().is_err() {
        return crate::fxhash::HashMap::default();
    }

    parser.ide_call_callees
}

/// [`parse_callees_ide`] for calls inside the block at `block` of `text` (its `{` to its
/// `}`): only the block is read, so the cost is the block's rather than the file's.
pub fn parse_block_callees_ide(
    file: FileId,
    text: &str,
    block: std::ops::Range<usize>,
    opens: &[u32],
) -> crate::fxhash::HashMap<u32, crate::ast::Expr> {
    let Some(inside) = text.get(block.clone()) else {
        return crate::fxhash::HashMap::default();
    };
    let (mut tokens, _) = crate::lexer::lex_ide(file, inside);

    for token in tokens.iter_mut() {
        token.span.start += block.start as u32;
        token.span.end += block.start as u32;
    }

    let mut parser = Parser::new(text, tokens);

    parser.recovery = Some(Vec::new());
    parser.ide_call_opens = opens.iter().copied().collect();
    parser.index_ide_braces();

    if parser.parse_block().is_err() {
        return crate::fxhash::HashMap::default();
    }

    parser.ide_call_callees
}


/// Like `parse_tokens`, but keeps independent statements after an error. All spans
/// refer to the current original source, with no inserted values or declarations.
///
/// The text is read as the items of a [`Tree`](super::Tree) are, one statement of the top level
/// at a time, so a statement that is sound is read the same whatever errors are elsewhere.
pub fn parse_tokens_ide(file: FileId, text: &str, tokens: TokenList) -> IdeParse {
    let mut parser = Parser::new(text, tokens);
    let mut stmts = Vec::new();
    let mut lenient = Vec::new();
    let mut diagnostics = super::items::Errors::default();
    let mut strict = true;

    while !parser.at_eof() {
        let item = parser.parse_raw_item(&mut diagnostics);

        strict &= item.clean;
        stmts.extend(item.stmts);
        lenient.extend(item.lenient);
    }

    IdeParse {
        file: File {
            file,
            stmts,
            lenient,
        },
        rescans: std::mem::take(&mut parser.ide_rescans),
        tokens: std::sync::Arc::new(TokenList::from_parts(parser.toks, parser.lits)),
        diagnostics: diagnostics.list,
        strict,
    }
}

impl Parser<'_> {
    pub(super) fn index_ide_braces(&mut self) {
        self.ide_closed_braces.clear();
        self.ide_unclosed_braces.clear();
        self.ide_braces_indexed = true;
        let mut open = Vec::new();

        for token in crate::work::counted(&self.toks) {
            match token.tok {
                Tok::Punct(P::LBrace | P::DotBrace) => open.push(token.span.start),
                Tok::Punct(P::RBrace) => {
                    if let Some(start) = open.pop() {
                        self.ide_closed_braces.insert(start);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether the `{` that starts at `open` has a `}` that closes it: found by reading on from
    /// it when it is not known yet, so an item read again costs its own tokens and not the
    /// file's. The braces read on the way are remembered.
    pub(super) fn ide_brace_closed(&mut self, open: u32) -> bool {
        if self.ide_closed_braces.contains(&open) {
            return true;
        }

        if self.ide_braces_indexed || self.ide_unclosed_braces.contains(&open) {
            return false;
        }

        // What starts there is not always a brace (a statement's first token is asked about).
        let Ok(from) = self.toks.binary_search_by_key(&open, |t| t.span.start) else {
            return false;
        };

        if !matches!(self.toks[from].tok, Tok::Punct(P::LBrace | P::DotBrace)) {
            return false;
        }

        let mut stack: Vec<u32> = Vec::new();

        for token in crate::work::counted(&self.toks[from..]) {
            match token.tok {
                Tok::Punct(P::LBrace | P::DotBrace) => stack.push(token.span.start),
                Tok::Punct(P::RBrace) => {
                    if let Some(start) = stack.pop() {
                        self.ide_closed_braces.insert(start);
                    }

                    if stack.is_empty() {
                        break;
                    }
                }
                _ => {}
            }
        }

        self.ide_unclosed_braces.extend(stack);
        self.ide_closed_braces.contains(&open)
    }

    /// Indentation is a recovery hint only after strict parsing failed. A declaration
    /// beginning at or before an unclosed block's header is a plausible sibling.
    pub(super) fn ide_block_boundary(&mut self, open: Span) -> bool {
        if self.recovery.is_none() || !self.newline_before() || self.span().start <= open.start {
            return false;
        }

        let indent = |byte: u32| {
            let prefix = &self.src[..byte as usize];
            let line = prefix.rsplit('\n').next().unwrap_or("");

            line.len() - line.trim_start_matches([' ', '\t']).len()
        };
        let declaration = self.decl_ahead(0)
            || (self.at_kw("using") && self.decl_ahead(1))
            || match self.directive() {
                Some("program_export" | "no_reset") => {
                    self.decl_ahead(1)
                        || (matches!(self.tok_at(1), Tok::Str(_)) && self.decl_ahead(2))
                }
                Some("scope_file" | "scope_export" | "scope_module" | "module_parameters") => true,
                _ => false,
            };

        declaration
            && indent(self.span().start) <= indent(open.start)
            && !self.ide_brace_closed(open.start)
    }

    pub(super) fn ide_close_block(&mut self, open: Span, context: &str) -> PResult<Span> {
        if !self.at(P::RBrace) {
            let error = self.unclosed_block(open, context);

            if let Some(errors) = self.recovery.as_mut() {
                errors.push(Diagnostic {
                    span: open,
                    ..error
                });
                self.block_end = self.pos;
                // The block reaches the next token, so a cursor in the trailing blank lines
                // and comments is in the body.
                let end = self.span().start;

                self.unclosed_end = Some((self.pos, end));

                return Ok(Span {
                    end,
                    ..open
                });
            }
        }

        if self.at(P::RBrace) {
            Ok(self.bump())
        } else {
            Err(self.unclosed_block(open, context))
        }
    }

    pub(super) fn parse_stmt_recovering(
        &mut self,
        enclosing: Option<Span>,
    ) -> PResult<Option<Stmt>> {
        let in_block = enclosing.is_some();
        let start = self.pos;
        let saved_list = self.in_list;
        let saved_operator = self.pending_operator.clone();
        let saved_notes = self.pending_notes.clone();
        let saved_end = self.block_end;

        match self.parse_stmt() {
            Ok(stmt) => {
                // A truncated one-line control statement may otherwise take the next
                // sibling declaration as its single-statement body. Only intervene
                // in a known unclosed enclosing block, never in valid current syntax.
                if self.recovery.is_some()
                    && enclosing.is_some_and(|open| !self.ide_brace_closed(open.start))
                    && let Some(body) = single_declaration_body(&stmt)
                    && let Ok(body_token) = self
                        .toks
                        .binary_search_by_key(&body.span.start, |t| t.span.start)
                {
                    let parsed_end = self.pos;

                    self.pos = body_token;

                    if self.ide_block_boundary(self.toks[start].span)
                        && let Some(errors) = self.recovery.as_mut()
                    {
                        errors.push(
                            Diagnostic::new(
                                Code::ParseExpectedStatementBody,
                                self.toks[start].span,
                                "expected a statement body before the next declaration",
                            )
                            .with_help(
                                "write the statement this one controls, or remove the unfinished statement",
                            ),
                        );
                        self.in_list = saved_list;
                        self.pending_operator = saved_operator;
                        self.pending_notes = saved_notes;
                        self.block_end = saved_end;

                        return Ok(None);
                    }

                    self.pos = parsed_end;
                }

                Ok(Some(stmt))
            }
            Err(error) => {
                // Do not build a maximum-depth chain of recovered enclosing blocks:
                // later AST consumers recurse too. Discard the outer statement instead.
                if in_block && error.code == crate::diagnostics::Code::NestingLimit {
                    return Err(error);
                }

                let Some(errors) = self.recovery.as_mut() else {
                    return Err(error);
                };

                // The malformed statement owns the diagnostic: the strict parser often
                // notices a missing suffix only at the next, otherwise healthy line.
                errors.push(Diagnostic {
                    span: self.toks[start].span,
                    ..error
                });
                self.in_list = saved_list;
                self.pending_operator = saved_operator;
                self.pending_notes = saved_notes;
                self.block_end = saved_end;

                if self.recover_multiline_token(start) {
                    return Ok(None);
                }

                self.ide_synchronize(start, in_block);
                Ok(None)
            }
        }
    }

    pub(super) fn ide_synchronize(&mut self, start: usize, in_block: bool) {
        self.pos = start;
        let mut braces = 0usize;
        // The brace depth at each open bracket.
        let mut brackets: Vec<usize> = Vec::new();

        loop {
            if self.pos > start && self.ide_block_boundary(self.toks[start].span) {
                break;
            }

            if self.at_eof()
                || (self.pos > start && braces == 0 && brackets.is_empty() && self.newline_before())
            {
                break;
            }

            match self.tok() {
                Tok::Punct(P::LBrace | P::DotBrace) => braces += 1,
                Tok::Punct(P::LBracket | P::DotBracket) => brackets.push(braces),
                Tok::Punct(P::RBracket) => {
                    // An explicit outer list closer also ends a damaged inner
                    // struct-literal element whose closing brace was removed,
                    // but not a block opened before the list.
                    if let Some(depth) = brackets.pop() {
                        braces = braces.min(depth);
                    }
                }
                Tok::Punct(P::RBrace) if braces > 0 => braces -= 1,
                Tok::Punct(P::RBrace) if in_block => break,
                Tok::Punct(P::Semi) if braces == 0 && brackets.is_empty() => {
                    self.bump();
                    break;
                }
                _ => {}
            }

            self.bump();
        }
    }

    /// A malformed ordinary string can swallow later lines up to an unrelated quote.
    /// Once its containing statement actually fails, rescan after its opening line, with every
    /// later ordinary string ending at its line (`lex_ide_line_strings`). No string in the rescan
    /// crosses a line, so a file is rescanned at most once and recovery stays linear. Valid
    /// multiline literals before that point keep their original tokens; those after it are
    /// reported as unterminated until the broken string is fixed.
    fn recover_multiline_token(&mut self, start: usize) -> bool {
        let from = self.toks[start].span.start as usize;
        let Some(newline) = self.src[from..].find('\n').map(|n| from + n + 1) else {
            return false;
        };
        let crossed = crate::work::counted(&self.toks[start..=self.pos.min(self.toks.len() - 1)])
            .any(|token| {
                matches!(token.tok, Tok::Str(_))
                    && (token.span.start as usize) < newline
                    && token.span.end as usize > newline
                    && self.src.as_bytes()[token.span.start as usize] == b'"'
            });

        if !crossed {
            return false;
        }

        let file = self.toks[start].span.file;
        let (suffix, errors) = crate::lexer::lex_ide_line_strings(file, &self.src[newline..]);
        let (mut suffix, literals) = suffix.into_parts();

        for token in &mut suffix {
            token.span.start += newline as u32;
            token.span.end += newline as u32;
        }

        self.recovery
            .as_mut()
            .unwrap()
            .extend(errors.into_iter().map(|mut e| {
                e.span.start += newline as u32;
                e.span.end += newline as u32;
                e
            }));
        self.ide_rescans.push(newline as u32);
        self.toks.truncate(start);
        self.lits.append(literals, &mut suffix);
        self.toks.extend(suffix);
        self.paren_closes = std::cell::OnceCell::new();
        self.ide_closed_braces.clear();
        self.ide_unclosed_braces.clear();
        self.ide_braces_indexed = false;
        // The caller must resume at this token, not skip the next healthy line.
        self.pos = start;
        true
    }
}

fn single_declaration_body(stmt: &Stmt) -> Option<&Stmt> {
    use crate::ast::StmtKind as S;
    let body = match &stmt.kind {
        S::If {
            then_branch,
            else_branch,
            ..
        } => {
            if matches!(then_branch.kind, S::Decl(_)) {
                &**then_branch
            } else {
                else_branch.as_deref()?
            }
        }
        S::While(w) => &w.body,
        S::For(f) => &f.body,
        S::Defer {
            body, ..
        } => body,
        S::PushContext(p) => &p.body,
        _ => return None,
    };
    matches!(body.kind, S::Decl(_)).then_some(body)
}

#[cfg(test)]
mod callee_tests {
    use super::*;
    use crate::parser::parse_file;

    #[test]
    fn captures_the_actual_callee_before_nested_incomplete_arguments() {
        for (source, expected) in [
            (
                "main :: () { outer(Tools.method(unfinished\n}",
                "Tools.method",
            ),
            (
                "main :: () { return (object).method(unfinished\n}",
                "(object).method",
            ),
            (
                "main :: () { outer(Box(int).method(unfinished\n}",
                "Box(int).method",
            ),
            (
                "main :: () { outer(items[0].method(unfinished\n}",
                "items[0].method",
            ),
        ] {
            let file = FileId(7);
            let open = (source.find("method(").unwrap() + "method".len()) as u32;

            assert!(
                parse_file(file, source).is_err(),
                "strict source must remain invalid"
            );
            let callee = parse_callees_ide(file, source, &[open])
                .remove(&open)
                .expect("real parsed callee");

            assert_eq!(callee.span.file, file);
            // Existing AST spans omit grouping openers; the extent takes them in.
            let span = callee.extent();

            assert_eq!(&source[span.start as usize..span.end as usize], expected);
        }

        for source in [
            "method :: (argument: int) {}",
            "main :: () { text := \"method(\"; }",
            "main :: () { /* method( */ }",
        ] {
            let open = source
                .find("method(")
                .map_or_else(|| source.find('(').unwrap(), |start| start + "method".len())
                as u32;

            assert!(
                !parse_callees_ide(FileId(7), source, &[open]).contains_key(&open),
                "not a call: {source}"
            );
        }
    }

    #[test]
    fn callees_read_from_their_body_alone_are_those_of_the_file() {
        let source = "main :: () {\n    first(1);\n    a.second(2);\n    x := cast,trunc(u8) y;\n    third(unfinished\n}";
        let file = FileId(7);
        let opens: Vec<u32> = source
            .match_indices('(')
            .map(|(at, _)| at as u32)
            .filter(|&at| at > 10)
            .collect();
        let whole = parse_callees_ide(file, source, &opens);
        let body = parse_block_callees_ide(
            file,
            source,
            source.find('{').unwrap()..source.len(),
            &opens,
        );

        let mut spelled: Vec<_> = body.iter().collect();

        spelled.sort_by_key(|(open, _)| **open);
        let spelled: Vec<&str> = (spelled.into_iter())
            .map(|(_, c)| {
                let span = c.extent();
                &source[span.start as usize..span.end as usize]
            })
            .collect();

        assert_eq!(spelled, ["first", "a.second", "third"]);

        for &open in &opens {
            assert_eq!(
                whole.get(&open).map(crate::ast::Expr::extent),
                body.get(&open).map(crate::ast::Expr::extent),
                "callee at {open}"
            );
        }
    }
}

/// An editor parse that later compiles may share.
pub struct SharedParse {
    /// The tree.
    pub file: File,
    pub diagnostics: Vec<Diagnostic>,
}

struct KeptParse {
    text: std::sync::Arc<str>,
    parse: std::sync::Arc<SharedParse>,
    /// The last compile that used it.
    used: u64,
}

/// A file's decoded text and line index, for a compile that reads the same bytes again.
struct KeptSource {
    text: std::sync::Arc<str>,
    lines: crate::source::LineIndex,
    used: u64,
}

/// Editor parses kept from one compile for the next ones: a file read again with the same
/// text under the same id is not parsed again. The trees are never changed after parsing.
/// A compile takes each kept parse at most once, so every tree in it is its own (the same
/// file loaded into two module instances is parsed for each, as without reuse).
/// The decoded text and line index of each file read are kept too, by path.
#[derive(Default)]
pub struct ParseReuse {
    kept: crate::fxhash::HashMap<(std::path::PathBuf, FileId, Option<PlatformTarget>), KeptParse>,
    sources: crate::fxhash::HashMap<std::path::PathBuf, KeptSource>,
    compiles: u64,
}

/// Parses not used by this many of the latest compiles are dropped.
const PARSES_KEPT_FOR: u64 = 4;

impl ParseReuse {
    /// Start a compile: the number that `parse` takes.
    pub fn begin(&mut self) -> u64 {
        self.compiles += 1;
        let now = self.compiles;

        self.kept
            .retain(|_, kept| kept.used + PARSES_KEPT_FOR >= now);
        self.sources
            .retain(|_, kept| kept.used + PARSES_KEPT_FOR >= now);
        now
    }

    /// The text and line index kept for `path` when it was last read as these `bytes`.
    pub fn source(
        &mut self,
        compile: u64,
        path: &std::path::Path,
        bytes: &[u8],
    ) -> Option<(std::sync::Arc<str>, crate::source::LineIndex)> {
        let kept = self.sources.get_mut(path)?;

        if kept.text.as_bytes() != bytes {
            return None;
        }

        kept.used = compile;
        Some((kept.text.clone(), kept.lines.clone()))
    }

    /// Keep `text` (decoded from `bytes`, read from `path`) and its line index. Bytes that
    /// were not UTF-8 are decoded again each time.
    pub fn keep_source(
        &mut self,
        compile: u64,
        path: &std::path::Path,
        bytes: &[u8],
        text: &std::sync::Arc<str>,
        lines: &crate::source::LineIndex,
    ) {
        if text.as_bytes() == bytes {
            // Kept for the compiles after this one: not made among its own blocks. The text was
            // read long-lived (`read_source`), so it is shared, not copied.
            let lines = crate::placement::long_lived(|| lines.clone());
            let text = text.clone();

            self.sources.insert(
                path.to_path_buf(),
                KeptSource {
                    text,
                    lines,
                    used: compile,
                },
            );
        }
    }

    /// The kept parse of `text`, file `file` read from `path` (for `platform`, see
    /// [`ParseReuse::parse`]), when `compile` may take it.
    pub fn find(
        &mut self,
        compile: u64,
        path: &std::path::Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &std::sync::Arc<str>,
    ) -> Option<std::sync::Arc<SharedParse>> {
        let kept = self.kept.get_mut(&(path.to_path_buf(), file, platform))?;

        if kept.used != compile
            && (std::sync::Arc::ptr_eq(&kept.text, text) || *kept.text == **text)
        {
            kept.used = compile;
            return Some(kept.parse.clone());
        }

        None
    }

    /// Keep `parse` (of `text`, file `file` read from `path` for `platform`) for later
    /// compiles, unless `compile` already kept one.
    pub fn store(
        &mut self,
        compile: u64,
        path: &std::path::Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &std::sync::Arc<str>,
        parse: &std::sync::Arc<SharedParse>,
    ) {
        let key = (path.to_path_buf(), file, platform);

        if self.kept.get(&key).is_none_or(|kept| kept.used != compile) {
            // The text was read long-lived (`read_source`): shared, not copied.
            self.kept.insert(
                key,
                KeptParse {
                    text: text.clone(),
                    parse: parse.clone(),
                    used: compile,
                },
            );
        }
    }

    /// The parse of `text`, file `file` read from `path`, for compile `compile`. A library
    /// file read for `platform` is parsed as [`parse_file_for_target`] does, its bodies on
    /// first use, unless it has a syntax error.
    pub fn parse(
        &mut self,
        compile: u64,
        path: &std::path::Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &std::sync::Arc<str>,
    ) -> std::sync::Arc<SharedParse> {
        if let Some(kept) = self.find(compile, path, file, platform, text) {
            return kept;
        }

        let parse = crate::placement::long_lived(|| parse_shared(file, platform, text));

        self.store(compile, path, file, platform, text, &parse);
        parse
    }
}

/// The editor's parse of `text`: [`parse_file_for_target`]'s for a library file read for
/// `platform` that it reads, else [`parse_file_ide`]'s.
pub fn parse_shared(
    file: FileId,
    platform: Option<PlatformTarget>,
    text: &std::sync::Arc<str>,
) -> std::sync::Arc<SharedParse> {
    if let Some(tree) =
        platform.and_then(|target| super::parse_file_for_target(file, text, target).ok())
    {
        return std::sync::Arc::new(SharedParse {
            file: tree,
            diagnostics: Vec::new(),
        });
    }

    let IdeParse {
        file: tree,
        diagnostics,
        ..
    } = parse_file_ide(file, text);

    std::sync::Arc::new(SharedParse {
        file: tree,
        diagnostics,
    })
}

/// A [`ParseReuse`] that several threads share: roots linted at once take each other's
/// parses, so the standard library is parsed once however many workers there are. Parsing
/// happens outside the lock. Clones share the same store.
#[derive(Clone)]
pub struct SharedParseReuse(std::sync::Arc<std::sync::Mutex<ParseReuse>>);

impl Default for SharedParseReuse {
    fn default() -> Self {
        // The store and its lock are for every compile after the one that asks first.
        crate::placement::long_lived(|| {
            Self(std::sync::Arc::new(crate::placement::mutex(
                ParseReuse::default(),
            )))
        })
    }
}

impl SharedParseReuse {
    fn lock(&self) -> std::sync::MutexGuard<'_, ParseReuse> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Start a compile: the number that `parse` takes.
    pub fn begin(&self) -> u64 {
        self.lock().begin()
    }

    /// See [`ParseReuse::source`].
    pub fn source(
        &self,
        compile: u64,
        path: &std::path::Path,
        bytes: &[u8],
    ) -> Option<(std::sync::Arc<str>, crate::source::LineIndex)> {
        self.lock().source(compile, path, bytes)
    }

    /// See [`ParseReuse::keep_source`].
    pub fn keep_source(
        &self,
        compile: u64,
        path: &std::path::Path,
        bytes: &[u8],
        text: &std::sync::Arc<str>,
        lines: &crate::source::LineIndex,
    ) {
        // The maps outlive the compile: they grow among long-lived blocks.
        crate::placement::long_lived(|| self.lock().keep_source(compile, path, bytes, text, lines));
    }

    /// See [`ParseReuse::parse`].
    pub fn parse(
        &self,
        compile: u64,
        path: &std::path::Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &std::sync::Arc<str>,
    ) -> std::sync::Arc<SharedParse> {
        self.parse_with(compile, path, file, platform, text, || {
            parse_shared(file, platform, text)
        })
    }

    /// [`SharedParseReuse::parse`] with the caller's parser: `make` runs when no parse was kept
    /// for `compile`, and must give the tree [`parse_shared`] would.
    pub fn parse_with(
        &self,
        compile: u64,
        path: &std::path::Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &std::sync::Arc<str>,
        make: impl FnOnce() -> std::sync::Arc<SharedParse>,
    ) -> std::sync::Arc<SharedParse> {
        if let Some(kept) = self.lock().find(compile, path, file, platform, text) {
            return kept;
        }

        let parse = crate::placement::long_lived(make);

        crate::placement::long_lived(|| {
            self.lock()
                .store(compile, path, file, platform, text, &parse);
        });
        parse
    }
}

#[cfg(test)]
mod reuse_tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;

    #[test]
    fn kept_parses_are_shared_across_compiles_only() {
        let mut reuse = ParseReuse::default();
        let text: Arc<str> = "a :: 1;".into();
        let path = Path::new("/p/a.jai");
        let first = reuse.begin();
        let a = reuse.parse(first, path, FileId(3), None, &text);
        // A second instance in the same compile gets its own tree.
        let b = reuse.parse(first, path, FileId(3), None, &text);

        assert!(!Arc::ptr_eq(&a, &b));
        let second = reuse.begin();

        assert!(Arc::ptr_eq(
            &a,
            &reuse.parse(second, path, FileId(3), None, &text)
        ));
        // Another id or another text is parsed again.
        let third = reuse.begin();

        assert!(!Arc::ptr_eq(
            &a,
            &reuse.parse(third, path, FileId(4), None, &text)
        ));
        let changed: Arc<str> = "a :: 2;".into();

        assert!(!Arc::ptr_eq(
            &a,
            &reuse.parse(third, path, FileId(3), None, &changed)
        ));

        // Unused parses are dropped after a few compiles.
        for _ in 0..=PARSES_KEPT_FOR {
            reuse.begin();
        }

        assert!(reuse.kept.is_empty());
    }

    #[test]
    fn kept_sources_match_their_bytes() {
        let mut reuse = ParseReuse::default();
        let path = Path::new("/p/a.jai");
        let text: Arc<str> = "a :: 1;\nb :: 2;".into();
        let lines = crate::source::LineIndex::new(&text);
        let first = reuse.begin();

        reuse.keep_source(first, path, text.as_bytes(), &text, &lines);
        let (again, kept_lines) = reuse.source(first, path, text.as_bytes()).expect("kept");

        assert!(Arc::ptr_eq(&again, &text));
        assert_eq!(kept_lines, lines);
        assert!(reuse.source(first, path, b"a :: 3;").is_none());
        // Text decoded with replacements is not kept.
        let lossy: Arc<str> = String::from_utf8_lossy(b"\xff").into();

        reuse.keep_source(first, Path::new("/p/b.jai"), b"\xff", &lossy, &lines);
        assert!(
            reuse
                .source(first, Path::new("/p/b.jai"), b"\xff")
                .is_none()
        );

        for _ in 0..=PARSES_KEPT_FOR {
            reuse.begin();
        }

        assert!(reuse.sources.is_empty());
    }
}
