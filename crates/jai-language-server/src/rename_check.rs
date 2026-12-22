//! What a rename must not do: change what a name refers to, or miss a use it cannot edit.
//!
//! Capture is judged by lexical scope. A declaration is visible in the smallest block, loop,
//! procedure or type around it (a local variable from its own place on), a top-level one
//! everywhere. The new name takes over a use of another declaration when the renamed one is
//! visible there and is the nearer of the two.
use std::path::Path;

use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{EnumItem, ExprKind as E, File, Param, Stmt, StmtKind as S};
use jaic::intern::Sym;
use jaic::lexer::{P, Tok};
use jaic::parser::Syntax;
use jaic::source::{FileId, SourcePath};

use crate::session::Session;
use crate::{DocumentUri, Error, Location, Position, position::LineIndex};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    fn of(span: jaic::source::Span) -> Self {
        Self {
            start: span.start as usize,
            end: span.end as usize,
        }
    }

    fn holds(self, at: usize) -> bool {
        self.start <= at && at < self.end
    }

    fn within(self, outer: Self) -> bool {
        outer.start <= self.start && self.end <= outer.end
    }
}

/// A declaration of the new name, or of the renamed one.
#[derive(Clone, Copy)]
struct Declared {
    /// The name as written.
    at: Span,
    /// The block, loop, procedure or type it is in; `None` at top level.
    container: Option<Span>,
    /// A member of a struct or enum, which other code names with a `.` or through `using`.
    member: bool,
}

impl Declared {
    /// Where the name stands for this declaration; `None` for everywhere.
    fn visible(&self, text: &str) -> Option<Span> {
        let container = self.container?;
        let after = text.get(self.at.end..).unwrap_or("").trim_start();
        // A constant and a member are visible before their own line, a variable is not.
        let start = if self.member || after.starts_with("::") {
            container.start
        } else {
            self.at.start.max(container.start)
        };

        Some(Span {
            start,
            end: container.end,
        })
    }
}

/// The scopes of one file and its declarations of the two names.
struct Scopes {
    containers: Vec<Span>,
    types: Vec<Span>,
    procedures: Vec<Span>,
    /// Name, place, whether it is a statement or item of a struct or enum.
    declared: Vec<(Sym, Span, bool)>,
    /// Loops that declare `it` and `it_index` without writing them.
    implicit: Vec<(Sym, Span)>,
    /// Places of `using`, which bring members into scope.
    usings: Vec<usize>,
    /// Argument and literal field names (`f(a = 1)`), which no scope gives a meaning.
    labels: Vec<Span>,
}

impl Scopes {
    fn of(file: &File) -> Self {
        let mut scopes = Self {
            containers: Vec::new(),
            types: Vec::new(),
            procedures: Vec::new(),
            declared: Vec::new(),
            implicit: Vec::new(),
            usings: Vec::new(),
            labels: Vec::new(),
        };

        scopes.statements(&file.stmts);
        scopes
    }

    fn statements(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.node(Node::Stmt(s));
        }
    }

    /// The walk stops at the bodies of procedures, lambdas and types: they are entered here.
    fn node(&mut self, node: Node<'_>) {
        walk_node(node, &mut Vec::new(), &mut |n, _| {
            match n {
                Node::Stmt(s) => self.statement(s),
                Node::Expr(x) => match &x.kind {
                    E::Proc(lit) => {
                        let span = Span::of(lit.header.span.to(x.span));

                        self.containers.push(span);
                        self.procedures.push(span);
                        self.parameters(&lit.header.params);

                        for name in lit.header.returns.iter().filter_map(|r| r.name) {
                            self.declare(name.name, name.span, false);
                        }

                        if let Some(body) = lit.body() {
                            self.statements(&body.stmts);
                        }
                    }
                    E::Lambda {
                        header,
                        body,
                    } => {
                        let span = Span::of(x.span);

                        self.containers.push(span);
                        self.procedures.push(span);
                        self.parameters(&header.params);
                        self.node(Node::Expr(body));
                    }
                    E::Call {
                        args, ..
                    }
                    | E::StructLit {
                        fields: args, ..
                    } => {
                        self.labels
                            .extend(args.iter().filter_map(|a| a.name).map(|n| Span::of(n.span)));
                    }
                    E::Struct(record) => {
                        let span = Span::of(record.span);

                        self.containers.push(span);
                        self.types.push(span);
                        self.parameters(&record.params);

                        self.statements(&record.body);

                        for member in &record.body {
                            if let S::Decl(d) = &member.kind {
                                for name in &d.names {
                                    self.declare(name.name, name.span, true);
                                }
                            }
                        }
                    }
                    E::Enum(lit) => {
                        let span = Span::of(lit.span);

                        self.containers.push(span);
                        self.types.push(span);

                        for item in &lit.items {
                            if let EnumItem::Member(member) = item {
                                self.declare(member.name.name, member.name.span, true);
                            }
                        }
                    }
                    E::PolyVar {
                        name, ..
                    }
                    | E::PolyRestricted {
                        name, ..
                    } => self.declare(*name, x.span, false),
                    E::Block(_)
                    | E::Run {
                        ..
                    }
                    | E::Code(..) => {
                        self.containers.push(Span::of(x.span));
                    }
                    _ => {}
                },
            }

            true
        });
    }

    fn declare(&mut self, name: Sym, at: jaic::source::Span, member: bool) {
        // A struct's members are seen twice: as its body's items and as statements.
        if let Some(seen) = self
            .declared
            .iter_mut()
            .find(|(n, s, _)| *n == name && *s == Span::of(at))
        {
            seen.2 |= member;
        } else {
            self.declared.push((name, Span::of(at), member));
        }
    }

    fn parameters(&mut self, params: &[Param]) {
        for p in params {
            if p.using || p.using_filter.is_some() {
                self.usings.push(p.span.start as usize);
            }

            if let Some(name) = p.name {
                self.declare(name.name, name.span, false);
            }
        }
    }

    fn statement(&mut self, s: &Stmt) {
        match &s.kind {
            S::Block(_) => self.containers.push(Span::of(s.span)),
            S::Using(_) => self.usings.push(s.span.start as usize),
            S::Import(import) => {
                if let Some(name) = import.name {
                    self.declare(name.name, name.span, false);
                }
            }
            S::Decl(d) => {
                if d.using {
                    self.usings.push(s.span.start as usize);
                }

                for (at, name) in d.names.iter().enumerate() {
                    // `a, b= := f();` assigns to some of the names it lists.
                    if !d.existing().get(at).is_some_and(|&assigns| assigns) {
                        self.declare(name.name, name.span, false);
                    }
                }
            }
            S::While(w) => {
                self.containers.push(Span::of(s.span));

                if w.bind_label
                    && let Some(label) = w.label
                {
                    self.declare(label.name, label.span, false);
                }
            }
            S::For(f) => {
                self.containers.push(Span::of(s.span));

                for (written, name) in [(f.it, "it"), (f.index, "it_index")] {
                    match written {
                        Some(i) => self.declare(i.name, i.span, false),
                        None => self.implicit.push((Sym::intern(name), Span::of(s.span))),
                    }
                }
            }
            S::Switch(switch) => {
                self.containers
                    .extend(switch.cases.iter().map(|c| Span::of(c.span)));
            }
            _ => {}
        }
    }

    fn container(&self, at: Span) -> Option<Span> {
        self.containers
            .iter()
            .copied()
            .filter(|c| at.within(*c))
            .min_by_key(|c| c.end - c.start)
    }

    fn declaration(&self, at: Span, member: bool) -> Declared {
        let container = self.container(at);

        Declared {
            at,
            container,
            member: member && container.is_some_and(|c| self.types.contains(&c)),
        }
    }

    /// Every declaration of `name`.
    fn declarations(&self, name: Sym) -> Vec<Declared> {
        let written = self
            .declared
            .iter()
            .filter(|(n, ..)| *n == name)
            .map(|&(_, at, member)| self.declaration(at, member));
        let implicit = self
            .implicit
            .iter()
            .filter(|(n, _)| *n == name)
            .map(|&(_, at)| Declared {
                at: Span {
                    start: at.start,
                    end: at.start,
                },
                container: Some(at),
                member: false,
            });

        written.chain(implicit).collect()
    }
}

/// Where `name` is written as a word of its own: its place, whether a `.` is before it, and
/// whether a backtick is.
fn mentions(text: &str, name: &str) -> Vec<(Span, bool, bool)> {
    let (tokens, _) = jaic::lexer::lex_ide(FileId(0), text);
    let mut before = None;
    let mut out = Vec::new();

    for token in &tokens {
        if matches!(token.tok, Tok::Ident(n) if n.as_str() == name) {
            out.push((
                Span::of(token.span),
                before == Some(P::Dot),
                before == Some(P::Backtick),
            ));
        }

        before = match token.tok {
            Tok::Punct(p) => Some(p),
            _ => None,
        };
    }

    out
}

/// A file as the capture check reads it.
struct Source {
    uri: String,
    text: std::sync::Arc<str>,
    scopes: Scopes,
    /// Where the rename writes.
    edits: Vec<Span>,
}

impl Source {
    fn place(&self, at: usize) -> String {
        let line = self.text[..at].matches('\n').count() + 1;
        let path = DocumentUri::parse(&self.uri)
            .map_or_else(|_| self.uri.clone(), |u| u.path().to_string());

        format!("{path}:{line}")
    }
}

/// Text the compile made and then compiled: an `#insert`ed string or a string a build added.
struct Generated {
    text: std::sync::Arc<str>,
    /// The file and place of the outermost `#insert`; `None` for an added string.
    site: Option<(String, usize, usize)>,
}

impl Session {
    /// Refuses the rename of `old` to `new` that would edit the places `found`, when it cannot
    /// be done without changing what the program means.
    pub(crate) fn check_rename(
        &self,
        uri: &DocumentUri,
        position: Position,
        old: &str,
        new: &str,
        found: &[Location],
    ) -> Result<(), Error> {
        if found.iter().any(|l| l.uri.starts_with("jai-generated:")) {
            return Err(Error::RenameRefused(format!(
                "`{old}` is also written in code generated at compile time, which a rename cannot edit"
            )));
        }

        let uses = self.references(uri, position, false)?;
        let declarations: Vec<&Location> = found.iter().filter(|l| !uses.contains(l)).collect();
        let (generated, project) = self.compiled_sources(uri);
        let mut sources: Vec<Source> = Vec::new();

        for location in found {
            if !sources.iter().any(|s| s.uri == location.uri) {
                sources.extend(self.rename_source(&location.uri));
            }
        }

        for source in &mut sources {
            let index = LineIndex::new(&source.text);

            source.edits = found
                .iter()
                .filter(|l| l.uri == source.uri)
                .map(|l| Span {
                    start: index.byte(&source.text, l.range.start),
                    end: index.byte(&source.text, l.range.end),
                })
                .collect();
        }

        let old_sym = Sym::intern(old);
        // The renamed declarations, with the source each is in.
        let renamed: Vec<(usize, Declared)> = declarations
            .iter()
            .filter_map(|l| {
                let at = sources.iter().position(|s| s.uri == l.uri)?;
                let source = &sources[at];
                let start = LineIndex::new(&source.text).byte(&source.text, l.range.start);
                let declared = source
                    .scopes
                    .declarations(old_sym)
                    .into_iter()
                    .find(|d| d.at.holds(start))?;

                Some((at, declared))
            })
            .collect();
        // Only a local's scope ends inside its file: anything else can be named elsewhere.
        let local = !renamed.is_empty()
            && renamed
                .iter()
                .all(|(_, d)| d.container.is_some() && !d.member);

        if !local {
            for other in project {
                if !sources.iter().any(|s| s.uri == other) {
                    sources.extend(self.rename_source(&other));
                }
            }
        }

        self.check_generated(old, &generated, &sources, &renamed, local)?;

        for (home, declared) in &renamed {
            check_capture(old, new, &sources, *home, declared)?;
        }

        Ok(())
    }

    fn rename_source(&self, uri: &str) -> Option<Source> {
        let key = DocumentUri::parse(uri).ok()?;
        let text: std::sync::Arc<str> = self.source(&key)?.into();
        let syntax = Syntax::new(FileId(0), &text);
        let scopes = Scopes::of(&syntax.items_file(&text, 0, text.len()));

        Some(Source {
            uri: uri.to_string(),
            text,
            scopes,
            edits: Vec::new(),
        })
    }

    /// The texts the compile of `uri` made, and the URIs of its files outside the standard
    /// library.
    fn compiled_sources(&self, uri: &DocumentUri) -> (Vec<Generated>, Vec<String>) {
        let (generated, files) = self
            .checked(uri, |a, _| {
                let compiler = &a.compiler;
                let library = compiler.options.stdlib_root();
                let project = |path: &Path| !library.is_some_and(|root| path.starts_with(root));
                let sources = &compiler.src.sources;
                let mut generated = Vec::new();
                let mut files = Vec::new();

                for id in (0..sources.len() as u32).map(FileId) {
                    let Some(source) = sources.try_get(id) else {
                        continue;
                    };

                    if let Some(path) = source.path.as_file() {
                        if project(path) {
                            files.push(path.to_path_buf());
                        }

                        continue;
                    }

                    let Some(&first) = compiler.src.insert_sites.get(&id) else {
                        if matches!(&source.path, SourcePath::Virtual(label)
                            if label.starts_with("added string"))
                        {
                            generated.push(Generated {
                                text: source.text.clone(),
                                site: None,
                            });
                        }

                        continue;
                    };
                    let mut site = first;

                    while let Some(&outer) = compiler.src.insert_sites.get(&site.file) {
                        site = outer;
                    }

                    let Some(path) = sources.try_get(site.file).and_then(|s| s.path.as_file())
                    else {
                        continue;
                    };

                    if project(path) {
                        generated.push(Generated {
                            text: source.text.clone(),
                            site: Some((
                                path.to_string_lossy().into_owned(),
                                site.start as usize,
                                site.end as usize,
                            )),
                        });
                    }
                }

                (generated, files)
            })
            .unwrap_or_default();
        let files = files
            .iter()
            .filter_map(|path| Some(self.client_uri(path)?.as_str().to_string()))
            .collect();

        (generated, files)
    }

    /// A use written in a generated string is one the rename cannot edit.
    fn check_generated(
        &self,
        old: &str,
        generated: &[Generated],
        sources: &[Source],
        renamed: &[(usize, Declared)],
        local: bool,
    ) -> Result<(), Error> {
        let member = renamed.iter().any(|(_, d)| d.member);

        for code in generated {
            let site = code.site.as_ref().and_then(|(path, start, end)| {
                let target = self.client_uri(Path::new(path))?;

                Some((target, *start, *end))
            });

            for (_, dot, backtick) in mentions(&code.text, old) {
                if dot && !member {
                    continue;
                }

                // A local is out of reach of code inserted outside its scope, unless that
                // code names it in the caller's.
                let reaches = !local
                    || backtick
                    || site.as_ref().is_some_and(|(target, start, _)| {
                        renamed.iter().any(|(home, d)| {
                            let source = &sources[*home];

                            source.uri == target.as_str()
                                && d.visible(&source.text).is_none_or(|v| v.holds(*start))
                        })
                    });

                if reaches {
                    let place = site
                        .as_ref()
                        .and_then(|(target, start, _)| {
                            let source = sources.iter().find(|s| s.uri == target.as_str())?;

                            Some(format!(" at {}", source.place(*start)))
                        })
                        .unwrap_or_default();

                    return Err(Error::RenameRefused(format!(
                        "`{old}` is also written in the code of an `#insert`ed or added string{place}, which a rename cannot edit"
                    )));
                }
            }
        }

        Ok(())
    }
}

/// Refuses when giving `declared` (in `sources[home]`) the name `new` would declare a name
/// twice, or move a use of either name to the other declaration.
fn check_capture(
    old: &str,
    new: &str,
    sources: &[Source],
    home: usize,
    declared: &Declared,
) -> Result<(), Error> {
    let name = Sym::intern(new);
    let refused = |why: String| {
        Err(Error::RenameRefused(format!(
            "renaming `{old}` to `{new}` {why}"
        )))
    };
    let scope = declared.visible(&sources[home].text);
    let local = declared.container.is_some() && !declared.member;

    for (index, source) in sources.iter().enumerate() {
        if local && index != home {
            continue;
        }

        let here = index == home;
        let others = source.scopes.declarations(name);
        let mentioned = mentions(&source.text, new);

        // Declared twice in one scope.
        for other in &others {
            let same = match (declared.container, other.container) {
                (None, None) => true,
                (a, b) => here && a == b,
            };

            if same && other.member == declared.member {
                return refused(format!(
                    "declares it twice: it is already declared at {}",
                    source.place(other.at.start)
                ));
            }
        }

        // The regions where the renamed declaration is visible in this source.
        let mut regions: Vec<Option<Span>> = Vec::new();
        let bare: Vec<Span> = source
            .edits
            .iter()
            .copied()
            .filter(|&e| {
                let dot = source.text[..e.start].trim_end().ends_with('.');

                !(dot || source.scopes.labels.contains(&e) || here && e.start == declared.at.start)
            })
            .collect();

        if scope.is_none() {
            regions.push(None);
        } else if here {
            regions.push(scope);
        }

        if declared.member {
            // Members reach further through `using`: the procedures that use one bare.
            let around = |at: usize| {
                source
                    .scopes
                    .procedures
                    .iter()
                    .copied()
                    .filter(|p| p.holds(at))
                    .min_by_key(|p| p.end - p.start)
            };
            let through = bare
                .iter()
                .map(|e| e.start)
                .chain(source.scopes.usings.iter().copied());

            regions.extend(through.filter_map(around).map(Some));
        }

        // A use of another declaration that the renamed one would take over.
        for &(at, dot, _) in &mentioned {
            if dot || source.scopes.labels.contains(&at) || others.iter().any(|d| d.at == at) {
                continue;
            }

            let nearest = others
                .iter()
                .filter_map(|d| d.visible(&source.text))
                .filter(|v| v.holds(at.start))
                .min_by_key(|v| v.end - v.start);
            let taken = regions.iter().any(|&region| {
                region.is_none_or(|r| r.holds(at.start))
                    && match (region, nearest) {
                        (_, None) => true,
                        (Some(mine), Some(theirs)) => mine.within(theirs),
                        (None, Some(_)) => false,
                    }
            });

            if taken {
                let from = others
                    .iter()
                    .find(|d| d.visible(&source.text) == nearest)
                    .or_else(|| others.iter().find(|d| d.container.is_none()))
                    .map(|d| format!(" (declared at {})", source.place(d.at.start)))
                    .or_else(|| {
                        sources.iter().find_map(|s| {
                            let d = s
                                .scopes
                                .declarations(name)
                                .into_iter()
                                .find(|d| d.container.is_none())?;

                            Some(format!(" (declared at {})", s.place(d.at.start)))
                        })
                    })
                    .unwrap_or_default();

                return refused(format!(
                    "would capture the `{new}` used at {}{from}",
                    source.place(at.start)
                ));
            }
        }

        // A use of the renamed declaration that another one would take over.
        for other in &others {
            let Some(theirs) = other.visible(&source.text) else {
                continue;
            };
            let nearer = |at: usize| {
                theirs.holds(at)
                    && match scope {
                        None => true,
                        // Through `using`, a member is further off than any local.
                        Some(mine) => theirs.within(mine) || (declared.member && !mine.holds(at)),
                    }
            };

            if let Some(at) = bare.iter().find(|e| nearer(e.start)) {
                return refused(format!(
                    "makes the use at {} refer to the `{new}` declared at {}",
                    source.place(at.start),
                    source.place(other.at.start)
                ));
            }
        }
    }

    Ok(())
}
