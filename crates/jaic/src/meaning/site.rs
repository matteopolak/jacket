//! The file a meaning rule looks at: its tokens, comments and text, the procedures in it,
//! and helpers to read source text and to name the edits that remove a statement.
//!
//! `jailint` builds one for each file it checks and so does `jaic` for the rules it owns.
use std::cell::OnceCell;

use crate::ast::walk::{Node, walk_node};
use crate::ast::{Block, Decl, DeclKind, Expr, ExprKind as E, ProcHeader, Stmt, StmtKind as S};
use crate::fxhash::HashMap;
use crate::ide::Found;
use crate::intern::Sym;
use crate::lexer::{Comment, CommentKind, P, Tok};
use crate::meaning::Recorded;
use crate::sema::{Compiler, EntityId, ProcId};
use crate::source::{FileId, LineIndex, Span};

pub struct Site<'a> {
    pub compiler: &'a Compiler,
    pub file: FileId,
    pub text: &'a str,
    /// The line index of `text`.
    pub lines: &'a LineIndex,
    pub tokens: &'a crate::lexer::TokenList,
    /// The file's comments, in order (from `lex_with_trivia`).
    pub comments: &'a [Comment],
    /// The file's top-level statements.
    pub stmts: &'a [Stmt],
    pub procs: Vec<ProcSite<'a>>,
    /// The compile finished without errors (otherwise some code went unchecked).
    pub complete: bool,
    /// The imports `unused_import` found unused, before it decides whether to report them.
    pub imports: Vec<crate::meaning::rules::unused_import::Unused>,
    /// Full-source ownership ranges, retained when procedure collection starts a new walk.
    code_operands: OnceCell<SpanIndex>,
    /// Statements that are the whole body of a loop, an `if`, a `defer` or an `#if` arm,
    /// written without braces, sorted by start.
    bare_bodies: OnceCell<Vec<Span>>,
    /// The indexes into `procs` of the procedures each name is declared as, made when a rule asks.
    procs_by_name: OnceCell<HashMap<Sym, Vec<u32>>>,
    /// Where each `#insert` is written (start, end), in order, made when a rule asks.
    inserts: OnceCell<Vec<(u32, u32)>>,
}

/// A procedure literal with a body.
pub struct ProcSite<'a> {
    pub header: &'a ProcHeader,
    pub body: &'a Block,
    /// The declaration naming it (`name :: (...) { ... }`), if any.
    pub decl: Option<&'a Decl>,
    /// Polymorphic, or nested in a polymorphic procedure: checked once per instance, so types
    /// may differ between checks.
    pub poly: bool,
    /// An `#expand` macro (or nested in one): checked where it is expanded, with names that
    /// may belong to the caller.
    pub is_macro: bool,
    /// The compiler checked the whole body (in every instance).
    pub clean: bool,
    /// Where the check of a body that failed partway stopped: code that ends before it was
    /// checked to the end (see [`ProcSite::checked`]). `None` for a clean body, and for one
    /// whose failure the compiler could not place.
    pub checked_until: Option<u32>,
    /// The variables declared in the body itself (not in a nested procedure or a struct), found with the
    /// procedures so that a rule does not walk the body again.
    pub decls: Vec<DeclSite<'a>>,
}

/// A variable declaration in a procedure's body.
pub struct DeclSite<'a> {
    pub stmt: &'a Stmt,
    pub decl: &'a Decl,
    /// The innermost block statement the declaration is in, within the body.
    pub block: Option<Span>,
}

impl ProcSite<'_> {
    /// The compiler checked the code at `span` to the end: the whole body is clean, or the body
    /// failed partway and `span` ends before the failure. A rule that judges one statement or
    /// loop at a time may run on these; one that needs the whole body asks `clean`.
    pub fn checked(&self, span: Span) -> bool {
        self.clean || self.checked_until.is_some_and(|at| span.end <= at)
    }

    /// Type facts recorded for this body mean the same in every check. A body that failed to
    /// check keeps the facts of what was checked before the failure; what was not has none, and
    /// a rule that reads a missing fact skips it.
    pub fn typed(&self) -> bool {
        !self.poly && !self.is_macro
    }
}

impl<'a> Site<'a> {
    pub fn new(
        compiler: &'a Compiler,
        text: &'a str,
        ast: &'a crate::ast::File,
        tokens: &'a crate::lexer::TokenList,
        comments: &'a [Comment],
    ) -> Self {
        let mut procs = Vec::new();

        collect_procs(&ast.stmts, None, false, false, compiler, &mut procs);
        Self {
            compiler,
            file: ast.file,
            text,
            lines: compiler.src.sources.get(ast.file).lines(),
            tokens,
            comments,
            stmts: &ast.stmts,
            procs,
            complete: true,
            imports: Vec::new(),
            code_operands: OnceCell::new(),
            bare_bodies: OnceCell::new(),
            procs_by_name: OnceCell::new(),
            inserts: OnceCell::new(),
        }
    }

    /// Whether source belongs to a #run/#code/#insert operand, including a nested
    /// procedure collected independently, e.g. `N :: #run -> int { return 1; };`.
    pub fn in_code_operand(&self, span: Span) -> bool {
        self.code_operands
            .get_or_init(|| {
                let mut spans = Vec::new();
                // Only these directives make an operand, so a file that writes none of them is
                // not walked to find one.
                let any = self
                    .tokens
                    .iter()
                    .any(|t| matches!(t.tok.directive(), Some("run" | "code" | "insert")));

                if any {
                    collect_code_operands(self.stmts, &mut spans);
                }

                SpanIndex::new(spans)
            })
            .covers(span)
    }

    /// Source text of `span` (empty when out of range).
    pub fn src(&self, span: Span) -> &'a str {
        self.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    /// Byte range of the expression with the parentheses written around it and around its
    /// edge operands (`Expr::extent`).
    pub fn whole<'n>(&self, node: impl Into<Node<'n>>) -> (usize, usize) {
        let extent = crate::ast::walk::extent(node.into());
        (extent.start as usize, extent.end as usize)
    }

    /// The source text of [`Site::whole`].
    pub fn whole_src<'n>(&self, node: impl Into<Node<'n>>) -> &'a str {
        let (start, end) = self.whole(node);
        self.text.get(start..end).unwrap_or("")
    }

    /// The tokens of the expression of `e`, parentheses around it and comments left out.
    fn expression_tokens(&self, e: &Expr) -> impl Iterator<Item = &'a Tok> {
        let (start, end) = self.whole(e);
        let first = self
            .tokens
            .partition_point(|t| (t.span.start as usize) < start);
        let last = self
            .tokens
            .partition_point(|t| (t.span.end as usize) <= end);

        self.tokens[first..last.max(first)].iter().map(|t| &t.tok)
    }

    /// Two expressions are spelled with the same tokens (whitespace and comments aside).
    pub fn same_tokens(&self, a: &Expr, b: &Expr) -> bool {
        let literals = self.tokens.literals();
        let (mut a, mut b) = (self.expression_tokens(a), self.expression_tokens(b));

        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if literals.same(*x, *y) => {}
                _ => return false,
            }
        }
    }

    /// The two byte ranges hold the same tokens (whitespace and comments aside). Unlike
    /// [`Site::same_tokens`] the ranges are taken as given: no parentheses are added around them.
    pub fn same_token_ranges(&self, a: Span, b: Span) -> bool {
        let tokens = |s: Span| {
            let first = self.tokens.partition_point(|t| t.span.start < s.start);
            let last = self.tokens.partition_point(|t| t.span.end <= s.end);

            &self.tokens[first..last.max(first)]
        };
        let (a, b) = (tokens(a), tokens(b));

        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| self.src(x.span) == self.src(y.span))
    }

    /// The byte offset lies in the body of a macro (an `#expand` procedure, or one nested in it).
    pub fn in_macro(&self, at: usize) -> bool {
        self.procs.iter().any(|p| {
            p.is_macro && (p.body.span.start as usize) <= at && at < p.body.span.end as usize
        })
    }

    /// The file is library code of a module: it, or a directory above it, holds a `module.jai`,
    /// and no `tests` or `test` folder lies between that directory and the file (those hold
    /// programs that use the module). A library is used by programs that decide what is printed
    /// and when the process ends.
    pub fn in_module(&self) -> bool {
        let path = self.compiler.src.sources.get(self.file).path.to_string();
        let path = self.compiler.src.fs.canonical(std::path::Path::new(&path));
        let Some(root) = path
            .ancestors()
            .skip(1)
            .find(|d| crate::paths::module_entry(d).is_file())
        else {
            return false;
        };
        let below = path.strip_prefix(root).unwrap_or(&path);

        !below.components().any(|c| {
            let c = c.as_os_str();
            c == "tests" || c == "test"
        })
    }

    /// A comment overlaps the bytes `start..end`.
    pub fn has_comment_between(&self, start: usize, end: usize) -> bool {
        let first = self
            .comments
            .partition_point(|c| (c.span.end as usize) <= start);

        self.comments
            .get(first)
            .is_some_and(|c| (c.span.start as usize) < end)
    }

    /// The entities the identifier at `span` resolved to.
    pub fn entities(&self, span: Span) -> Found<EntityId> {
        self.compiler.ide_entities_at(span)
    }

    /// The variables declared at `span` (see `Compiler::ide_locals_declared_at`).
    pub fn locals(&self, span: Span) -> Vec<EntityId> {
        if self.compiler.ed.facts().is_some() {
            self.compiler.ide_locals_declared_at(span).to_vec()
        } else {
            self.compiler.marked_locals_at(span)
        }
    }

    /// The procedures made from the header at `span`.
    pub fn procs_with_header(&self, header: Span) -> Vec<ProcId> {
        if self.compiler.ed.facts().is_some() {
            self.compiler.ide_procs_with_header(header).to_vec()
        } else {
            self.compiler.marked_procs_with_header(header)
        }
    }

    /// Where the procedure is named.
    pub fn proc_mentions(&self, proc: ProcId) -> Vec<Span> {
        if self.compiler.ed.facts().is_some() {
            self.compiler.ide_uses_of_proc(proc)
        } else {
            self.compiler.marked_mentions(proc)
        }
    }

    /// What the call `call` (written `callee(args)`) is when it calls a procedure noted
    /// `@UseResult`, and `None` for any other call. An editor's record answers from what it
    /// resolved and typed; a command-line compile from the calls it marked.
    pub fn discard(
        &self,
        call: &Expr,
        callee: &Expr,
        args: &[crate::ast::Arg],
    ) -> Option<crate::ide::marks::Discard> {
        let c = self.compiler;

        if !c.ed.facts().is_some_and(|f| f.lint) {
            return c.marked_discard(call.span);
        }

        let name_span = match &callee.kind {
            E::Ident(_) => callee.span,
            E::Member(_, name) => name.span,
            _ => return None,
        };
        let procs = c.ide_procs_named_at(name_span);
        // Of an overload set, the one this call chose says what the call means.
        let noted = match c.ide_resolved_overload(name_span, &procs) {
            Some(chosen) => c.proc_has_note(chosen, "UseResult"),
            None => !procs.is_empty() && procs.iter().all(|&p| c.proc_has_note(p, "UseResult")),
        };

        if !noted {
            return None;
        }

        let types = &c.ty.types;
        let result = self.ty(call);

        Some(crate::ide::marks::Discard {
            returns: result.is_some_and(|t| {
                t != crate::types::TypeId::VOID
                    && !matches!(types.kind(t), crate::types::TypeKind::Void)
            }),
            by_pointer: args
                .iter()
                .any(|a| a.spread || self.ty(&a.value).is_none_or(|t| types.is_pointer(t))),
            same_type: args.first().is_some_and(|a| self.ty(&a.value) == result),
        })
    }

    /// The type recorded for an expression, if all its checks agreed.
    pub fn ty(&self, e: &Expr) -> Option<crate::types::TypeId> {
        self.compiler.type_at(e.span)
    }

    /// The expression was a compile-time constant in every check.
    pub fn constant(&self, e: &Expr) -> bool {
        self.compiler
            .expr_fact(e.span)
            .is_some_and(|f| f.constant && !f.conflicting)
    }

    /// The procedures of the file that are declared as `name`, other than the one whose header is `except`.
    pub fn procs_named(
        &self,
        name: Sym,
        except: &ProcHeader,
    ) -> impl Iterator<Item = &ProcSite<'a>> {
        let index = self.procs_by_name.get_or_init(|| {
            let mut index: HashMap<Sym, Vec<u32>> = HashMap::default();

            for (i, p) in self.procs.iter().enumerate() {
                if let Some(n) = p.decl.and_then(|d| d.names.first()) {
                    index.entry(n.name).or_default().push(i as u32);
                }
            }

            index
        });

        index
            .get(&name)
            .into_iter()
            .flatten()
            .map(|&i| &self.procs[i as usize])
            .filter(move |q| !std::ptr::eq(q.header, except))
    }

    /// An `#insert` directive is written within `start..end`. The tokens are in source order, so
    /// only those in the range are looked at (the places of the directives are found once for the file, so asking for
    /// each procedure or variable is a search, not a scan of the block).
    pub fn has_insert(&self, start: u32, end: u32) -> bool {
        let inserts = self.inserts.get_or_init(|| {
            self.tokens
                .iter()
                .filter(|t| t.tok.directive() == Some(crate::lexicon::directive::INSERT))
                .map(|t| (t.span.start, t.span.end))
                .collect()
        });
        let first = inserts.partition_point(|&(at, _)| at < start);

        crate::stats::INSERT_PROBES.bump();
        inserts.get(first).is_some_and(|&(_, to)| to <= end)
    }

    /// A `$` or `$$` token is written within `span` (a polymorphic declaration).
    pub fn has_dollar(&self, span: Span) -> bool {
        let first = self.tokens.partition_point(|t| t.span.start < span.start);

        self.tokens[first..]
            .iter()
            .take_while(|t| t.span.end <= span.end)
            .any(|t| matches!(t.tok, Tok::Punct(P::Dollar | P::DollarDollar)))
    }

    /// Token indices of identifiers spelled `name` within `start..end`, not counting member
    /// names (`x.name`).
    pub fn name_tokens(&self, name: Sym, start: u32, end: u32) -> impl Iterator<Item = usize> {
        let first = self.tokens.partition_point(|t| t.span.start < start);

        (first..self.tokens.len())
            .take_while(move |&i| self.tokens[i].span.end <= end)
            .filter(move |&i| {
                matches!(self.tokens[i].tok, Tok::Ident(n) if n == name)
                    && !(i > 0 && matches!(self.tokens[i - 1].tok, Tok::Punct(P::Dot)))
            })
    }

    /// The file's first lines say a tool generated it (`Automatically generated`,
    /// `auto-generated`, `Generated by`, `from` or `with`, `Regenerate with`, `DO NOT EDIT`, in any case). Generators emit imports,
    /// parameters and locals whether or not the output uses them.
    pub fn generated(&self) -> bool {
        let first = self
            .tokens
            .first()
            .map_or(usize::MAX, |t| t.span.start as usize);
        let head = self
            .text
            .match_indices('\n')
            .nth(9)
            .map_or(self.text.len(), |(i, _)| i);

        self.comments
            .iter()
            .take_while(|c| (c.span.start as usize) < first.min(head))
            .any(|c| {
                let body = c.body(self.text).to_ascii_lowercase();

                [
                    "automatically generated",
                    "auto-generated",
                    "generated by",
                    "generated from",
                    "generated with",
                    "generated only from",
                    "regenerate with",
                    "do not edit",
                    "do not hand-edit",
                ]
                .iter()
                .any(|m| body.contains(m))
            })
    }

    /// The name occurs as an identifier within `start..end` anywhere but `except`.
    pub fn mentions(&self, name: Sym, start: u32, end: u32, except: Span) -> bool {
        self.name_tokens(name, start, end).any(|i| {
            let s = self.tokens[i].span;
            !(except.start <= s.start && s.end <= except.end)
        })
    }

    /// Start of the line holding `offset`, and the indentation written there.
    pub fn line_start(&self, offset: usize) -> (usize, &'a str) {
        let start = crate::source::line_start(self.text, offset);
        let rest = &self.text[start..];
        let indent = &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()];

        (start, indent)
    }

    /// `offset`, moved past the `@note` tokens that follow it with only whitespace between.
    fn past_notes(&self, offset: usize) -> usize {
        let mut end = offset;
        let first = self
            .tokens
            .partition_point(|t| (t.span.start as usize) < offset);

        for t in &self.tokens[first..] {
            if !matches!(t.tok, Tok::Note(_))
                || !self.text[end..t.span.start as usize].trim().is_empty()
            {
                break;
            }

            end = t.span.end as usize;
        }

        end
    }

    /// The statement at `span` is the whole body of a loop, an `if`, a `defer` or an `#if` arm,
    /// written without braces (`while poll() ;`, `#if debug log();`).
    pub fn is_bare_body(&self, span: Span) -> bool {
        // An unbraced body follows what it is the body of, never a `{` or a `;`. That settles
        // most statements without walking the file.
        let at = self.tokens.partition_point(|t| t.span.start < span.start);
        let opens = at
            .checked_sub(1)
            .is_none_or(|i| matches!(self.tokens[i].tok, Tok::Punct(P::LBrace | P::Semi)));

        if opens {
            return false;
        }

        let bodies = self.bare_bodies.get_or_init(|| {
            let mut out = Vec::new();

            collect_bare_bodies(self.text, self.stmts, &mut out);

            for p in &self.procs {
                collect_bare_bodies(self.text, &p.body.stmts, &mut out);
            }

            out.sort_by_key(|s| s.start);
            out.dedup();
            out
        });

        bodies
            .binary_search_by_key(&span.start, |s| s.start)
            .is_ok_and(|i| bodies[i] == span)
    }

    /// The byte range of a whole statement line (with its newline) when the statement is alone
    /// on its lines, else just the statement (and the space before a trailing `//` comment,
    /// which stays).
    ///
    /// A statement that is the whole body of a loop, an `if`, a `defer` or an `#if` arm, written
    /// without braces, keeps its `;`: `for 0..2 x: int;` becomes `for 0..2 ;`, an empty body,
    /// where removing the line would leave the loop without one.
    pub fn statement_removal(&self, span: Span) -> (usize, usize) {
        if self.is_bare_body(span) {
            let src = self.src(span);
            let end = span.start as usize + src.strip_suffix(';').unwrap_or(src).len();
            // Take the space before it too, so the `;` closes up on its parent (`for 0..2;`),
            // unless that space ends a line comment the `;` would then fall into.
            let before = self.text[..span.start as usize].trim_end().len();
            let after_line_comment = self
                .comments
                .iter()
                .any(|c| c.span.end as usize == before && matches!(c.kind, CommentKind::Line));
            let start = if after_line_comment {
                span.start as usize
            } else {
                before
            };

            return (start, end);
        }

        let (line, _) = self.line_start(span.start as usize);
        let before = &self.text[line..span.start as usize];
        let mut end = span.end as usize;
        let rest = &self.text[end..];
        let line_end = rest.find('\n').map_or(self.text.len(), |n| end + n);
        let after = &self.text[end..line_end];
        // A `;` the statement's span stops before.
        let after_trim = after.trim_start();

        if after_trim.starts_with(';') {
            end += after.len() - after_trim.len() + 1;
        }

        // The `@notes` that follow belong to the statement, on this line or the next ones.
        end = self.past_notes(end);
        let line_end = self.text[end..]
            .find('\n')
            .map_or(self.text.len(), |n| end + n);
        let after = &self.text[end..line_end];

        if before.trim().is_empty() && after.trim().is_empty() {
            let stop = (line_end + 1).min(self.text.len());
            (line, stop)
        } else if before.trim().is_empty() && after.trim().starts_with("//") {
            // A trailing comment stays, on the line the statement leaves.
            let comment = end + (after.len() - after.trim_start().len());
            (span.start as usize, comment)
        } else {
            (span.start as usize, end)
        }
    }

    /// [`Site::statement_removal`], also taking the blank lines that follow when the statement
    /// stood alone on its lines right after a blank line or an opening `{`, so removing it
    /// leaves no hole.
    pub fn tidy_removal(&self, span: Span) -> (usize, usize) {
        let (start, mut end) = self.statement_removal(span);

        if self.line_start(start).0 != start {
            return (start, end);
        }

        let before = self.text[..start].trim_end_matches([' ', '\t']);

        if before.is_empty() || before.ends_with("{\n") || before.ends_with("\n\n") {
            loop {
                let rest = &self.text[end..];
                let trimmed = rest.trim_start_matches([' ', '\t']);

                if !trimmed.starts_with('\n') {
                    break;
                }

                end += rest.len() - trimmed.len() + 1;
            }
        }

        (start, end)
    }

    /// Where the comments directly above the statement that starts at line start `at` begin:
    /// the `//` lines and `/* */` blocks that each stand on their own lines with no blank line
    /// between them and the statement. A rule drawn in comments (`// -----`) is a section
    /// heading, not documentation, and stops the run. `at` itself when there are none.
    pub fn comments_above(&self, at: usize) -> usize {
        let mut start = at;

        loop {
            let Some(before) = self.text[..start].strip_suffix('\n') else {
                return start;
            };
            let before = before.strip_suffix('\r').unwrap_or(before);
            let end = before.trim_end_matches([' ', '\t']).len();
            let last = self
                .comments
                .partition_point(|c| (c.span.end as usize) <= end);
            let Some(c) = last.checked_sub(1).map(|i| &self.comments[i]) else {
                return start;
            };
            let first = crate::source::line_start(self.text, c.span.start as usize);

            if c.span.end as usize != end
                || !c.terminated
                || !self.text[first..c.span.start as usize].trim().is_empty()
                || crate::docs::decoration(c.body(self.text))
            {
                return start;
            }

            start = first;
        }
    }

    /// The bytes that remove the top-level declaration at `span` with the comments written
    /// above it for it, and leave no hole: the blank lines after it go when it stood after a
    /// blank line (or at the top), and at the end of the file the blank lines before it go.
    pub fn declaration_removal(&self, span: Span) -> (usize, usize) {
        let (mut start, mut end) = self.statement_removal(span);

        if self.line_start(start).0 != start {
            return (start, end);
        }

        start = self.comments_above(start);
        let before = self.text[..start].trim_end_matches([' ', '\t']);
        let after_blank_line = before.is_empty() || before.ends_with("\n\n");

        if self.text[end..].trim().is_empty() {
            // The last thing in the file: the blank line before it goes too.
            start = before.trim_end().len();
            start += usize::from(start > 0);
            end = self.text.len();

            return (start, end);
        }

        if after_blank_line {
            loop {
                let rest = &self.text[end..];
                let trimmed = rest.trim_start_matches([' ', '\t']);

                if !trimmed.starts_with('\n') {
                    break;
                }

                end += rest.len() - trimmed.len() + 1;
            }
        }

        (start, end)
    }
}

/// Is the header polymorphic (`$T` binders, baked parameters)?
/// One piece of a file's top level, in source order.
pub enum FileItem<'a> {
    /// A statement that declares (or does) something at file scope.
    Stmt(&'a Stmt),
    /// The condition of a file-scope `#if`, whose branches' statements follow.
    Condition(&'a Expr),
}

/// The declarations of a statement list as they are made: what an `#if` holds is in the list's scope
/// too.
pub fn file_scope(stmts: &[Stmt]) -> Vec<FileItem<'_>> {
    fn add<'a>(stmts: &'a [Stmt], out: &mut Vec<FileItem<'a>>) {
        for stmt in stmts {
            match &stmt.kind {
                S::StaticIf(s) => {
                    out.push(FileItem::Condition(&s.cond));
                    add(&s.then_branch, out);
                    add(&s.else_branch, out);
                }
                S::StaticSwitch(s) => {
                    out.push(FileItem::Condition(&s.value));

                    for case in &s.cases {
                        add(&case.body, out);
                    }
                }
                _ => out.push(FileItem::Stmt(stmt)),
            }
        }
    }

    let mut out = Vec::new();

    add(stmts, &mut out);
    out
}

pub fn header_is_poly(h: &ProcHeader) -> bool {
    h.params
        .iter()
        .any(|p| p.baked || p.auto_bake || p.ty.as_ref().is_some_and(crate::sema::procs::has_poly))
        || h.returns
            .iter()
            .any(|r| r.ty.as_ref().is_some_and(crate::sema::procs::has_poly))
}

/// Spans sorted by start, answering "does some span contain this one" by binary search.
/// The spans may nest or overlap.
struct SpanIndex {
    /// `(span, largest end among this and every earlier span)`, ordered by file, then start.
    spans: Vec<(Span, u32)>,
}

impl SpanIndex {
    fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_by_key(|s| (s.file, s.start));
        let mut reach = 0;
        let mut file = None;
        let spans = spans
            .into_iter()
            .map(|s| {
                if file != Some(s.file) {
                    file = Some(s.file);
                    reach = 0;
                }

                reach = reach.max(s.end);
                (s, reach)
            })
            .collect();

        Self {
            spans,
        }
    }

    /// Some indexed span of the same file starts at or before `span` and ends at or after it.
    fn covers(&self, span: Span) -> bool {
        let upto = self
            .spans
            .partition_point(|(s, _)| (s.file, s.start) <= (span.file, span.start));

        // Every span before `upto` that is in this file starts early enough, and the entry
        // just before `upto` holds the largest end among them (earlier files reset the reach).
        upto.checked_sub(1)
            .map(|i| &self.spans[i])
            .is_some_and(|(s, reach)| s.file == span.file && span.end <= *reach)
    }
}

/// The statements under `stmts` (not inside nested procedures, which are walked on their own)
/// that are the whole body of their parent, written without braces. A statement in a block, a
/// `switch`, a `case` or at the top of a list is not one; neither is the only statement of an
/// `#if` arm written with braces.
fn collect_bare_bodies(text: &str, stmts: &[Stmt], out: &mut Vec<Span>) {
    crate::ast::walk::walk(stmts, &mut |node, up| {
        let Node::Stmt(s) = node else {
            return true;
        };
        let bare = match up.last() {
            None | Some(Node::Expr(_)) => false,
            Some(Node::Stmt(parent)) => match &parent.kind {
                S::Block(_) | S::Switch(_) | S::StaticSwitch(_) | S::Case(_) => false,
                S::StaticIf(branch) => [
                    (&branch.then_branch, Some(branch.then_arm)),
                    (&branch.else_branch, branch.else_arm),
                ]
                .into_iter()
                .any(|(list, arm)| {
                    matches!(list.as_slice(), [only] if only.span == s.span)
                        && arm.is_some_and(|arm| {
                            text.get(arm.start as usize..arm.end as usize)
                                .is_some_and(|t| t.trim_end().ends_with(';'))
                        })
                }),
                _ => true,
            },
        };

        if bare {
            out.push(s.span);
        }

        true
    });
}

/// Index opaque source before independent procedure walks discard its ancestors.
fn collect_code_operands(stmts: &[Stmt], out: &mut Vec<Span>) {
    crate::ast::walk::walk(stmts, &mut |node, _| {
        let opaque = match node {
            Node::Expr(e) => matches!(e.kind, E::Run { .. } | E::Code(_) | E::Insert(_)),
            Node::Stmt(s) => matches!(s.kind, S::Run(_) | S::Insert(_)),
        };

        if opaque {
            out.push(crate::ast::walk::extent(node));
            return false;
        }

        match node.expr().map(|e| &e.kind) {
            Some(E::Proc(lit)) => {
                if let Some(body) = lit.body() {
                    collect_code_operands(&body.stmts, out);
                }
            }
            Some(E::Struct(st)) => collect_code_operands(&st.body, out),
            _ => {}
        }

        true
    });
}

/// Every procedure literal with a body under `list`, at any depth (inside other procedures,
/// structs, `#if` branches, `#run` blocks).
fn collect_procs<'a>(
    list: &'a [Stmt],
    owner: Option<usize>,
    poly: bool,
    is_macro: bool,
    compiler: &Compiler,
    out: &mut Vec<ProcSite<'a>>,
) {
    // A static if has no scope of its own: what its branches declare is named as its neighbours are.
    for item in file_scope(list) {
        let (node, decl) = match item {
            FileItem::Stmt(s) => match &s.kind {
                S::Decl(d) => (Node::Stmt(s), Some(&**d)),
                _ => (Node::Stmt(s), None),
            },
            FileItem::Condition(e) => (Node::Expr(e), None),
        };

        find_procs(node, owner, decl, poly, is_macro, compiler, out);
    }
}

fn find_procs<'a>(
    node: Node<'a>,
    owner: Option<usize>,
    decl: Option<&'a Decl>,
    poly: bool,
    is_macro: bool,
    compiler: &Compiler,
    out: &mut Vec<ProcSite<'a>>,
) {
    walk_node(node, &mut Vec::new(), &mut |n, chain| {
        let Some(x) = n.expr() else {
            if let (Some(owner), Some(s)) = (owner, n.stmt())
                && let S::Decl(d) = &s.kind
                && d.kind == DeclKind::Var
                && !d.backtick
                && !d.using
                && d.notes.is_empty()
            {
                let block = chain.iter().rev().find_map(|a| match a {
                    Node::Stmt(st) if matches!(st.kind, S::Block(_)) => Some(st.span),
                    _ => None,
                });

                out[owner].decls.push(DeclSite {
                    stmt: s,
                    decl: d,
                    block,
                });
            }

            return true;
        };

        match &x.kind {
            E::Proc(lit) => {
                let header = &*lit.header;
                let p = poly || header_is_poly(header);
                let m = is_macro || header.flags.expand();
                // The declaration names this procedure only when it is its value.
                let named = decl.filter(|d| d.value.get().is_some_and(|v| v.span == x.span));

                if let Some(body) = lit.body() {
                    let recorded = compiler.ed.facts().is_some();
                    let clean = if recorded {
                        compiler.ide_body_is_clean(body.span)
                    } else {
                        compiler.marked_body_is_clean(body.span)
                    };
                    let checked_until = if clean {
                        None
                    } else if recorded {
                        compiler.ide_body_checked_until(body.span)
                    } else {
                        compiler.marked_body_checked_until(body.span)
                    };

                    out.push(ProcSite {
                        header,
                        body,
                        decl: named,
                        poly: p,
                        is_macro: m,
                        clean,
                        checked_until,
                        decls: Vec::new(),
                    });
                    collect_procs(&body.stmts, Some(out.len() - 1), p, m, compiler, out);
                }

                false
            }
            E::Struct(st) => {
                collect_procs(&st.body, None, poly, is_macro, compiler, out);
                false
            }
            _ => true,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span {
            file: FileId(file),
            start,
            end,
        }
    }

    fn naive(spans: &[Span], q: Span) -> bool {
        spans
            .iter()
            .any(|o| o.file == q.file && o.start <= q.start && q.end <= o.end)
    }

    #[test]
    fn span_index_matches_a_linear_scan_with_nested_and_overlapping_spans() {
        let spans = vec![
            span(1, 50, 60),
            span(1, 0, 100),
            span(1, 10, 20),
            span(1, 150, 160),
            span(2, 0, 5),
            span(1, 120, 130),
        ];
        let index = SpanIndex::new(spans.clone());

        for file in 0..4 {
            for start in (0..170).step_by(3) {
                for len in [0, 1, 7, 40, 101] {
                    let q = span(file, start, start + len);

                    assert_eq!(index.covers(q), naive(&spans, q), "{q:?}");
                }
            }
        }
    }

    #[test]
    fn span_index_answers_queries_over_many_spans() {
        let spans: Vec<Span> = (0..50_000).map(|i| span(1, i * 10, i * 10 + 5)).collect();
        let index = SpanIndex::new(spans);

        assert!(index.covers(span(1, 499_991, 499_994)));
        assert!(!index.covers(span(1, 499_996, 499_998)));
    }
}
