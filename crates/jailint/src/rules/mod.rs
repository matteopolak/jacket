//! The rules. Each lives in its own module, documented with why it exists; [`RULES`] lists
//! them with their default levels.
//!
//! A new rule is a file here with module docs (what `--explain` prints) and an `INFO` entry, a line
//! in the `rules!` list, and good and bad programs in `tests/lint/<rule>/`. A rule that reads the file
//! as a whole (tokens, comments, text) is a function. One that looks at code implements `walk::Rule`,
//! names the node kinds it wants in `ON`, and says through `Code` which bodies it may see, from
//! everything written to only what was checked to the end; `walk.rs` alone acts on that, and all such
//! rules share one walk per file. A question about every path from a point implements `paths::Follow`
//! instead of recursing over statements. Files a tool generated skip the style and pedantic rules.
use jaic::ast::walk::Node;
use jaic::ast::{BinOp, Expr, ExprKind as E, Stmt, StmtKind as S, UnOp};
use jaic::ide::Found;
use jaic::lints::{Category, LintInfo};
use jaic::sema::ProcId;
use jaic::sema::scope::EntityKind;
use jaic::source::Span;

use crate::syntax::Cx;
use crate::walk::Nodes;
use crate::{Edit, Finding, Fix, Level};

// Helpers shared by several rules; they are not rules themselves.
mod effects;
mod frees;
mod lifetime_cfg;
pub(crate) use lifetime_cfg::allocations as lifetime_allocations;
mod lifetime_help;
mod lifetime_movement;
mod lifetime_places;
pub(crate) mod lifetime_summary;
pub(crate) mod lifetime_targets;
mod local_scopes;
mod paths;

use std::cell::RefCell;
use std::rc::Rc;

use jaic::fxhash::HashMap;
use jaic::sema::Compiler;
use jaic::source::FileId;
pub(crate) use lifetime_summary::retain_compile_time_reach;

/// What the rules remember across the files of one lint run. A run makes its own, so nothing
/// a rule learned about the file system outlives it (a file edited between runs is read anew).
#[derive(Default)]
pub(crate) struct RunState {
    /// What the rules that read lifetime CFGs found, by file.
    pub(crate) cfg_findings: RefCell<HashMap<FileId, Rc<lifetime_cfg::Findings>>>,
    /// The lifetime summaries, shared with the other passes over the same compile.
    pub(crate) lifetimes: lifetime_summary::ProgramSummaries,
    pub(crate) lifetime_entry_module: Option<jaic::sema::ModuleId>,
    pub(crate) lifetime_files: jaic::fxhash::HashSet<FileId>,
    /// What the rules `jaic` owns remember across files.
    pub(crate) meaning: jaic::meaning::State,
}

impl RunState {
    pub(crate) fn new(
        lifetimes: lifetime_summary::ProgramSummaries,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Self {
        Self {
            lifetimes,
            lifetime_entry_module: entry_module,
            ..Self::default()
        }
    }

    /// Drop what this run worked out for `file`'s procedures, so a pass over it starts over.
    #[cfg(debug_assertions)]
    pub(crate) fn forget_file(&self, file: FileId) {
        self.cfg_findings.borrow_mut().remove(&file);
    }

    /// The version of the program's lifetime summaries, and whether the summary of a
    /// procedure, or with none any, changed since the summaries of a version
    /// (`Summaries::changed_since`).
    pub(crate) fn summary_changes(
        &self,
        compiler: &Compiler,
    ) -> (
        u64,
        impl Fn(Option<jaic::sema::ProcId>, u64) -> bool + use<>,
    ) {
        let summaries = self.summaries(compiler);

        (summaries.version, move |proc, version| {
            summaries.changed_since(proc, version)
        })
    }

    fn summaries(&self, compiler: &Compiler) -> std::sync::Arc<lifetime_summary::Summaries> {
        self.lifetimes
            .get(compiler, &self.lifetime_files, self.lifetime_entry_module)
    }
}

/// The check of a rule that reads the file as a whole.
pub(crate) type FileCheck = fn(&Cx, &mut Vec<Finding>);

/// A rule's check, as the registry holds it.
#[derive(Clone, Copy)]
pub struct Check(pub(crate) How);

/// How a rule looks at a file.
#[derive(Clone, Copy)]
pub(crate) enum How {
    /// Given the file, to read its tokens, comments or text, or what the whole pass made.
    File(FileCheck),
    /// Given the nodes it asks for, in the walk all such rules share (`crate::walk`).
    Nodes(Nodes),
}

impl Check {
    /// The check of a rule that the shared walk calls.
    pub(crate) const fn nodes<R: crate::walk::Rule>() -> Self {
        Check(How::Nodes(Nodes::of::<R>()))
    }
}

/// A rule as its file declares it: one that reads the whole file gives its function, one
/// that reads nodes a [`Check::nodes`].
pub(crate) type RuleInfo<C = FileCheck> = Registered<C>;

impl Registered<FileCheck> {
    /// The registry's form of a rule that reads the whole file.
    const fn registered(self) -> Registered<Check> {
        Registered {
            name: self.name,
            check: Check(How::File(self.check)),
            scope: self.scope,
        }
    }
}

impl Registered<Check> {
    const fn registered(self) -> Self {
        self
    }
}

/// A lint rule's check. Its name, group, summary and editor tag are the registry's
/// ([`jaic::lints`]); this holds what only `jailint` knows.
pub struct Registered<C> {
    /// The name used in settings, flags and `allow(...)` comments: the rule's registry entry.
    pub name: &'static str,
    pub(crate) check: C,
    /// What a finding depends on, which decides whether a pass may reuse it (`crate::reuse`).
    pub(crate) scope: Scope,
}

/// What a rule's findings depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// A finding inside a top-level statement depends only on that statement's code, the
    /// compiler's facts about it, declarations, settings and the lifetime summaries of the
    /// procedures declared in it. The rule checks only the code `Cx::checks` accepts.
    Procedure,
    /// A finding may depend on other procedures' bodies (uses counted over the file or the
    /// program, reachability) or on text outside its statement.
    File,
}

impl<C> Registered<C> {
    /// The rule's registry entry. A test requires every rule to have one.
    pub fn lint(&self) -> &'static LintInfo {
        jaic::lints::lint(self.name).expect("every rule is in the registry")
    }

    /// The rule's group; its level is the rule's default.
    pub fn category(&self) -> Category {
        self.lint().category
    }

    /// One line for `--list`.
    pub fn summary(&self) -> &'static str {
        self.lint().summary
    }

    /// Why this rule reports a finding, with an executable regression example.
    pub fn explanation(&self) -> String {
        if let Some(text) = lifetime_help::explain(self.name) {
            return text.to_owned();
        }

        let (source, example) =
            explanation_source(self.name).expect("registered rule has an example");
        let prose = source
            .lines()
            .take_while(|line| line.starts_with("//!"))
            .map(|line| {
                line.strip_prefix("//! ")
                    .unwrap_or_else(|| line.trim_start_matches("//!"))
            })
            .collect::<Vec<_>>()
            .join("\n");

        format!(
            "{}\n\nDefault: {} ({})\n\n{}\n\n{prose}\n\nExample:\n```jai\n{example}```\n",
            self.name,
            self.default().as_str(),
            self.category().as_str(),
            self.summary()
        )
    }

    /// The level the rule has when nothing configures it.
    pub fn default(&self) -> Level {
        self.lint().default
    }
}

macro_rules! rules {
    ($($vis:vis $name:ident),* $(,)?) => {
        $($vis mod $name;)*

        /// The rules, in the order `--list` shows them. A rule is added by writing its module
        /// here; the module exports its own [`RuleInfo`] as `INFO`.
        pub static RULES: &[Registered<Check>] = &[$($name::INFO.registered()),*];

        fn explanation_source(name: &str) -> Option<(&'static str, &'static str)> {
            match name {
                $(stringify!($name) => Some((include_str!(concat!(stringify!($name), ".rs")), include_str!(concat!("../../../../tests/lint/", stringify!($name), "/bad.jai")))),)*
                _ => None,
            }
        }

        /// The module of each rule in [`RULES`], for the test that names agree.
        #[cfg(test)]
        const RULE_MODULES: &[&str] = &[$(stringify!($name)),*];
    };
}

rules! {
    absurd_comparison,
    autocast_in_arg,
    almost_swapped,
    autocast_used,
    approx_constant,
    bad_bit_mask,
    assert_constant,
    banner_comment,
    bitwise_precedence,
    bool_comparison,
    bool_to_int_with_if,
    pub(crate) broken_doc_link,
    cognitive_complexity,
    constant_condition,
    context_spelling,
    defer_frees_returned,
    defer_in_loop,
    detached_doc_comment,
    double_free,
    dropped_result,
    duplicate_condition,
    element_count_as_bytes,
    enum_member_prefix,
    erasing_op,
    excessive_bools,
    excessive_nesting,
    field_reassign_with_default,
    float_loop_counter,
    exit_in_module,
    format_push_string,
    float_equality,
    freestanding,
    identical_branches,
    identical_case_bodies,
    identical_operands,
    identity_op,
    if_not_else,
    incomplete_enum_switch,
    impossible_comparison,
    index_only_loop,
    infinite_loop,
    int_plus_one,
    jaic_numeric_type,
    large_stack_array,
    integer_division_in_float,
    leaked_allocation,
    leaked_temporary,
    loop_with_break_condition,
    lossy_xx,
    manual_array_find,
    magic_number,
    manual_assign_op,
    manual_clamp,
    manual_memcpy,
    manual_index_counter,
    min_max,
    misrefactored_assign_op,
    missing_doc,
    mixed_case_hex_literals,
    modified_range_bound,
    narrow_pointers,
    needless_bool,
    neg_cmp_float,
    needless_continue,
    neg_multiply,
    no_effect,
    note_ends_with_separator,
    pub(crate) platform_leak,
    pointer_into_resizable,
    pointer_lifetime,
    print_in_module,
    push_in_static_if,
    range_past_count,
    redundant_alias,
    redundant_deref,
    redundant_cast,
    remove_in_for,
    returned_local_address,
    reversed_range,
    self_assignment,
    shift_overflow,
    shadowed_it,
    shadowed_local,
    single_case_switch,
    string_literal_write,
    temp_storage_escape,
    todo_marker,
    too_many_arguments,
    unchecked_directive,
    unclosed_resource,
    unconditional_recursion,
    uninit_read,
    union_read,
    pub(crate) unportable_asm,
    pub(crate) unportable_run,
    unnecessary_force_cast,
    unnecessary_semicolon,
    unpaired_lock,
    unsigned_range_end_minus_one,
    unreadable_literal,
    useless_format,
    useless_resizable,
    use_after_free,
    using_pollution,
    wrapping_constant,
    zero_ptr,
}

/// How an expression that denotes a place is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlaceUse {
    Read,
    /// Assigned to, or a part of it is.
    Write,
    /// Its address (or the address of a part) is taken: it may be written through.
    Address,
}

/// How the expression `node` (whose ancestors are `chain`, outermost first) is used: the
/// access path it heads (`x`, `x.a`, `x[1].b`) decides.
pub(crate) fn place_use(node: &Expr, chain: &[Node<'_>]) -> PlaceUse {
    let mut cur = node;
    let mut i = chain.len();

    while i > 0 {
        i -= 1;

        match chain[i] {
            Node::Expr(p) => match &p.kind {
                E::Member(base, ..) if base.span == cur.span => cur = p,
                E::Index(base, _) if base.span == cur.span => cur = p,
                E::Unary(UnOp::Star, inner) if inner.span == cur.span => return PlaceUse::Address,
                // `x.*`: the pointer's target; writes go elsewhere.
                _ => return PlaceUse::Read,
            },
            Node::Stmt(s) => {
                return match &s.kind {
                    S::Assign {
                        lhs, ..
                    } if lhs.iter().any(|l| l.span == cur.span) => PlaceUse::Write,
                    S::For(f) if f.by_pointer || f.pointer_if.is_some() => match &f.over {
                        jaic::ast::ForOver::Collection(c) if c.span == cur.span => {
                            PlaceUse::Address
                        }
                        _ => PlaceUse::Read,
                    },
                    S::Using(using) if using.value.span == cur.span => PlaceUse::Address,
                    _ => PlaceUse::Read,
                };
            }
        }
    }

    PlaceUse::Read
}

/// `e` is a call argument (directly) in `chain`'s last node.
pub(crate) fn is_call_argument(e: &Expr, chain: &[Node<'_>]) -> bool {
    matches!(chain.last(), Some(Node::Expr(Expr { kind: E::Call { args, .. }, .. }))
        if args.iter().any(|a| a.value.span == e.span))
}

/// Evaluating `e` has no side effects and gives the same value twice in a row: names, member
/// paths, literals, and indexing, operators and casts over them. Calls never qualify.
pub(crate) fn pure(e: &Expr) -> bool {
    match &e.kind {
        E::Ident(..)
        | E::Int(..)
        | E::Float(..)
        | E::Bool(_)
        | E::Null
        | E::Str(_)
        | E::Char(_)
        | E::InferredMember(_) => true,
        E::Member(base, ..) => pure(base),
        E::Index(a, b) | E::Binary(_, a, b) => pure(a) && pure(b),
        E::Unary(_, a) => pure(a),
        E::Cast {
            value, ..
        } => pure(value),
        _ => false,
    }
}

/// `a` and `b` are the same pure expression, written the same way.
pub(crate) fn same_pure(cx: &Cx, a: &Expr, b: &Expr) -> bool {
    pure(a) && pure(b) && cx.same_tokens(a, b)
}

/// An integer literal, possibly negated: its value.
pub(crate) fn int_literal(e: &Expr) -> Option<i128> {
    match &e.kind {
        E::Int(v, ..) => i128::try_from(v.get()).ok(),
        E::Unary(UnOp::Neg, inner) => int_literal(inner).map(|v| -v),
        E::Unary(UnOp::Plus, inner) => int_literal(inner),
        _ => None,
    }
}

/// The procedures a call's callee named, when it is a plain name or `Module.name`.
pub(crate) fn callee_procs(cx: &Cx, callee: &Expr) -> Found<ProcId> {
    let span = match &callee.kind {
        E::Ident(..) => callee.span,
        E::Member(_, name) => name.span,
        _ => return Found::default(),
    };
    cx.compiler.ide_procs_named_at(span)
}

/// The procedure is declared with the note `@name`, on its header or after its body.
pub(crate) fn has_note(cx: &Cx, proc: ProcId, name: &str) -> bool {
    cx.compiler.proc_has_note(proc, name)
}

/// Every procedure the callee named carries the note `@name`: the declaration, not the
/// spelling of the name, says what the call means.
pub(crate) fn calls_noted(cx: &Cx, callee: &Expr, name: &str) -> bool {
    let procs = callee_procs(cx, callee);
    let span = match &callee.kind {
        E::Member(_, name) => name.span,
        _ => callee.span,
    };

    // Of an overload set, the one this call chose says what the call means.
    if let Some(chosen) = cx.compiler.ide_resolved_overload(span, &procs) {
        return has_note(cx, chosen, name);
    }

    !procs.is_empty() && procs.iter().all(|&p| has_note(cx, p, name))
}

/// Some statement inside `stmt` (itself included, nested procedures not entered) satisfies `f`.
pub(crate) fn any_stmt(stmt: &Stmt, f: &mut dyn FnMut(&Stmt) -> bool) -> bool {
    let mut found = false;
    let mut stack = Vec::new();

    jaic::ast::walk::walk_node(Node::Stmt(stmt), &mut stack, &mut |n, _| {
        if !found
            && let Node::Stmt(s) = n
            && f(s)
        {
            found = true;
        }

        !found
    });
    found
}

/// Every statement list in a procedure body: the body, nested blocks, `case` bodies and `#if`
/// branches.
pub(crate) fn statement_lists<'a>(body: &'a [Stmt], f: &mut dyn FnMut(&'a [Stmt])) {
    f(body);
    jaic::ast::walk::walk(body, &mut |n, _| {
        if let Some(s) = n.stmt() {
            match &s.kind {
                S::Block(b) => f(&b.stmts),
                S::Switch(boxed) | S::StaticSwitch(boxed) => {
                    let jaic::ast::SwitchStmt {
                        cases, ..
                    } = &**boxed;

                    for c in cases {
                        f(&c.body);
                    }
                }
                S::StaticIf(boxed) => {
                    let jaic::ast::StaticIfStmt {
                        then_branch,
                        else_branch,
                        ..
                    } = &**boxed;

                    f(then_branch);
                    f(else_branch);
                }
                _ => {}
            }
        }

        true
    });
}

/// Whether the expression `chain` leads to is an argument of a compiler built-in, which looks at its type and reads
/// nothing (`type_of(x)`, `size_of(type_of(x))`).
pub(crate) fn in_builtin(cx: &Cx, chain: &[Node<'_>]) -> bool {
    chain.iter().any(|n| {
        matches!(n, Node::Expr(Expr { kind: E::Call { callee, .. }, .. })
        if matches!(callee.kind, E::Ident(_))
            && cx.entities(callee.span).iter().any(|&c| {
                matches!(cx.compiler.entity(c).kind, EntityKind::Builtin(_))
            }))
    })
}

/// Calls `f` on each statement of the file's scope: the top level, and what the arms of its
/// `#if`s hold, `keep` saying which arms count.
pub(crate) fn file_scope<'a>(
    stmts: &'a [Stmt],
    keep: &dyn Fn(Span) -> bool,
    f: &mut dyn FnMut(&'a Stmt),
) {
    for stmt in stmts {
        match &stmt.kind {
            S::StaticIf(branches) => {
                if keep(branches.then_arm) {
                    file_scope(&branches.then_branch, keep, f);
                }

                if branches.else_arm.is_some_and(keep) {
                    file_scope(&branches.else_branch, keep, f);
                }
            }
            S::StaticSwitch(switch) => {
                for case in &switch.cases {
                    file_scope(&case.body, keep, f);
                }
            }
            _ => f(stmt),
        }
    }
}

/// A call, in a file that belongs to a module, with the inferred `effect`: for rules about what
/// a library should leave to the program that uses it.
#[derive(Default)]
struct ModuleCalls {
    /// Whether the file is part of a module, asked of the file system once.
    in_module: Option<bool>,
}

impl ModuleCalls {
    fn find(&mut self, cx: &Cx, node: Node<'_>, effect: effects::Effect) -> Option<Span> {
        let Node::Expr(e) = node else {
            return None;
        };
        let E::Call {
            callee, ..
        } = &e.kind
        else {
            return None;
        };
        let applies = *self.in_module.get_or_insert_with(|| cx.in_module());

        (applies && effects::calls(cx, callee, effect)).then_some(e.span)
    }
}

/// Where a finding about a procedure goes, and how its message names it: the declared name,
/// else the start of the header.
pub(crate) fn proc_label(p: &crate::syntax::ProcSite) -> (Span, String) {
    match p.decl.and_then(|d| d.names.first()) {
        Some(name) => (name.span, format!("`{}`", name.name.as_str())),
        None => (
            Span {
                end: p.header.span.start + 1,
                ..p.header.span
            },
            "this procedure".to_string(),
        ),
    }
}

/// A finding without a fix.
pub(crate) fn finding(span: Span, message: String, help: Option<String>) -> Finding {
    Finding {
        start: span.start as usize,
        end: span.end as usize,
        message,
        label: None,
        secondary: Vec::new(),
        help,
        fix: None,
        strict: false,
    }
}

/// A statement's bytes with the `;` the span may stop before.
pub(crate) fn statement_range(cx: &Cx, span: Span) -> (usize, usize) {
    let start = span.start as usize;
    let mut end = span.end as usize;
    let rest = &cx.text[end..];
    let trimmed = rest.trim_start_matches([' ', '\t']);

    if trimmed.starts_with(';') && !cx.text[..end].ends_with(';') {
        end += rest.len() - trimmed.len() + 1;
    }

    (start, end)
}

/// The bytes to delete to remove a statement: with its line and line ending when nothing else
/// is on the line, else just the statement and its `;`.
pub(crate) fn statement_lines(cx: &Cx, span: Span) -> (usize, usize) {
    let (start, end) = statement_range(cx, span);
    let (line_start, line_end) = (
        jaic::source::line_start(cx.text, start),
        jaic::source::line_end(cx.text, end),
    );
    let blank = |text: &str| text.chars().all(|c| matches!(c, ' ' | '\t'));

    if !blank(&cx.text[line_start..start]) || !blank(&cx.text[end..line_end]) {
        return (start, end);
    }

    let mut end = line_end;

    if cx.text[end..].starts_with("\r\n") {
        end += 2;
    } else if cx.text[end..].starts_with(['\r', '\n']) {
        end += 1;
    }

    (line_start, end)
}

/// A finding with a fix the editor offers and `--fix` leaves alone: the change may not be what
/// was meant, or it changes what the program does. `title` names the change.
pub(crate) fn suggesting(
    span: Span,
    message: String,
    help: String,
    title: impl Into<String>,
    edits: Vec<Edit>,
) -> Finding {
    Finding {
        secondary: Vec::new(),
        start: span.start as usize,
        end: span.end as usize,
        message,
        label: None,
        help: Some(help),
        fix: Some(Fix {
            title: title.into(),
            edits,
            machine_applicable: false,
        }),
        strict: false,
    }
}

/// A finding whose fix replaces bytes `start..end` with `text`.
pub(crate) fn replacing(
    span: Span,
    message: String,
    help: String,
    (start, end): (usize, usize),
    text: String,
    machine_applicable: bool,
) -> Finding {
    Finding {
        secondary: Vec::new(),
        start: span.start as usize,
        end: span.end as usize,
        message,
        label: None,
        help: Some(help.clone()),
        fix: Some(Fix {
            title: help,
            edits: vec![Edit {
                start,
                end,
                text,
            }],
            machine_applicable,
        }),
        strict: false,
    }
}

/// How the operator is written.
pub(crate) fn op_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Sub => "-",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::And => "&&",
        BinOp::Or => "||",
        BinOp::Add => "+",
        BinOp::Mul => "*",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
        BinOp::ShrLogical => ">>,logical",
        BinOp::Rotl => "<<<",
        BinOp::Rotr => ">>>",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_rule_is_named_after_its_module() {
        let names: Vec<_> = super::RULES.iter().map(|r| r.name).collect();

        assert_eq!(names, super::RULE_MODULES);
    }

    #[test]
    fn the_registry_and_the_rule_modules_agree_one_to_one() {
        let owned: Vec<_> = jaic::lints::lints()
            .iter()
            .filter(|l| l.owner == jaic::lints::Owner::Jailint)
            .map(|l| l.name)
            .collect();
        let mut modules: Vec<_> = super::RULE_MODULES.to_vec();

        modules.sort_unstable();
        assert_eq!(
            owned, modules,
            "every rule module has one registry entry owned by jailint, and the reverse"
        );

        for rule in super::RULES {
            assert_eq!(rule.lint().name, rule.name);
        }
    }
}
