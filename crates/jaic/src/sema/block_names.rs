//! A name means one thing in a block.
//!
//! A constant or procedure written in a block is seen by the code above it. One that a macro, an
//! `#insert` statement or a `#if` declares is not known before it is reached, so each lookup a body
//! makes for a name declared further out is logged. Declaring the name in a block such a lookup
//! passed through is an error. Variables are ordered, so they may shadow a name already used.
//!
//! No block stays open after the outermost check of a block's statements
//! ([`Compiler::with_open_block`]), so the entries made during it are dropped there. The log stays
//! as large as one body's, however many bodies a program has or an editor checks again.
//!
//! ```text
//! K :: 7;
//! main :: () {
//!     x := K;     // logs a lookup of `K` from this block
//!     declare();  // `K :: 5` in the macro is an error
//! }
//! ```
use super::scope::{EntityId, Found, ScopeKind, may_overload};
use super::{Compiler, Diagnostic, Result, ScopeId, Span, Sym, ast};
use crate::diagnostics::Code;
use crate::fxhash::HashMap;

/// A lookup from a body that found a name declared outside its own scope.
#[derive(Clone, Copy)]
pub(in crate::sema) struct OuterUse {
    /// Where the lookup started.
    from: ScopeId,
    /// What the name meant; `None` for a member reached through a `using`.
    outer: Option<EntityId>,
    /// The statement that used it.
    stmt: Option<Span>,
}

/// The outer names bodies have used. Every body logs them and few declarations ever ask, so
/// logging only appends; the index by name is made when a declaration is checked against it.
#[derive(Default)]
pub(in crate::sema) struct OuterUses {
    log: Vec<(Sym, OuterUse)>,
    by_name: HashMap<Sym, Vec<OuterUse>>,
    indexed: usize,
    /// How many checks of a block's statements are running, one inside another.
    open: u32,
}

impl OuterUses {
    /// Drops the entries logged since `mark`.
    fn truncate(&mut self, mark: usize) {
        // The index holds each name's entries in log order: the dropped ones are its last.
        for (name, _) in self.log.get(mark..self.indexed).unwrap_or_default() {
            if let Some(uses) = self.by_name.get_mut(name) {
                uses.pop();
            }
        }

        self.indexed = self.indexed.min(mark);
        self.log.truncate(mark);
    }

    fn named(&mut self, name: Sym) -> &[OuterUse] {
        for &(name, earlier) in &self.log[self.indexed..] {
            self.by_name.entry(name).or_default().push(earlier);
        }

        self.indexed = self.log.len();
        self.by_name.get(&name).map_or(&[], Vec::as_slice)
    }
}

/// What adds a declaration to a block that is being checked.
#[derive(Clone, Copy)]
pub(in crate::sema) enum DeclaredBy {
    Macro,
    Insert,
    StaticIf,
}

impl Compiler {
    /// How many lookups of outer names are held for the blocks still being checked.
    ///
    /// ```ignore
    /// let before = compiler.outer_uses_logged();
    /// compiler.ide_replace_body(id, &text, body)?;
    /// assert_eq!(compiler.outer_uses_logged(), before);
    /// ```
    pub fn outer_uses_logged(&self) -> usize {
        self.ns.outer_uses.log.len()
    }

    /// Run `check`, which checks the statements of a body block and may lower other bodies on
    /// the way. What it logged is dropped after it unless a block further out is still open: a
    /// `#run { }` block stays open as the procedures declared in it are lowered.
    ///
    /// ```ignore
    /// self.with_open_block(|c| c.check_block_stmts(&mut f, scope, &block.stmts))?;
    /// ```
    pub(in crate::sema) fn with_open_block<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
        let mark = self.ns.outer_uses.log.len();

        self.ns.outer_uses.open += 1;
        let result = check(self);

        self.ns.outer_uses.open -= 1;

        if self.ns.outer_uses.open == 0 {
            self.ns.outer_uses.truncate(mark);
        }

        result
    }

    /// Log `name`, looked up from the body scope `from` as `found`, if it is declared further out.
    pub(in crate::sema) fn note_outer_use(&mut self, from: ScopeId, name: Sym, found: &Found) {
        if matches!(
            self.scope(from).kind,
            ScopeKind::Root | ScopeKind::Module | ScopeKind::File
        ) {
            return;
        }

        let outer = match found {
            Found::Entities(ids) => match ids.first() {
                Some(&id) if self.entity(id).scope != from => Some(id),
                _ => return,
            },
            Found::Using(..) => None,
        };
        let earlier = OuterUse {
            from,
            outer,
            stmt: self.pr.stmt_span,
        };

        self.ns.outer_uses.log.push((name, earlier));
    }

    /// The first logged lookup of `name` that went through `block` to a declaration outside it.
    fn first_use_through(&mut self, block: ScopeId, name: Sym) -> Option<OuterUse> {
        let scopes = &self.ns.scopes;
        let entities = &self.ns.entities;

        self.ns
            .outer_uses
            .named(name)
            .iter()
            .find(|earlier| {
                let home = earlier.outer.map(|id| entities[id.0 as usize].scope);
                let chain =
                    std::iter::successors(Some(earlier.from), |s| scopes[s.0 as usize].parent);

                for scope in chain {
                    // A `using` member may come from any scope that has a `using`.
                    let brought =
                        earlier.outer.is_none() && !scopes[scope.0 as usize].usings.is_empty();

                    if home == Some(scope) || brought {
                        return false;
                    }

                    if scope == block {
                        return true;
                    }
                }

                false
            })
            .copied()
    }

    /// [`Self::check_unused_outside`] for the constants `stmts` declare in `block`, which is about
    /// to be checked with them in it. Backticked ones go to a macro's caller and are checked there.
    pub(in crate::sema) fn check_constants_added(
        &mut self,
        block: ScopeId,
        stmts: &[ast::Stmt],
        by: (Span, DeclaredBy),
    ) -> Result<()> {
        for stmt in stmts {
            if let ast::StmtKind::Decl(decl) = &stmt.kind
                && decl.kind == ast::DeclKind::Const
                && !decl.backtick
            {
                for name in &decl.names {
                    self.check_unused_outside(block, name, decl, by)?;
                }
            }
        }

        Ok(())
    }

    /// Refuse to declare `name` of the constant `decl` in `block` when the block has already used
    /// it for something outside. A procedure may still join outer procedures as an overload.
    /// `at` is what declares it: the macro call, the `#insert` or the `#if`'s condition.
    pub(in crate::sema) fn check_unused_outside(
        &mut self,
        block: ScopeId,
        name: &ast::Ident,
        decl: &ast::Decl,
        (at, by): (Span, DeclaredBy),
    ) -> Result<()> {
        let Some(earlier) = self.first_use_through(block, name.name) else {
            return Ok(());
        };
        let text = name.name.as_str();
        let overload = may_overload(decl)
            && earlier
                .outer
                .is_some_and(|id| self.overloadable_or_alias(id));

        if text == "_" || overload {
            return Ok(());
        }

        let mut error = Diagnostic::new(
            Code::DeclaredAfterOuterUse,
            name.span,
            format!("`{text}` already means the outer declaration in this block"),
        )
        .with_label("cannot be declared here");

        if let Some(stmt) = earlier.stmt {
            error = error.with_note(
                self.word_in(stmt, text),
                format!("`{text}` is used here, before this declaration is added"),
            );
        }

        if let Some(declared) = earlier.outer.map(|id| self.entity(id).span)
            && declared != Span::NONE
        {
            error = error.with_note(declared, format!("the outer `{text}` is declared here"));
        }

        error = error.with_note(
            at,
            match by {
                DeclaredBy::Macro => format!("the macro that declares `{text}` is expanded here"),
                DeclaredBy::Insert => format!("this `#insert` declares `{text}`"),
                DeclaredBy::StaticIf => format!("this `#if` declares `{text}`"),
            },
        );
        Err(Box::new(error))
    }

    /// Where `word` is first written in `span`, or all of `span` when it is not.
    fn word_in(&self, span: Span, word: &str) -> Span {
        let source = &self.src.sources.get(span.file).text;
        let Some(text) = source.get(span.start as usize..span.end as usize) else {
            return span;
        };
        let part_of_name = |c: char| c.is_alphanumeric() || c == '_';
        let found = text.match_indices(word).find(|&(i, _)| {
            !text[..i].ends_with(part_of_name) && !text[i + word.len()..].starts_with(part_of_name)
        });

        match found {
            Some((i, _)) => {
                let start = span.start + i as u32;

                Span {
                    start,
                    end: start + word.len() as u32,
                    ..span
                }
            }
            None => span,
        }
    }
}
