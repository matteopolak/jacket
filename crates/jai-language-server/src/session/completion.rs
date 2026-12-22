//! Completion items and auto imports.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jaic::ide::{IdeCall, IdeKind, IdeName};
use jaic::lexer::{Lexed, P, Tok};
use jaic::parser::ide_facts::{self, CursorContext};

use super::{Completions, Session, contains, enclosing_declaration_start};
use crate::analysis::{Span, TokenKind};
use crate::semantic::{self};
use crate::{
    CompletionData, CompletionItem, CompletionKind, CompletionList, DocumentUri, Error, Position,
    SymbolKind,
};

/// How well a position's expected type is known to completion.
enum Ranking {
    /// The names that fit it (`None`: no type is expected).
    Known(Option<BTreeSet<String>>),
    /// Not without a compile the request would have waited for.
    Pending,
}

/// How long a completion waits for the compile workers are making of its program.
const COMPILE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

impl Session {
    /// Completion from the type checker. The word being typed (and `a.b.` before it) is cut
    /// out, so the text asked about is the same while a word is typed and its compile is reused.
    fn semantic_completion(
        &self,
        uri: &DocumentUri,
        text: &str,
        byte: usize,
        context: &CursorContext,
    ) -> Option<Completions> {
        if let Some(hole) = self.hole_cursor(uri, byte) {
            let chain: Vec<&str> = hole.chain.iter().map(String::as_str).collect();
            return self.names_at(uri, text, hole.at, &chain, hole.prefix);
        }

        let (start, member) = if let CursorContext::Member(m) = context {
            (m.word.start as usize, Some(m))
        } else {
            let ident = jaic::lexicon::is_identifier_char;
            let start = text[..byte]
                .char_indices()
                .rfind(|&(_, c)| !ident(c))
                .map_or(0, |(i, c)| i + c.len_utf8());

            (start, None)
        };
        let prefix = text[start..byte].to_owned();
        let (at, chain) = match member {
            // `.Member` with an inferred type: the enum its context expects.
            Some(m) if m.receiver.is_none() => {
                return self.complete_member_at(uri, text, byte, m.dot as usize, prefix, false);
            }
            // `f().x`, `a[i].x`: no names lead to the receiver; its type is what the check
            // records for it.
            Some(m) if m.chain.is_empty() => {
                return self.complete_member_at(uri, text, byte, m.dot as usize, prefix, true);
            }
            Some(m) => (
                m.chain[0].start as usize,
                m.chain
                    .iter()
                    .map(|s| &text[s.start as usize..s.end as usize])
                    .collect::<Vec<_>>(),
            ),
            None => (start, Vec::new()),
        };

        if let Some(found) = self.names_at(uri, text, at, &chain, prefix.clone()) {
            return Some(found);
        }

        // Names a lookup from the scope cannot follow: a macro's parameter (checked where the
        // macro expands), `context`, a member reached through `using`.
        let m = member?;
        self.complete_member_at(uri, text, byte, m.dot as usize, prefix, true)
    }

    /// [`Self::semantic_completion`], waiting for the compile it needs (`answer_compiled`).
    fn semantic_completion_waiting(
        &self,
        uri: &DocumentUri,
        text: &str,
        byte: usize,
        context: &CursorContext,
    ) -> Option<Completions> {
        // A member list with no names is what asking a program with no compile gives.
        self.answer_compiled(
            uri,
            || self.semantic_completion(uri, text, byte, context),
            |f| !f.1.is_empty(),
        )
    }

    /// What `ask` answers for `uri`, never missing only because no compile is there yet: a
    /// program with no compile to answer from is compiled for the request; when workers are
    /// compiling it already, the request waits for them for at most [`COMPILE_WAIT`].
    ///
    /// The request compiles a placeholder text it needs itself, rather than leaving it to
    /// `warm_pending` for a later request: the lints of closed files put the kept compile back
    /// to the documents' text in between, and every later request would find the same.
    ///
    /// ```text
    /// self.answer_compiled(uri, || self.fields_of(&placeholder), |fields| !fields.is_empty())
    /// ```
    pub(crate) fn answer_compiled<T>(
        &self,
        uri: &DocumentUri,
        ask: impl Fn() -> Option<T>,
        complete: impl Fn(&T) -> bool,
    ) -> Option<T> {
        let found = ask();
        let answered = |found: &Option<T>| found.as_ref().is_some_and(&complete);

        // An older compile answers a list it can name; one that cannot (`.` typed where an enum
        // is expected: the compile of the text with the dot recorded no type there) leaves a
        // compile of the text with a placeholder to make, which this request waits for.
        let needs_probe = self.stale_used.get() && self.probe_pending();

        if answered(&found) || self.may_compile() || (self.holds_older_compile(uri) && !needs_probe)
        {
            return found;
        }

        if !self.semantic.borrow().on_workers() {
            let _background = self.background();

            return ask().or(found);
        }

        let deadline = std::time::Instant::now() + COMPILE_WAIT;
        let mut found = found;
        // Whether there is a compile to ask anew, and a placeholder to compile first.
        let mut landed = needs_probe;

        loop {
            if landed {
                // Made in the kept compile at once, or handed to a worker. A program whose
                // compile is out for its lints gets it back first.
                if needs_probe && self.probe_pending() {
                    let _ = self.warm_pending();
                }

                found = ask().or(found);

                if answered(&found) {
                    break;
                }
            }

            if !self.compiles_waiting() || std::time::Instant::now() >= deadline {
                break;
            }

            std::thread::sleep(std::time::Duration::from_millis(5));
            landed = self.collect_compiles();
        }

        found
    }

    /// The names visible at `at` of `text`, or the members of the chain of names that starts
    /// there: from the program as last compiled, which knows everything before the expression
    /// being typed. Declarations below the cursor are where the compiled text had them; their
    /// docs are read from the document as it is now.
    fn names_at(
        &self,
        uri: &DocumentUri,
        text: &str,
        at: usize,
        chain: &[&str],
        prefix: String,
    ) -> Option<Completions> {
        // Only matching candidates reach the client, and no more than it is sent: describing
        // every name in scope, and resolving aliases, reads declarations and documentation the
        // prefix and the limit would discard.
        let lower = prefix.to_lowercase();
        let matches = |name: &str| name.to_lowercase().starts_with(&lower);
        let ask_at = |a: &mut semantic::Analysis, path: &Path, at: usize| {
            let mut names = if chain.is_empty() {
                // One past the limit tells the list is cut.
                a.visible(path, at, &matches, self.limits.completions + 1)?
            } else {
                let mut names = a.complete(path, at, chain)?;

                // A receiver with no members may be a stand-in left by a failed attempt: what
                // the check recorded for the member name has the rest.
                if names.is_empty() {
                    return None;
                }

                names.retain(|name| matches(&name.name));
                names
            };

            a.forward_docs(&mut names);
            a.shift_to(path, text, &mut names);
            let files = a.decl_files(&names);
            Some((names, files))
        };

        if let Some((names, files)) =
            self.with_compiled_before(uri, text, at, |a, path| ask_at(a, path, at))
        {
            return Some((prefix, names, files));
        }

        // An edit before the scope (a line added above it) leaves no compile that knows the
        // text up to there: the last one answers, its names moved to where they are now.
        let (names, files) = if self.may_compile() {
            self.with_semantic(uri, text, |a, path| ask_at(a, path, at))?
        } else {
            self.on_older_compile(uri, text, |a, path, shift| {
                ask_at(
                    a,
                    path,
                    shift.to_compile_or_edit(at, crate::semantic::Bias::Outside),
                )
            })?
        };
        Some((prefix, names, files))
    }

    /// Members for `.NAME` typed with `dot` the offset of the `.`: the text asked about holds a
    /// placeholder name in place of the word, so the compiler records the type its context
    /// expects or, with `recorded`, the type of the receiver before the dot. The editor parser
    /// recovers from whatever is left open on the line, so the one text serves wherever the dot
    /// is.
    fn complete_member_at(
        &self,
        uri: &DocumentUri,
        text: &str,
        byte: usize,
        dot: usize,
        prefix: String,
        recorded: bool,
    ) -> Option<Completions> {
        let ask = |a: &mut semantic::Analysis, path: &Path, dot: usize| {
            let mut names = if recorded {
                a.complete_recorded(path, dot + 1)?
            } else {
                a.complete_inferred(path, dot + 1)?
            };

            if !recorded && names.is_empty() {
                return None;
            }

            // Only matching candidates reach the client. Resolving aliases for every visible
            // name scans declarations and documentation that the prefix will discard.
            let lower = prefix.to_lowercase();

            names.retain(|name| name.name.to_lowercase().starts_with(&lower));
            a.forward_docs(&mut names);
            a.shift_to(path, text, &mut names);
            let files = a.decl_files(&names);
            Some((names, files))
        };

        // A checked member expression already has the receiver's type. Replacing its name
        // with a placeholder would recompile the entire program and its build metaprogram.
        if let Some(((names, files), _)) = crate::protocol::phase("member of checked text", || {
            self.with_semantic_at(uri, text, dot + 1, |a, path, at| {
                ask(a, path, at.checked_sub(1)?)
            })
        }) {
            return Some((prefix, names, files));
        }

        const PLACEHOLDER: &str = "__jailsp_member";
        let ident = jaic::lexicon::is_identifier_char;
        let tail = byte
            + text[byte..]
                .find(|c: char| !ident(c))
                .unwrap_or(text.len() - byte);
        let candidate = format!("{}{PLACEHOLDER}{}", &text[..=dot], &text[tail..]);
        let found = crate::protocol::phase("member of placeholder text", || {
            if self.may_compile() {
                self.with_semantic(uri, &candidate, |a, path| ask(a, path, dot))
            } else {
                self.on_older_compile(uri, &candidate, |a, path, shift| {
                    ask(
                        a,
                        path,
                        shift.to_compile(dot, crate::semantic::Bias::Outside)?,
                    )
                })
            }
        });
        let (names, files) = found.unwrap_or_default();

        Some((prefix, names, files))
    }

    /// The visible names whose type fits the one the position expects (a parameter, a typed
    /// declaration, a return value, a condition), or `None` when no type is expected there. The
    /// word being typed is replaced by a placeholder `.NAME`, for which the compiler records
    /// the type its context expected. Only the names the list can hold are looked at: those
    /// that start with `lower` (in lower case), up to the limit.
    fn fitting_names(&self, uri: &DocumentUri, text: &str, start: usize, lower: &str) -> Ranking {
        const PLACEHOLDER: &str = "__jailsp_member";
        let ident = jaic::lexicon::is_identifier_char;
        let tail = start
            + text[start..]
                .find(|c: char| !ident(c))
                .unwrap_or(text.len() - start);
        let candidate = format!("{}.{PLACEHOLDER}{}", &text[..start], &text[tail..]);

        let matches = |name: &str| name.to_lowercase().starts_with(lower);
        let cap = self.limits.completions;
        let ask = |a: &mut semantic::Analysis, path: &Path| {
            a.complete_fitting(path, start, &matches, cap)
        };

        if self.may_compile() {
            return Ranking::Known(self.with_semantic(uri, &candidate, ask));
        }

        if let Some(fitting) = self.with_cached_semantic(uri, &candidate, ask) {
            return Ranking::Known(fitting);
        }

        self.want_compile(uri, &candidate);
        Ranking::Pending
    }

    /// Answer requests at once, whatever compile they lack left to `warm_pending` (see
    /// `on_older_compile`): a request never compiles. Off by default; a transport that reads
    /// input while it works turns it on.
    pub fn defer_compiles(&self, on: bool) {
        self.defer_compiles.set(on);

        if !on {
            self.compile_pending.borrow_mut().take();
        }
    }

    /// A completion went unranked and `warm_pending` has the compile for it to do.
    pub fn compile_pending(&self) -> bool {
        self.compile_pending.borrow().is_some()
    }

    /// Compiles the text a request wanted and had no compile for (a completion's placeholder
    /// text, so the next one, the word grown by a letter, is ranked from the cache; or the
    /// document, for the hints and tokens that wait for it). `Some(true)` when it was the
    /// document's own text, which requests can now answer from; `None` when nothing was
    /// compiled (a compile stopped by newer input, or still on a worker, is asked for again).
    pub fn warm_pending(&self) -> Option<bool> {
        let (uri, probe) = self.compile_pending.borrow_mut().take()?;
        let document = self.document(&uri).ok()?;
        // The document's own text is compiled as it is now: the text it had when asked is
        // older, and no request will ask about it again.
        let text = probe.as_deref().unwrap_or(&document.text);
        let _background = self.background();

        // Nobody waits for this compile: lints stopped once for another run on, and it waits
        // for them, or it would stop them every time and they would never end.
        let patient = self.set_patient(true);

        jaic::interrupt::arm();
        let _ = self.with_semantic(&uri, text, |_, _| Some(()));

        self.set_patient(patient);

        if jaic::interrupt::disarm() || self.compiles_waiting() {
            *self.compile_pending.borrow_mut() = Some((uri, probe));
            return None;
        }

        Some(&*document.text == text)
    }

    /// The completion items at `position`. A `jacket.toml` gets manifest completion. Fails when
    /// the document is not open; a list cut at [`Limits::completions`](crate::Limits::completions) is
    /// marked incomplete.
    pub fn completion(
        &self,
        uri: &DocumentUri,
        position: Position,
    ) -> Result<CompletionList, Error> {
        if self.config_document(uri).is_some() {
            return self.manifest_completion(uri, position);
        }

        let (uri, doc) = self.document_entry(uri)?;
        let byte = doc.index.byte(&doc.text, position);

        if let Some(list) = self.asm_completion(uri, &doc.text, byte) {
            return Ok(list);
        }

        // A parameter name in an `#import`'s argument list: only the module's parameters fit.
        if let Some(list) = self.module_argument_completion(uri, byte) {
            return Ok(list);
        }

        self.stale_used.set(false);
        let lexed = &doc.syntax().lexed;
        let context = ide_facts::cursor_context_in(&doc.text, byte as u32, lexed);
        let mut list = crate::protocol::phase("items", || {
            self.completion_items(uri, byte, &context, lexed)
        })?;
        let in_hole = self.hole_cursor(uri, byte).is_some();
        let mut parameters = if in_hole {
            Vec::new()
        } else {
            crate::protocol::phase("named arguments", || {
                self.named_argument_completions(uri, byte)
            })
        };

        // In a call's arguments the callee's parameter names come first (see `rank`).
        for item in &mut parameters {
            item.sort_text = Some(format!("!{}", item.label));
        }

        if !parameters.is_empty() {
            // Both alternatives remain useful when a local expression shares a parameter name.
            // The parameters go first, so cutting the list at the limit drops expressions.
            list.items.splice(0..0, parameters);

            if list.items.len() > self.limits.completions {
                list.items.truncate(self.limits.completions);
                list.is_incomplete = true;
            }
        }

        // Naming a field of a struct literal: its fields come first; once one is named the values
        // are not expressions here, so only the fields remain.
        if let Some((fields, positional, cut)) = self.struct_literal_completions(uri, byte)
            && !fields.is_empty()
        {
            if positional {
                list.items.extend(fields);
                list.is_incomplete |= cut;
            } else {
                list.items = fields;
                list.is_incomplete = cut;
            }
        }

        // Accepting an item replaces the whole word around the cursor, the letters after it
        // included, so confirming in the middle of a word does not leave its tail behind.
        let text = &doc.text;
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut start = text[..byte]
            .char_indices()
            .rfind(|&(_, c)| !word(c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let mut end = byte
            + text[byte..]
                .find(|c: char| !word(c))
                .unwrap_or(text.len() - byte);

        if start > 0
            && text.as_bytes()[start - 1] == b'#'
            && list.items.iter().any(|i| i.label.starts_with('#'))
        {
            // A directive's label includes its `#`.
            start -= 1;
        }

        if let CursorContext::String(string) = &context
            && string.directive.is_some()
        {
            // Inside `#load "..."` / `#import "..."`: the entry after the last `/`.
            let from = string.start as usize;

            start = from + text[from..byte].rfind('/').map_or(0, |s| s + 1);
            end = byte
                + text[byte..]
                    .find(|c: char| c == '"' || c == '/' || c.is_whitespace())
                    .unwrap_or(text.len() - byte);
        }

        if let Ok(range) = doc.index.range(text, Span::new(start, end)) {
            for item in &mut list.items {
                if item.replace.is_none() {
                    item.replace = Some(range);
                }
            }
        }

        if self.snippet_support && matches!(context, CursorContext::Code | CursorContext::Member(_))
        {
            crate::call_snippets::apply(
                &mut list.items,
                text,
                lexed,
                start,
                end,
                self.call_snippets,
            );
        }

        // Names from older text, or none for lack of a compile: the next request asks again.
        list.is_incomplete |= self.take_stale();
        Ok(list)
    }

    fn completion_items(
        &self,
        uri: &DocumentUri,
        byte: usize,
        context: &CursorContext,
        lexed: &Lexed,
    ) -> Result<CompletionList, Error> {
        let (uri, doc) = self.document_entry(uri)?;
        let position = doc.index.position(&doc.text, byte)?;
        // `#` and the start of a directive: offer directives (labels include the `#`).
        // Past the whole separator: it may be multi-byte (a no-break space).
        let word_start = doc.text[..byte]
            .char_indices()
            .rfind(|&(_, c)| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |(i, c)| i + c.len_utf8());

        if doc.text[..word_start].ends_with('#') {
            let typed = doc.text[word_start..byte].to_lowercase();

            return Ok(CompletionList {
                is_incomplete: false,
                items: jaic::lexicon::described_directives()
                    .filter(|(name, _)| name.starts_with(&typed))
                    .map(|(name, detail)| CompletionItem {
                        label: format!("#{name}"),
                        kind: CompletionKind::Keyword,
                        detail: detail.into(),
                        ..CompletionItem::default()
                    })
                    .collect(),
            });
        }

        let in_hole = self.hole_cursor(uri, byte).is_some();

        if !in_hole && let Some(list) = self.path_completion(uri, &doc.text, context, byte) {
            return Ok(list);
        }

        if let Some((prefix, names, files)) =
            self.semantic_completion_waiting(uri, &doc.text, byte, context)
        {
            let lower = prefix.to_lowercase();
            let mut items = BTreeMap::new();
            let mut incomplete = false;
            let keywords = jaic::lexicon::reserved().map(|k| IdeName {
                deprecated: false,
                partial: false,
                docs: None,
                name: k.into(),
                kind: IdeKind::Constant,
                detail: "keyword".into(),
                decl: jaic::source::Span::NONE,
                call: crate::call_snippets::CALL_KEYWORDS
                    .contains(&k)
                    .then(IdeCall::unknown),
                ty: None,
                near: 0,
            });
            let start = byte - prefix.len();
            let member = {
                let before = &doc.text.as_bytes()[..start];
                before.ends_with(b".") && !before.ends_with(b"..")
            };
            let all = names.into_iter().map(|n| (n, false));
            let all: Vec<(IdeName, bool)> = if member {
                all.collect()
            } else {
                all.chain(keywords.map(|k| (k, true))).collect()
            };
            // The compile names files by their canonical path; the document may be reached
            // through a symbolic link.
            let here = files
                .iter()
                .find(|(_, path)| {
                    let env = &self.environment;

                    self.key(env, Path::new(path)) == self.key(env, Path::new(uri.path()))
                })
                .map(|(id, _)| *id);
            let declaration_start = enclosing_declaration_start(&doc.text, byte);
            // A statement's first word has no type expected of it: no compile asks which.
            let ranking = if member || in_hole || starts_statement(lexed, start) {
                Ranking::Known(None)
            } else {
                self.fitting_names(uri, &doc.text, start, &lower)
            };
            let unranked = matches!(ranking, Ranking::Pending);

            incomplete |= unranked;
            let fitting = match ranking {
                Ranking::Known(fitting) => fitting,
                Ranking::Pending => None,
            };

            let declaring = declaring_names(&doc.text, lexed, byte);

            for (name, keyword) in all {
                if !name.name.to_lowercase().starts_with(&lower) {
                    continue;
                }

                // A variable is not in scope in its own initializer.
                if !keyword
                    && here == Some(name.decl.file.0)
                    && declaring.contains(&name.decl.start)
                {
                    continue;
                }

                let rank = rank(&name, keyword, here, declaration_start..byte);
                let kind = match name.kind {
                    _ if keyword => CompletionKind::Keyword,
                    IdeKind::Variable => CompletionKind::Variable,
                    IdeKind::Constant => CompletionKind::Constant,
                    IdeKind::Function => CompletionKind::Function,
                    IdeKind::Type => CompletionKind::Struct,
                    IdeKind::Module => CompletionKind::Module,
                    IdeKind::Field => CompletionKind::Field,
                    IdeKind::EnumMember => CompletionKind::EnumMember,
                };
                // Docs are read from where they are written.
                let docs = name.docs.unwrap_or(name.decl);
                let data = files.get(&docs.file.0).map(|path| CompletionData {
                    document: uri.as_str().to_owned(),
                    path: path.clone(),
                    offset: docs.start as usize,
                    declaration: (name.decl.file == docs.file).then_some(name.decl.start as usize),
                });
                // Names that fit the expected type come first; the order within each group is
                // the usual one.
                // Names of a `Scope` value are ordered by how near their scope is.
                // Within one nearness, names every call site declares come before the rest.
                let near = if name.near == 0 {
                    String::new()
                } else {
                    format!("{:04}{}", name.near, u8::from(name.partial))
                };
                let fit = match &fitting {
                    Some(set) if set.contains(&name.name) => "0",
                    Some(_) => "1",
                    None => "",
                };

                items.entry(name.name.clone()).or_insert(CompletionItem {
                    sort_text: Some(format!("{fit}{rank}{near}{}", name.name)),
                    label: name.name,
                    kind,
                    detail: name.detail,
                    data,
                    call: name.call,
                    deprecated: name.deprecated,
                    ..CompletionItem::default()
                });
            }

            let mut items: Vec<CompletionItem> = items.into_values().collect();

            // A list cut short keeps its best: what is near the cursor, then keywords and
            // imports, as the client would order them.
            if items.len() > self.limits.completions {
                items.sort_unstable_by(|a, b| a.sort_text.cmp(&b.sort_text));
                items.truncate(self.limits.completions);
                incomplete = true;
            }

            // A short list carries its documentation; a long one waits for the client to
            // ask about the item it highlights.
            if items.len() <= crate::doc_view::EAGER_DOCS {
                let mut texts = jaic::fxhash::HashMap::default();

                for item in &mut items {
                    if let Some(data) = &item.data {
                        item.documentation = self.completion_documentation_in(data, &mut texts);
                    }
                }
            }

            if in_hole {
                // Names a hole may use are the ones in scope; an import is no hole's business.
            } else if !member {
                incomplete |= self.add_auto_imports(uri, &doc.text, &prefix, &mut items);
            } else if self.snippet_support
                && let CursorContext::Member(m) = context
            {
                items.extend(self.postfix_items(uri, &doc.text, lexed, byte, m, &prefix));
            }

            return Ok(CompletionList {
                is_incomplete: incomplete,
                items,
            });
        }

        let (analysis, own_text) = self
            .declarations(uri)
            .expect("opened document has analysis");
        // The rows may be of older text: the cursor is asked about where it was in that text.
        let fresh = std::ptr::eq(own_text, doc.text.as_ref());
        let own_byte = semantic::DocMap::between(own_text.as_bytes(), doc.text.as_bytes())
            .to_compile_or_edit(byte, crate::semantic::Bias::Outside);
        let prefix = self
            .word(uri, position)?
            .filter(|(_, token)| token.kind == TokenKind::Ident)
            .map_or("", |(_, token)| {
                &doc.text[token.span.start..byte.min(token.span.end)]
            });

        if self.word(uri, position)?.is_some_and(|(at, _)| {
            at > 0
                && self
                    .analysis_for(uri)
                    .expect("opened document has analysis")
                    .tokens[at - 1]
                    .kind
                    == TokenKind::Dot
        }) {
            return Ok(CompletionList {
                is_incomplete: true,
                items: vec![],
            });
        }

        let mut items = BTreeMap::new();
        let mut incomplete = !analysis.complete || !fresh;

        for candidate in self.reachable(uri) {
            let (rows, text) = if candidate == uri {
                (&analysis.rows, own_text)
            } else {
                (
                    &self.analyses[candidate].rows,
                    self.documents[candidate].text.as_ref(),
                )
            };

            for row in rows {
                let visible = if row.local {
                    candidate == uri
                        && contains(row.scope, own_byte)
                        && row.selection.start <= own_byte
                } else {
                    row.parent.is_none() && (candidate == uri || !row.file_private)
                };
                let name = row.name.as_str();

                if visible && name.starts_with(prefix) && items.len() < self.limits.completions {
                    let kind = match row.kind {
                        SymbolKind::Function => CompletionKind::Function,
                        SymbolKind::Struct => CompletionKind::Struct,
                        SymbolKind::Enum => CompletionKind::Enum,
                        SymbolKind::Constant => CompletionKind::Constant,
                        SymbolKind::TypeAlias => CompletionKind::TypeAlias,
                        _ => CompletionKind::Variable,
                    };

                    items.entry(name.to_owned()).or_insert(CompletionItem {
                        label: name.into(),
                        kind,
                        detail: Self::scoped_detail(text, row),
                        ..CompletionItem::default()
                    });
                } else if visible && items.len() >= self.limits.completions {
                    incomplete = true;
                }
            }
        }

        for name in jaic::lexicon::reserved() {
            if name.starts_with(prefix) && items.len() < self.limits.completions {
                items.entry(name.into()).or_insert(CompletionItem {
                    label: name.into(),
                    kind: CompletionKind::Keyword,
                    detail: "keyword".into(),
                    ..CompletionItem::default()
                });
            }
        }

        let mut items: Vec<CompletionItem> = items.into_values().collect();

        incomplete |= self.add_auto_imports(uri, &doc.text, prefix, &mut items);
        Ok(CompletionList {
            is_incomplete: incomplete,
            items,
        })
    }

    /// Append the auto-import items for `prefix` (names not among `items`); whether the client
    /// should ask again as the word grows.
    fn add_auto_imports(
        &self,
        uri: &DocumentUri,
        text: &str,
        prefix: &str,
        items: &mut Vec<CompletionItem>,
    ) -> bool {
        let visible: BTreeSet<String> = items.iter().map(|i| i.label.clone()).collect();
        let (auto, incomplete) = self.auto_import_items(uri, text, prefix, &visible);

        items.extend(auto);
        incomplete
    }
}

/// Where the names are that the declaration around `byte` introduces, when `byte` is in its
/// initializer: in `a, b := | ;` and `a: T = | ;` that is `a` and `b`. Such a name is not yet
/// usable at `byte`.
fn declaring_names(text: &str, lexed: &Lexed, byte: usize) -> Vec<u32> {
    let tokens = &lexed.tokens;
    let end = tokens.partition_point(|t| (t.span.start as usize) < byte);
    let start = statement_start(tokens, end);
    let mut names = Vec::new();
    let mut at = start;

    if tokens
        .get(at)
        .is_some_and(|t| text.get(t.span.start as usize..t.span.end as usize) == Some("using"))
    {
        at += 1;
    }

    for _ in 0..tokens.len() {
        let Some(Tok::Ident(_)) = tokens.get(at).map(|t| &t.tok) else {
            break;
        };

        names.push(tokens[at].span.start);
        at += 1;

        if tokens.get(at).map(|t| &t.tok) == Some(&Tok::Punct(P::Comma)) {
            at += 1;
        } else {
            break;
        }
    }

    let initialized = match tokens.get(at).map(|t| &t.tok) {
        Some(Tok::Punct(P::ColonEq)) => at < end,
        Some(Tok::Punct(P::Colon)) => {
            at < end && tokens[at..end].iter().any(|t| t.tok == Tok::Punct(P::Eq))
        }
        _ => false,
    };

    if initialized {
        names
    } else {
        Vec::new()
    }
}

/// The index of the first token of the statement that token `end` is in: after the previous
/// `;`, the `{` of the enclosing block or the `}` that closes a block before it. The braces of a
/// struct literal belong to the statement.
fn statement_start(tokens: &[jaic::lexer::Token], end: usize) -> usize {
    let literal_open = |k: usize| {
        matches!(tokens[k].tok, Tok::Punct(P::DotBrace))
            || (matches!(tokens[k].tok, Tok::Punct(P::LBrace))
                && k > 0
                && tokens[k - 1].tok == Tok::Punct(P::Eq))
    };
    let mut depth = 0usize;
    let mut k = end;

    while k > 0 {
        k -= 1;

        match tokens[k].tok {
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth += 1,
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket)
                if depth > 0 =>
            {
                depth -= 1;

                // A block that closed at the top level ends the statement before it.
                if depth == 0
                    && matches!(tokens[k].tok, Tok::Punct(P::LBrace))
                    && !literal_open(k)
                    && tokens.get(k + 1..end).is_some()
                {
                    return closing_after(tokens, k, end);
                }
            }
            Tok::Punct(P::LBrace) if depth == 0 && !literal_open(k) => return k + 1,
            Tok::Punct(P::Semi) if depth == 0 => return k + 1,
            _ => {}
        }
    }

    0
}

/// The token after the `}` that closes the block opened at `open`.
fn closing_after(tokens: &[jaic::lexer::Token], open: usize, end: usize) -> usize {
    let mut depth = 0usize;

    for (k, t) in tokens.iter().enumerate().take(end).skip(open) {
        match t.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth += 1;
            }
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => {
                depth -= 1;

                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
    }

    end
}

/// Whether a word at `start` is a statement's first: no token before it, or `;`, `{` or `}`.
fn starts_statement(lexed: &Lexed, start: usize) -> bool {
    let before = lexed
        .tokens
        .partition_point(|t| t.span.end as usize <= start);

    before.checked_sub(1).is_none_or(|at| {
        matches!(
            lexed.tokens[at].tok,
            Tok::Punct(P::Semi | P::LBrace | P::RBrace)
        )
    })
}

/// A completion's `sortText` prefix. Editors order equally good matches by it (else by label,
/// where `_` sorts before letters): named arguments (`!`) first, then locals of the enclosing
/// declaration, the rest of this file, everything else, names of a `Scope` value (`0`, then by nearness, those only some call sites declare after the rest at each nearness), other members only some receivers have (`|`), compiler internals (`__`) and last
/// auto-imports (`~`).
fn rank(name: &IdeName, keyword: bool, here: Option<u32>, local: std::ops::Range<usize>) -> char {
    let in_file = here == Some(name.decl.file.0) && name.decl != jaic::source::Span::NONE;

    match () {
        () if keyword => '3',
        () if name.near != 0 => '0',
        () if name.partial => '|',
        // Strictly after the declaration's start: the declaration itself is a file name.
        () if in_file
            && local.start < name.decl.start as usize
            && local.contains(&(name.decl.start as usize)) =>
        {
            '1'
        }
        () if in_file => '2',
        () if name.name.starts_with("__") => '}',
        () => '3',
    }
}
