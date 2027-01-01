//! The one walker of paths through statements, for rules that ask whether something happens on
//! every path: is a lock given back, is a value freed.
//!
//! [`follow`] knows how control moves: statements in sequence, blocks, both sides of an `if`,
//! the bodies of loops, `switch` cases and `#if` branches, `return`, and a `break` or
//! `continue` that leaves the statements it was given. A rule implements [`Follow`] to say what
//! a statement does to its state and what to make of an exit.
use jaic::ast::{Expr, Stmt, StmtKind as S};
use jaic::intern::Sym;

/// The state a path reaches a compound statement with, and the one its parts start from.
pub(crate) struct Enter<S> {
    /// What holds whichever way the statement goes.
    pub before: S,
    /// What holds inside it, such as under its condition.
    pub inside: S,
}

impl<S: Copy> Enter<S> {
    pub(crate) fn same(state: S) -> Self {
        Self {
            before: state,
            inside: state,
        }
    }
}

pub(crate) trait Follow<'a> {
    type State: Copy;

    /// The state after `s`, a statement with no paths inside it (or one not looked into).
    fn step(&mut self, s: &'a Stmt, state: Self::State) -> Self::State;

    /// A path leaves at `s`: a `return`, or a `break` or `continue` out of the statements
    /// followed. Gives `None`, unless the rule cannot tell that the path has ended and goes
    /// on with a state of its own.
    fn exit(&mut self, s: &'a Stmt, state: Self::State) -> Option<Self::State>;

    /// A path reaches `s`, which holds statements of its own: an `if`, a loop, a `switch`, an
    /// `#if` or a `push_context`. `None` to take it as one statement ([`Follow::step`]).
    fn enter(&mut self, s: &'a Stmt, state: Self::State) -> Option<Enter<Self::State>>;

    /// The state after an `if` entered with `before`, given where each side ends up (`None`:
    /// every path of it left). A missing `else` is a side that does nothing.
    fn join(
        &mut self,
        cond: &'a Expr,
        before: Self::State,
        then: Option<Self::State>,
        other: Option<Self::State>,
    ) -> Option<Self::State>;

    /// The state after a loop, `switch`, `#if` or `push_context` entered with `before`.
    fn after(&mut self, s: &'a Stmt, before: Self::State) -> Self::State {
        self.step(s, before)
    }
}

/// The state where `stmts` falls through from `state`, or `None` when every path leaves.
pub(crate) fn follow<'a, F: Follow<'a>>(
    rule: &mut F,
    stmts: &'a [Stmt],
    state: F::State,
) -> Option<F::State> {
    Walker {
        rule,
        loops: Vec::new(),
    }
    .list(stmts, state)
}

struct Walker<'r, F> {
    rule: &'r mut F,
    /// The names of the loops entered, which a `break` or `continue` may name.
    loops: Vec<Sym>,
}

impl<'a, F: Follow<'a>> Walker<'_, F> {
    fn list(&mut self, stmts: &'a [Stmt], mut state: F::State) -> Option<F::State> {
        for s in stmts {
            state = self.statement(s, state)?;
        }

        Some(state)
    }

    fn statement(&mut self, s: &'a Stmt, state: F::State) -> Option<F::State> {
        match &s.kind {
            S::Return {
                ..
            } => self.rule.exit(s, state),
            S::Break(label) | S::Continue(label) => {
                if label.map_or(self.loops.is_empty(), |l| !self.loops.contains(&l.name)) {
                    return self.rule.exit(s, state);
                }

                None
            }
            S::Block(b) => self.list(&b.stmts, state),
            S::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let Some(enter) = self.rule.enter(s, state) else {
                    return Some(self.rule.step(s, state));
                };
                let then = self.statement(then_branch, enter.inside);
                let other = match else_branch {
                    Some(e) => self.statement(e, enter.inside),
                    None => Some(enter.inside),
                };

                self.rule.join(cond, enter.before, then, other)
            }
            S::While(_)
            | S::For(_)
            | S::Switch(_)
            | S::StaticSwitch(_)
            | S::StaticIf(_)
            | S::PushContext(_) => {
                let Some(enter) = self.rule.enter(s, state) else {
                    return Some(self.rule.step(s, state));
                };

                self.parts(s, enter.inside);
                Some(self.rule.after(s, enter.before))
            }
            _ => Some(self.rule.step(s, state)),
        }
    }

    /// Follows each part of `s` from `state`, for the exits inside.
    fn parts(&mut self, s: &'a Stmt, state: F::State) {
        match &s.kind {
            S::While(w) => {
                // An unnamed `while` still keeps a bare `break` inside it.
                let name = w.label.map_or_else(|| Sym::intern(""), |l| l.name);

                self.looped(name, &w.body, state);
            }
            S::For(f) => {
                let name = f.it.map_or_else(|| Sym::intern("it"), |i| i.name);

                self.looped(name, &f.body, state);
            }
            S::Switch(switch) | S::StaticSwitch(switch) => {
                for case in &switch.cases {
                    self.list(&case.body, state);
                }
            }
            S::StaticIf(branches) => {
                self.list(&branches.then_branch, state);
                self.list(&branches.else_branch, state);
            }
            S::PushContext(push) => {
                self.statement(&push.body, state);
            }
            _ => {}
        }
    }

    fn looped(&mut self, name: Sym, body: &'a Stmt, state: F::State) {
        self.loops.push(name);
        self.statement(body, state);
        self.loops.pop();
    }
}
