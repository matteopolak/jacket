//! Whether code that has yet to run can reach a syntax node a global variable keeps.
//!
//! A run's own reads are known before it starts, those through a global included. What a later
//! run reads is not, so a message must leave nothing out if one can get at the node. It has to
//! name the variable, or something that names it: that is looked up in the text of the program,
//! where every use is written, in code nothing has checked yet too.
use crate::fxhash::HashSet;
use crate::sema::scope::PendingState;
use crate::sema::{Compiler, FileId, Span, Sym, ast, procs};

/// A top-level statement and the names its text uses.
struct Item<'a> {
    names: Vec<Sym>,
    words: HashSet<&'a str>,
    /// The words of its strings, which the program may insert as code later.
    quoted: HashSet<&'a str>,
    /// It does nothing by itself any more: a procedure whose reads are known (another item has to
    /// call it), or a `#run` that has started.
    settled: bool,
}

impl Compiler {
    /// Whether something that names one of the variables `kept`, directly or through what it
    /// calls, can still start. `started`: the runs that have.
    pub(super) fn kept_nodes_are_read_later(
        &self,
        kept: &HashSet<Sym>,
        started: &HashSet<Span>,
    ) -> bool {
        if self.may_load_more() {
            return true;
        }

        let mut items = Vec::new();

        for file in 0..self.src.sources.len() {
            let file = FileId(file as u32);

            // A library cannot name the program's variables.
            if !self.is_library_file(file)
                && self.items_of(file, kept, started, &mut items).is_none()
            {
                return true;
            }
        }

        let mut reaching: HashSet<&str> = kept.iter().map(|name| name.as_str()).collect();

        loop {
            if items
                .iter()
                .any(|item| item.quoted.iter().any(|word| reaching.contains(word)))
            {
                return true;
            }

            let found = items
                .iter()
                .position(|item| item.words.iter().any(|word| reaching.contains(word)));
            let Some(item) = found.map(|at| items.swap_remove(at)) else {
                return false;
            };

            if !item.settled {
                return true;
            }

            reaching.extend(item.names.iter().map(|name| name.as_str()));
        }
    }

    /// Whether an `#if` of the program that is not decided yet has a file to load.
    fn may_load_more(&self) -> bool {
        self.ns
            .scopes
            .iter()
            .flat_map(|scope| &scope.pending)
            .any(|item| {
                let span = item.stmt.span;

                item.state != PendingState::Done
                    && !self.is_library_file(span.file)
                    && self.src.sources.snippet(span).contains("#load")
            })
    }

    /// `None` when the file does not parse, so nothing is known of it.
    fn items_of<'a>(
        &'a self,
        file: FileId,
        kept: &HashSet<Sym>,
        started: &HashSet<Span>,
        items: &mut Vec<Item<'a>>,
    ) -> Option<()> {
        let text: &str = &self.src.sources.get(file).text;
        let parsed = crate::parser::parse_file(file, text).ok()?;
        let tokens = crate::lexer::lex(file, text).ok()?;
        let known = self.procedures_known(file);
        let first = items.len();
        let starts: Vec<u32> = parsed
            .stmts
            .iter()
            .map(|stmt| ast::walk::extent(stmt.into()).start)
            .collect();

        for (at, stmt) in parsed.stmts.iter().enumerate() {
            let (names, value) = match &stmt.kind {
                ast::StmtKind::Decl(decl) => (
                    decl.names.iter().map(|name| name.name).collect(),
                    decl.value.get(),
                ),
                ast::StmtKind::Run(expr) => (Vec::new(), Some(&**expr)),
                _ => (Vec::new(), None),
            };
            let settled = match value.map(|value| (&value.kind, value.span)) {
                Some((ast::ExprKind::Proc(_), _)) => {
                    let end = starts.get(at + 1).copied().unwrap_or(u32::MAX);

                    known.iter().any(|(name, start)| {
                        names.contains(name) && (starts[at]..end).contains(start)
                    })
                }
                Some((
                    ast::ExprKind::Run {
                        ..
                    },
                    span,
                )) => started.contains(&span),
                _ => false,
            };

            items.push(Item {
                names,
                words: HashSet::default(),
                quoted: HashSet::default(),
                settled,
            });
        }

        for token in &tokens {
            let at = starts.partition_point(|&start| start <= token.span.start);
            let Some(item) = at.checked_sub(1).map(|at| &mut items[first + at]) else {
                continue;
            };
            let word = &text[token.span.start as usize..token.span.end as usize];

            if word.starts_with(|c: char| c.is_alphabetic() || c == '_') {
                // `a\ b` spells the name `ab`.
                if word.contains('\\') {
                    return None;
                }

                item.words.insert(word);
            } else {
                item.quoted
                    .extend(word.split(|c: char| !(c.is_alphanumeric() || c == '_')));
            }
        }

        // A variable that keeps a node is found by its name; what matters is its initializer.
        for item in &mut items[first..] {
            for name in item.names.iter().filter(|name| kept.contains(name)) {
                item.words.remove(name.as_str());
            }
        }

        Some(())
    }

    /// The procedures of `file` that have no more reads to note, and where each starts: checked,
    /// or generic (each use of it is checked with the code that uses it).
    fn procedures_known(&self, file: FileId) -> HashSet<(Sym, u32)> {
        self.pr
            .procs
            .iter()
            .filter(|p| p.span.file == file && p.generic.is_none())
            .filter(|p| {
                p.is_poly
                    || p.is_macro
                    || !p.lit.has_body()
                    || p.body_state == procs::BodyState::Done
            })
            .map(|p| (p.name, p.span.start))
            .collect()
    }
}
