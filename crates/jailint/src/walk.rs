//! One walk over a file serves every rule that asks for nodes.
//!
//! A rule implements [`Rule`]: it names the kinds of node it wants and the [`Code`] it may be
//! given, and is handed each such node with its ancestors and its procedure. This module alone
//! decides what a rule gets to see, so no rule repeats those tests:
//!
//! - **Procedures.** [`Code`] says which: every body as written, those outside macros, those
//!   with one meaning, or those the compiler checked whole.
//! - **The top level** ([`Rule::TOP_LEVEL`]).
//! - **Reused findings.** A rule of procedure scope is not given the procedures whose findings
//!   the last pass kept (`crate::reuse`).
//!
//! Each node is visited once, whatever the number of rules: the file's top-level statements,
//! then each procedure body in turn (a nested procedure is a body of its own, and ancestors
//! start again there).
use std::marker::PhantomData;

use jaic::ast::walk::{Node, walk_node};
use jaic::ast::{ExprKind as E, Stmt, StmtKind as S};
use jaic::lints::Category;
use jaic::source::Span;

use crate::Finding;
use crate::rules::Scope;
use crate::syntax::{Cx, ProcSite};

/// What a rule can ask to be given.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A procedure with a body, before the nodes of that body ([`Rule::procedure`]).
    Procedure,
    /// A list of statements: a procedure body, a block, a `case` or an `#if` branch
    /// ([`Rule::list`]).
    List,
    Binary,
    Call,
    Ifx,
    Assign,
    Decl,
    If,
    Switch,
    While,
    For,
    /// Every expression, for a rule that reads several sorts of them.
    Expr,
    /// Every statement.
    Stmt,
}

const KINDS: usize = Kind::Stmt as usize + 1;

fn kind(node: Node<'_>) -> Option<Kind> {
    Some(match node {
        Node::Expr(e) => match e.kind {
            E::Binary(..) => Kind::Binary,
            E::Call {
                ..
            } => Kind::Call,
            E::Ifx {
                ..
            } => Kind::Ifx,
            _ => return None,
        },
        Node::Stmt(s) => match s.kind {
            S::Assign {
                ..
            } => Kind::Assign,
            S::Decl(_) => Kind::Decl,
            S::If {
                ..
            } => Kind::If,
            S::Switch(_) => Kind::Switch,
            S::While(_) => Kind::While,
            S::For(_) => Kind::For,
            _ => return None,
        },
    })
}

/// Which procedure bodies a rule may be given.
pub(crate) trait Code {
    fn admits(procedure: &ProcSite) -> bool;
}

/// Code as the file writes it: macros, polymorphs and bodies that failed to check included.
/// For rules about spelling, which read no types or treat a missing type as unknown.
pub(crate) struct Written;

/// Written code outside macros: for rules that read what names mean, which in a macro's body is
/// up to where it is expanded.
pub(crate) struct OwnCode;

/// Bodies whose types mean one thing: neither polymorphic nor a macro. A body that failed to
/// check lacks the types of what was not reached, so a rule skips an expression with none.
pub(crate) struct Typed;

/// Bodies the compiler checked, at least in part, macros left out. A rule asks
/// [`At::checked`] of the code it reads.
pub(crate) struct Checked;

/// Bodies the compiler checked to the end, macros left out: for rules that must have seen
/// everything the procedure does.
pub(crate) struct Whole;

impl Code for Written {
    fn admits(_: &ProcSite) -> bool {
        true
    }
}

impl Code for OwnCode {
    fn admits(p: &ProcSite) -> bool {
        !p.is_macro
    }
}

impl Code for Typed {
    fn admits(p: &ProcSite) -> bool {
        p.typed()
    }
}

impl Code for Checked {
    fn admits(p: &ProcSite) -> bool {
        !p.is_macro && (p.clean || p.checked_until.is_some())
    }
}

impl Code for Whole {
    fn admits(p: &ProcSite) -> bool {
        p.clean && !p.is_macro
    }
}

/// Where a node is: the file (through [`Cx`]), the ancestors and the procedure.
pub(crate) struct At<'w, 'a> {
    pub cx: &'w Cx<'a>,
    /// The ancestors, outermost first, up to the procedure body or the top level.
    pub up: &'w [Node<'a>],
    /// The procedure whose body holds the node; `None` at the top level.
    pub procedure: Option<&'w ProcSite<'a>>,
}

impl<'a> At<'_, 'a> {
    /// The compiler checked the code at `span` (`false` at the top level).
    pub(crate) fn checked(&self, span: Span) -> bool {
        self.procedure.is_some_and(|p| p.checked(span))
    }

    /// The statements that follow `s`, the node at hand, in its list.
    pub(crate) fn following(&self, s: &'a Stmt) -> &'a [Stmt] {
        let after = |list: &'a [Stmt]| {
            let at = list.iter().position(|other| std::ptr::eq(other, s))?;

            Some(&list[at + 1..])
        };
        let found = match self.up.last() {
            None => self.procedure.and_then(|p| after(&p.body.stmts)),
            Some(Node::Stmt(owner)) => {
                let mut found = None;

                inner_lists(owner, &mut |list| found = found.or_else(|| after(list)));
                found
            }
            Some(Node::Expr(_)) => None,
        };

        found.unwrap_or_default()
    }
}

impl<'a> std::ops::Deref for At<'_, 'a> {
    type Target = Cx<'a>;

    fn deref(&self) -> &Cx<'a> {
        self.cx
    }
}

/// A rule that is given nodes. One value lives for the pass over one file, so a rule may keep
/// what it learned between nodes.
pub(crate) trait Rule: Default + 'static {
    /// The procedure bodies the rule may see.
    type Code: Code;
    /// What it wants to be given.
    const ON: &'static [Kind];
    /// Whether it also wants the file's top-level statements.
    const TOP_LEVEL: bool = false;

    /// A statement or expression of a kind in [`Rule::ON`], parents first.
    fn node<'a>(&mut self, _at: &At<'_, 'a>, _node: Node<'a>, _out: &mut Vec<Finding>) {
    }

    /// A statement list, for [`Kind::List`]. `at.up` is that of the statement holding the list.
    fn list<'a>(&mut self, _at: &At<'_, 'a>, _list: &'a [Stmt], _out: &mut Vec<Finding>) {
    }

    /// A procedure, for [`Kind::Procedure`].
    fn procedure<'a>(&mut self, _cx: &Cx<'a>, _p: &ProcSite<'a>, _out: &mut Vec<Finding>) {
    }
}

/// Whether the rules of `category` run in a generated file. Nobody edits one by hand, so what
/// is about how its code reads, or about what a project chooses to avoid, is not checked there.
/// This is the only place that decides it, for the rules of the walk and for the others.
pub(crate) fn runs_in_generated_files(category: Category) -> bool {
    match category {
        Category::Correctness | Category::Suspicious | Category::Complexity | Category::Perf => {
            true
        }
        Category::Style | Category::Pedantic | Category::Restriction => false,
    }
}

/// [`Rule`] without its associated items, so rules of different types run together.
pub(crate) trait Running {
    fn on(&self) -> &'static [Kind];
    fn top_level(&self) -> bool;
    fn admits(&self, p: &ProcSite) -> bool;
    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>);
    fn list<'a>(&mut self, at: &At<'_, 'a>, list: &'a [Stmt], out: &mut Vec<Finding>);
    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, out: &mut Vec<Finding>);
}

impl<R: Rule> Running for R {
    fn on(&self) -> &'static [Kind] {
        R::ON
    }

    fn top_level(&self) -> bool {
        R::TOP_LEVEL
    }

    fn admits(&self, p: &ProcSite) -> bool {
        R::Code::admits(p)
    }

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        Rule::node(self, at, node, out);
    }

    fn list<'a>(&mut self, at: &At<'_, 'a>, list: &'a [Stmt], out: &mut Vec<Finding>) {
        Rule::list(self, at, list, out);
    }

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, out: &mut Vec<Finding>) {
        Rule::procedure(self, cx, p, out);
    }
}

/// How a registry entry names a [`Rule`].
#[derive(Clone, Copy)]
pub(crate) struct Nodes {
    start: fn() -> Box<dyn Running>,
}

fn start<R: Rule>() -> Box<dyn Running> {
    Box::new(R::default())
}

impl Nodes {
    pub(crate) const fn of<R: Rule>() -> Self {
        Self {
            start: start::<R>,
        }
    }
}

/// A rule taking part in a walk, and what it has found.
pub(crate) struct Active {
    rule: Box<dyn Running>,
    scope: Scope,
    pub found: Vec<Finding>,
}

impl Active {
    pub(crate) fn new(nodes: Nodes, scope: Scope) -> Self {
        Self {
            rule: (nodes.start)(),
            scope,
            found: Vec::new(),
        }
    }
}

/// The rules to call for each kind of node, for one root.
#[derive(Default)]
struct Table([Vec<usize>; KINDS]);

impl Table {
    fn fill(&mut self, rules: &[Active], wants: impl Fn(&Active) -> bool) {
        for list in &mut self.0 {
            list.clear();
        }

        for (i, active) in rules.iter().enumerate() {
            if wants(active) {
                for &kind in active.rule.on() {
                    self.0[kind as usize].push(i);
                }
            }
        }
    }

    fn of(&self, kind: Kind) -> &[usize] {
        &self.0[kind as usize]
    }

    fn is_empty(&self) -> bool {
        self.0.iter().all(Vec::is_empty)
    }
}

struct Walk<'w, 'a> {
    cx: &'w Cx<'a>,
    rules: &'w mut [Active],
    table: Table,
    procedure: Option<&'w ProcSite<'a>>,
    stack: Vec<Node<'a>>,
    _file: PhantomData<&'a ()>,
}

impl<'a> Walk<'_, 'a> {
    /// `stmts` and everything under them.
    fn root(&mut self, stmts: &'a [Stmt]) {
        let Self {
            cx,
            rules,
            table,
            procedure,
            stack,
            ..
        } = self;
        let (cx, procedure) = (*cx, *procedure);
        let mut visit = |node: Node<'a>, up: &[Node<'a>]| {
            let at = At {
                cx,
                up,
                procedure,
            };

            let any = match node {
                Node::Expr(_) => Kind::Expr,
                Node::Stmt(_) => Kind::Stmt,
            };

            for kind in kind(node).into_iter().chain([any]) {
                for &i in table.of(kind) {
                    let active = &mut rules[i];

                    active.rule.node(&at, node, &mut active.found);
                }
            }

            if !table.of(Kind::List).is_empty()
                && let Node::Stmt(s) = node
            {
                inner_lists(s, &mut |list| {
                    for &i in table.of(Kind::List) {
                        let active = &mut rules[i];

                        active.rule.list(&at, list, &mut active.found);
                    }
                });
            }

            true
        };

        for s in stmts {
            walk_node(Node::Stmt(s), stack, &mut visit);
        }
    }
}

/// The statement lists `s` holds directly.
fn inner_lists<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a [Stmt])) {
    match &s.kind {
        S::Block(b) => f(&b.stmts),
        S::Switch(switch) | S::StaticSwitch(switch) => {
            for case in &switch.cases {
                f(&case.body);
            }
        }
        S::StaticIf(branches) => {
            f(&branches.then_branch);
            f(&branches.else_branch);
        }
        _ => {}
    }
}

/// Runs `rules` over the file of `cx`, each finding kept with its rule. Returns `false` when
/// `jaic::interrupt` stopped the walk.
pub(crate) fn run(cx: &Cx, rules: &mut [Active]) -> bool {
    if rules.is_empty() {
        return true;
    }

    let mut walk = Walk {
        cx,
        rules,
        table: Table::default(),
        procedure: None,
        stack: Vec::new(),
        _file: PhantomData,
    };

    walk.table.fill(walk.rules, |a| a.rule.top_level());

    if !walk.table.is_empty() {
        walk.root(cx.stmts);
    }

    for p in &cx.procs {
        if jaic::interrupt::should_stop() {
            return false;
        }

        let reused = !cx.unreused(p.header.span.start as usize);

        walk.table.fill(walk.rules, |a| {
            a.rule.admits(p) && !(reused && a.scope == Scope::Procedure)
        });

        if walk.table.is_empty() {
            continue;
        }

        for &i in walk.table.of(Kind::Procedure) {
            let active = &mut walk.rules[i];

            active.rule.procedure(cx, p, &mut active.found);
        }

        let at = At {
            cx,
            up: &[],
            procedure: Some(p),
        };

        for &i in walk.table.of(Kind::List) {
            let active = &mut walk.rules[i];

            active.rule.list(&at, &p.body.stmts, &mut active.found);
        }

        walk.procedure = Some(p);
        walk.root(&p.body.stmts);
    }

    true
}
