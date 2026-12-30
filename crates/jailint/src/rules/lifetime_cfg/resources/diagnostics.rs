//! Lifetime diagnostics and on-demand witnesses, separate from fixed-point state.
use super::super::witness::Why;
use super::{
    Built, Cx, DEAD, End, Event, Finding, HashSet, LIVE, LifetimeBody, LifetimeOperand, Op, Origin,
    Release, Reports, Span, States, Sweep, What,
};
use crate::Edit;
use crate::rules::lifetime_summary::THROUGH_POINTER;
use crate::rules::{finding, suggesting};

/// The rule a finding belongs to.
#[derive(Clone, Copy)]
pub(super) enum Rule {
    UseAfterFree,
    DoubleFree,
    ReturnedLocalAddress,
    TempStorageEscape,
}

impl Reports {
    pub(super) fn list(&mut self, rule: Rule) -> &mut Vec<Finding> {
        match rule {
            Rule::UseAfterFree => &mut self.use_after_free,
            Rule::DoubleFree => &mut self.double_free,
            Rule::ReturnedLocalAddress => &mut self.returned_local_address,
            Rule::TempStorageEscape => &mut self.temp_storage_escape,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Proof<'a> {
    pub(super) cx: &'a Cx<'a>,
    pub(super) body: &'a LifetimeBody,
    pub(super) sweep: &'a Sweep<'a>,
    pub(super) built: &'a Built,
    pub(super) kind: Origin,
    pub(super) origin: Span,
    pub(super) states: &'a States<'a>,
}

impl Proof<'_> {
    pub(super) fn emit(self, out: &mut Reports) {
        let cx = self.cx;

        for i in self.states.swept() {
            let block = &self.built.blocks[i];
            let Some((cell, raw)) = block.op.observed() else {
                continue;
            };
            let mapped = block.site.filter(|site| site.file == cx.file);

            if raw.file != cx.file && mapped.is_none() {
                continue;
            }

            let Some(at) = self.sweep.at(cell) else {
                continue;
            };
            let state = self.states.visited(i).unwrap()[at];
            let shown = mapped.filter(|_| raw.file != cx.file).unwrap_or(raw);
            let reported = |out: &mut Reports, rule| {
                (out.list(rule).iter())
                    .any(|f| (f.start, f.end) == (shown.start as usize, shown.end as usize))
            };
            let Some((rule, mut f, why)) = (match &block.op {
                Op::Use(..)
                | Op::Read {
                    ..
                } if super::super::dead(cx, state) && !reported(out, self.use_rule()) => {
                    self.used(i, at, raw, state)
                }
                Op::End(end)
                    if super::super::dead(cx, state) && !reported(out, Rule::DoubleFree) =>
                {
                    self.freed_again(i, at, end)
                }
                Op::Return {
                    ..
                }
                | Op::Escape {
                    ..
                } => self.escape(i, at, raw, state),
                _ => None,
            }) else {
                continue;
            };

            if reported(out, rule) {
                continue;
            }

            if shown != raw {
                f.start = shown.start as usize;
                f.end = shown.end as usize;
                f.fix = None;
                f.secondary
                    .push((raw, "expanded code uses the storage here".into()));
            }

            if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
                if !matches!(state, LIVE | DEAD) {
                    f.fix = None;

                    if !f.strict {
                        f.message =
                            format!("strict mode: possible lifetime violation: {}", f.message);
                        f.strict = true;
                    }
                }

                why.describe(self.sweep, self.states, &mut f);

                if why.ends.iter().any(|&(j, _)| {
                    matches!(
                        self.built.blocks[j].op,
                        Op::End(End {
                            what: What::Value(_) | What::Owned { .. },
                            sure: false,
                            ..
                        })
                    )
                }) {
                    f.message.push_str("; release is possible, not guaranteed");
                }
            }

            out.list(rule).push(f);
        }
    }

    /// The rule a use of the value belongs to once it is dead.
    fn use_rule(&self) -> Rule {
        match self.kind {
            Origin::Stack(_) | Origin::Statement(_) => Rule::ReturnedLocalAddress,
            _ => Rule::UseAfterFree,
        }
    }

    fn why(&self, block: usize, at: usize, alive: bool) -> Why {
        Why::new(self.sweep, self.states, (block, at), alive)
    }

    /// A use of the value in the cell at `at`, which may be dead.
    fn used(&self, i: usize, at: usize, span: Span, state: u8) -> Option<Found> {
        let Self {
            cx,
            body,
            built,
            kind,
            ..
        } = *self;

        if built.index.frees.contain(span) {
            return None;
        }

        let why = self.why(i, at, false);

        if why.ends.is_empty() || keeps_use(cx, body, built, &built.blocks[i].op, &why.ends, span) {
            return None;
        }

        if matches!(kind, Origin::Stack(_) | Origin::Statement(_)) {
            let mut f = finding(
                span,
                "this pointer refers to stack storage whose lifetime has ended".into(),
                Some(
                    "keep the value in the enclosing scope, or copy it into caller-owned storage"
                        .into(),
                ),
            );

            self.label(&mut f, &why);

            return Some((self.use_rule(), f, why));
        }

        let name = cx.compiler.src.sources.snippet(span).trim();
        let (mut message, help) = match kind {
            Origin::Temporary => (
                format!("`{name}` is used after its temporary storage was reset"),
                "use it before the reset, or copy it into owned storage before resetting",
            ),
            Origin::Until(_) => (
                format!("`{name}` is used after its foreign valid-until contract expired"),
                "copy the borrowed data before the next provider call, or obtain a new result",
            ),
            _ => (
                format!("`{name}` is used after the call above freed it"),
                "free it after its last use, or give it a new value before using it again",
            ),
        };

        if state != DEAD {
            message = format!("strict mode: `{name}` may be used after release along a bad path");
        } else if why.ends.len() > 1 {
            message.push_str(&format!(
                "; every path passes one of these {} invalidating calls",
                why.ends.len()
            ));
        }

        let mut f = finding(span, message, Some(help.into()));

        f.strict = state != DEAD;
        self.label(&mut f, &why);
        Some((self.use_rule(), f, why))
    }

    /// A release of the value in the cell at `at`, which may be dead already.
    fn freed_again(&self, i: usize, at: usize, end: &End) -> Option<Found> {
        let Self {
            cx,
            body,
            built,
            kind,
            ..
        } = *self;
        let span = end.span;
        let why = self.why(i, at, false);

        if why.ends.is_empty() {
            return None;
        }

        // The contents went first; freeing the memory that held them is a different release.
        let contents = contents_only(built, &why.ends);
        let mut f = match &end.what {
            What::Value(release) => {
                if release.data && !matches!(kind, Origin::Released)
                    || contents && !release.contents
                {
                    return None;
                }

                if release.contents
                    && let Some(now) = &release.fields
                    && let Some(before) = released_members(built, &why.ends)
                    && !now.iter().any(|f| before.iter().any(|b| overlaps(b, f)))
                {
                    return None;
                }

                let name = free_name(cx, body, span);
                let message = format!("`{name}` is freed a second time");
                let help =
                    format!("remove the second call, or assign `{name}` a new value in between");
                let same = (why.ends.iter())
                    .all(|&(j, _)| freed(built, j).is_some_and(|f| f.callee == release.callee));

                if same && span.file == cx.file && statement_call(body, span) {
                    let (start, end) = cx.statement_removal(span);

                    suggesting(
                        span,
                        message,
                        help,
                        "remove the second free",
                        vec![Edit {
                            start,
                            end,
                            text: String::new(),
                        }],
                    )
                } else {
                    finding(span, message, Some(help))
                }
            }
            What::Owned {
                ..
            } if !contents && why.ends.iter().any(|&(_, site)| site != span) => {
                finding(span,"this call frees storage that was already released".into(),Some("remove the second call, or initialize the released field with a new allocation first".into()))
            }
            _ => return None,
        };

        self.label(&mut f, &why);
        Some((Rule::DoubleFree, f, why))
    }

    fn label(&self, f: &mut Finding, why: &Why) {
        // A release found through an array's data has no earlier place to name.
        if !matches!(self.kind, Origin::Released) {
            f.secondary
                .push((self.origin, "storage derived here".into()));
        }

        for &(_, site) in &why.ends {
            f.secondary.push((site, "storage invalidated here".into()));
        }
    }
}

type Found = (Rule, Finding, Why);

/// What the call at `block` frees by value, if it does.
fn freed(built: &Built, block: usize) -> Option<&Release> {
    match &built.blocks[block].op {
        Op::End(End {
            what: What::Value(release),
            sure: true,
            ..
        }) => Some(release),
        _ => None,
    }
}

/// Whether each of these releases took only what its argument owns.
fn contents_only(built: &Built, witnesses: &[(usize, Span)]) -> bool {
    witnesses
        .iter()
        .all(|&(j, _)| freed(built, j).is_some_and(|f| f.contents))
}

/// Whether a use survives a call that released only an argument's contents: the value itself stays valid, and so do
/// the members that call did not free.
fn keeps_use(
    cx: &Cx<'_>,
    body: &LifetimeBody,
    built: &Built,
    op: &Op,
    witnesses: &[(usize, Span)],
    at: Span,
) -> bool {
    let contents = witnesses
        .iter()
        .any(|&(j, _)| freed(built, j).is_some_and(|f| f.contents));
    let text = &cx.compiler.src.sources.get(at.file).text;
    let suffix = &text[at.end as usize..];

    if contents
        && !matches!(op, Op::Read { .. })
        && (suffix.trim_start().starts_with(".* =")
            || (!suffix.starts_with('.') && !suffix.starts_with('[')))
    {
        return true;
    }

    if let Op::Read {
        members: Some(read),
        ..
    } = op
        && let Some(freed) = released_members(built, witnesses)
        && !read.iter().any(|chain| {
            freed.iter().any(|f| {
                reaches_freed(
                    &f.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                    &chain.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                )
            })
        })
    {
        return true;
    }

    let used = used_members(body, at);

    !used.is_empty()
        && released_members(built, witnesses).is_some_and(|freed| {
            !freed.iter().any(|chain| {
                reaches_freed(&chain.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &used)
            })
        })
}

impl Proof<'_> {
    /// A value that leaves the procedure, or its statement, for a place that may outlive what it
    /// points to.
    fn escape(&self, i: usize, at: usize, span: Span, state: u8) -> Option<Found> {
        let Self {
            cx,
            body,
            built,
            kind,
            origin,
            ..
        } = *self;
        let op = &built.blocks[i].op;
        let returning = matches!(op, Op::Return { .. });

        if if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
            state & (LIVE | DEAD) == 0
        } else {
            !matches!(state, LIVE | DEAD)
        } {
            return None;
        }

        // Temporary allocations remain live until reset. A root run's readable
        // stack result is frozen immediately, before another activation reuses it.
        if cx.run.lifetimes.built().is_some_and(|s| {
            matches!(kind, Origin::Temporary)
                && state & DEAD == 0
                && s.compile_time.only.contains(&body.procedure)
                || returning
                    && matches!(kind, Origin::Stack(_) | Origin::Statement(_))
                    && s.compile_time.frozen.contains(&body.procedure)
        }) {
            return None;
        }

        let alive = state & LIVE != 0;

        if matches!(kind, Origin::Stack(_) | Origin::Statement(_)) {
            if !returning && entrypoint_storage(cx, body, kind)
                || !self.kept(i, op, Retention::AllPaths)
            {
                return None;
            }

            let (what, name) = stack_name(cx, body, origin);
            let message = if returning {
                let source = cx.compiler.src.sources.snippet(origin).trim();
                let how = if source.ends_with(".data") && !source.starts_with('*') {
                    "the data of"
                } else {
                    "the address of"
                };

                format!(
                    "this returns {how} the {what} `{name}`, which is gone once the procedure returns"
                )
            } else {
                format!("the address of the {what} `{name}` escapes into storage that outlives it")
            };
            let mut f = finding(span, message, Some("return the value itself, take the memory from an allocator (`New`, `alloc`), or have the caller pass the place to fill".into()));

            f.secondary
                .push((origin, "stack storage borrowed here".into()));

            return Some((Rule::ReturnedLocalAddress, f, self.why(i, at, alive)));
        }

        if matches!(kind, Origin::Temporary) && self.keeps_temporary(i, op) {
            let name = expression_name(cx, body, span);
            let (message, help) = if returning {
                (
                    format!(
                        "`{name}` holds temporary storage, which is reset, but it is returned here"
                    ),
                    "copy it (`copy_string`), or declare this procedure `@TempAllocates` so its callers know",
                )
            } else {
                (
                    format!(
                        "`{name}` holds temporary storage, which is reset, but it is kept in {}",
                        if matches!(
                            op,
                            Op::Escape {
                                pointer: true,
                                ..
                            }
                        ) {
                            "a place reached through a pointer"
                        } else {
                            "a global"
                        }
                    ),
                    "copy it first (`copy_string`) so it outlives the reset",
                )
            };
            let mut f = finding(span, message, Some(help.into()));

            f.secondary
                .push((origin, "temporary storage allocated here".into()));

            return Some((Rule::TempStorageEscape, f, self.why(i, at, alive)));
        }

        if !super::super::dead(cx, state) {
            return None;
        }

        let why = self.why(i, at, false);
        let mut f = finding(span,"this returns storage released by deferred cleanup".into(),Some("transfer ownership to the caller, or return a copy made outside the released storage".into()));

        self.label(&mut f, &why);
        Some((Rule::UseAfterFree, f, why))
    }

    /// Whether temporary storage leaves by `op` for a place that keeps it past the reset, and
    /// nothing says that it does.
    fn keeps_temporary(&self, i: usize, op: &Op) -> bool {
        let (cx, procedure) = (self.cx, self.body.procedure);

        match op {
            Op::Return {
                result, ..
            } => {
                !inferred_temporary_return(cx, self.body, self.built, op)
                    && !crate::rules::lifetime_movement::notes(cx.compiler, procedure)
                        .any(|n| n.text.trim() == "TempAllocates")
                    && !crate::rules::lifetime_movement::result_indices(
                        cx.compiler,
                        procedure,
                        "TempAllocates",
                    )
                    .contains(result)
            }
            Op::Escape {
                temporary_target: true,
                ..
            }
            | Op::Escape {
                parameter_target: true,
                ..
            } => false,
            // A concrete sink must be cleared before reset or before returning to a caller.
            // The process entry has no caller after its final exit, but resets still matter.
            _ if entrypoint_activation(cx, self.body) => {
                self.kept(i, op, Retention::UntilProcessExit)
            }
            _ => self.kept(i, op, Retention::AnyPath),
        }
    }

    /// Whether the place the value escapes into at `at` still holds it when its storage ends or
    /// the procedure returns. What is returned is always kept.
    fn kept(&self, at: usize, op: &Op, retention: Retention) -> bool {
        let Op::Escape {
            target,
            store,
            ..
        } = *op
        else {
            return true;
        };
        let (built, blocks) = (self.built, &self.built.blocks);
        let place = match built.cells.values[target] {
            super::Cell::Place(place) => Some(place),
            super::Cell::Value(_) => None,
        };
        let mut start = at;

        // The escape observation precedes this store's conservative memory barrier.
        // Begin checking retention after the actual destination copy, not its preparation.
        while store
            && !matches!(&blocks[start].op, Op::Copy(pairs) if pairs.iter().any(|&(t, _)| t == target))
        {
            let [next] = blocks[start].next.as_slice() else {
                return false;
            };

            start = *next;
        }

        let every = matches!(retention, Retention::AllPaths);
        let mut seen = HashSet::default();
        let mut queue = blocks[start].next.clone();
        let mut kept = false;

        while let Some(i) = queue.pop() {
            if !seen.insert(i) {
                continue;
            }

            let replaced = match blocks[i].op {
                Op::Escape {
                    target: other, ..
                } => other == target,
                Op::Replace(other) => place.is_some_and(|p| built.places.contains(other, p)),
                Op::Barrier => every,
                _ => false,
            };
            let ended = match &blocks[i].op {
                Op::Exit if matches!(retention, Retention::UntilProcessExit) => continue,
                Op::Exit => true,
                Op::End(end) => {
                    (self.states.get(i)).is_some_and(|state| self.sweep.ends(end, state).is_some())
                }
                _ => false,
            };

            match (replaced, ended) {
                (true, _) if every => return false,
                (true, _) => {}
                (_, true) if every => kept = true,
                (_, true) => return true,
                _ => queue.extend(&blocks[i].next),
            }
        }

        kept
    }
}

fn free_name(cx: &Cx, body: &LifetimeBody, site: Span) -> String {
    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .find_map(|e| match e {
            Event::Call {
                span,
                args,
                ..
            } if *span == site => args
                .iter()
                .find(|a| a.formal == 0)
                .map(|a| cx.compiler.src.sources.snippet(a.span).trim().to_owned()),
            _ => None,
        })
        .unwrap_or_else(|| "storage".into())
}

/// What the stack storage at `origin` is, and its name: a local, or a literal whose address is
/// taken (`*T.{..}`), which lives in a hidden local named by its text.
fn stack_name(cx: &Cx, body: &LifetimeBody, origin: Span) -> (&'static str, String) {
    let value = cx
        .compiler
        .src
        .sources
        .snippet(origin)
        .trim()
        .trim_start_matches(['*', '(']);

    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .find_map(|e| match e {
            Event::Local {
                name, ..
            } if value.strip_prefix(name.as_str()).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with('.') || rest.starts_with('[')
            }) =>
            {
                let literal = !name
                    .as_str()
                    .chars()
                    .all(|c| c == '_' || c.is_alphanumeric());

                Some((
                    if literal {
                        "literal"
                    } else {
                        "local"
                    },
                    name.as_str().to_owned(),
                ))
            }
            _ => None,
        })
        .unwrap_or_else(|| ("local", value.into()))
}

fn statement_call(body: &LifetimeBody, site: Span) -> bool {
    let mut found = false;

    if let Some(block) = body.syntax.body() {
        jaic::ast::walk::walk(&block.stmts, &mut |node, _| {
            if let Some(jaic::ast::StmtKind::Expr(e)) = node.stmt().map(|s| &s.kind) {
                found |= e.span == site;
            }

            true
        });
    }

    found
}


/// The paths on which a place must still hold what was put there.
enum Retention {
    AllPaths,
    AnyPath,
    /// Any path, of the procedure the process starts with: nothing runs after it returns.
    UntilProcessExit,
}

fn expression_name(cx: &Cx, body: &LifetimeBody, span: Span) -> String {
    let mut source = span;

    if let Some(syntax) = body.syntax.body() {
        jaic::ast::walk::walk(&syntax.stmts, &mut |node, _| {
            if let Some(expr) = node.expr()
                && expr.span == span
                && let jaic::ast::ExprKind::Call {
                    callee, ..
                } = &expr.kind
            {
                source = callee.span;
            }

            true
        });
    }

    cx.compiler.src.sources.snippet(source).trim().to_owned()
}


fn inferred_temporary_return(cx: &Cx, body: &LifetimeBody, built: &Built, op: &Op) -> bool {
    let Op::Return {
        result,
        cell,
        ..
    } = op
    else {
        return false;
    };
    let Some(summaries) = cx.run.lifetimes.built() else {
        return false;
    };
    let Some(summary) = summaries.procs.get(&body.procedure) else {
        return false;
    };

    if summary.may_returns.contains(result) {
        return true;
    }

    if summary
        .returns
        .get(result)
        .is_some_and(|(p, g)| g.is_none() && p.root == super::Root::Temporary)
    {
        return true;
    }

    let super::Cell::Place(place) = built.cells.values[*cell] else {
        return false;
    };
    let mut prefix = Vec::new();

    for projection in &built.places.paths[place].1 {
        match projection {
            crate::rules::lifetime_places::Projection::Field(name) => {
                prefix.push(crate::rules::lifetime_summary::Step::Field(*name));
            }
            crate::rules::lifetime_places::Projection::Element(index) => {
                prefix.push(crate::rules::lifetime_summary::Step::Element(*index));
            }
            _ => break,
        }

        if summary
            .return_fields
            .get(&(*result, prefix.clone()))
            .is_some_and(|p| p.root == super::Root::Temporary)
            || summary
                .may_return_fields
                .contains(&(*result, prefix.clone()))
        {
            return true;
        }
    }

    let steps = built.places.paths[place]
        .1
        .iter()
        .map(|p| match p {
            crate::rules::lifetime_places::Projection::Field(n) => {
                Some(crate::rules::lifetime_summary::Step::Field(*n))
            }
            crate::rules::lifetime_places::Projection::Element(n) => {
                Some(crate::rules::lifetime_summary::Step::Element(*n))
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>();

    steps.is_some_and(|mut steps| {
        let known = |steps: &[crate::rules::lifetime_summary::Step]| {
            summary
                .may_return_fields
                .contains(&(*result, steps.to_vec()))
                || summary
                    .return_fields
                    .get(&(*result, steps.to_vec()))
                    .is_some_and(|p| p.root == super::Root::Temporary)
        };

        if known(&steps) {
            return true;
        }

        // Resource copies can introduce a descriptor's data child after typed
        // places were indexed. Recover its parent type from the retained root.
        if descriptor_data_place(cx, built, place) {
            steps.pop();
            return known(&steps);
        }

        false
    })
}

fn descriptor_data_place(cx: &Cx, built: &Built, place: usize) -> bool {
    use crate::rules::lifetime_places::Projection;
    let ((_, root_ty), path) = &built.places.paths[place];
    let mut ty = *root_ty;
    let Some((Projection::Field(name), prefix)) = path.split_last() else {
        return false;
    };

    if name.as_str() != "data" {
        return false;
    }

    for projection in prefix {
        ty = match projection {
            Projection::Field(name) => {
                let Some(st) = cx.compiler.ty.types.as_struct(ty) else {
                    return false;
                };
                let Some(field) = cx
                    .compiler
                    .ty
                    .types
                    .struct_info(st)
                    .fields
                    .iter()
                    .find(|f| f.name == Some(*name))
                else {
                    return false;
                };

                field.ty
            }
            Projection::Element(_) | Projection::DynamicElement(_) => {
                let jaic::types::TypeKind::Array {
                    elem, ..
                } = cx.compiler.ty.types.kind(ty)
                else {
                    return false;
                };
                *elem
            }
            Projection::Deref => {
                let Some(pointee) = cx.compiler.ty.types.pointee(ty) else {
                    return false;
                };
                pointee
            }
        };
    }

    matches!(
        cx.compiler.ty.types.kind(ty),
        jaic::types::TypeKind::String
            | jaic::types::TypeKind::Array {
                kind: jaic::types::ArrayKind::View | jaic::types::ArrayKind::Resizable,
                ..
            }
    )
}

/// Only the selected process entry's outer activation lasts until process exit.
/// A nested lexical scope, or a callable/recursive entry, still has an ordinary lifetime.
fn entrypoint_storage(cx: &Cx, body: &LifetimeBody, kind: Origin) -> bool {
    let Origin::Stack(scope) = kind else {
        return false;
    };
    // A by-value parameter's copy has no scope in the table: it ends with the call.
    let Some(mut scope) = cx.compiler.ns.scopes.get(scope.0 as usize) else {
        return false;
    };

    if scope.kind == jaic::sema::scope::ScopeKind::Block
        && let Some(parent) = scope.parent
    {
        scope = &cx.compiler.ns.scopes[parent.0 as usize];
    }

    scope.kind == jaic::sema::scope::ScopeKind::Proc
        && scope.proc == Some(body.procedure)
        && entrypoint_activation(cx, body)
}

fn entrypoint_activation(cx: &Cx, body: &LifetimeBody) -> bool {
    let proc = &cx.compiler.pr.procs[body.procedure.0 as usize];

    if !cx.compiler.options.runtime_entry_point
        || !crate::rules::lifetime_summary::is_entry_point(
            cx.compiler,
            proc,
            cx.run.lifetime_entry_module,
        )
        || proc.export.is_some()
        || proc.sig.as_ref().is_none_or(|s| !s.params.is_empty())
    {
        return false;
    }

    let Some(facts) = cx.compiler.ed.facts() else {
        return false;
    };
    let summaries = cx.run.lifetimes.built().unwrap();

    !facts.lifetime_bodies.values().any(|caller| {
        caller
            .blocks
            .iter()
            .flat_map(|b| &b.events)
            .any(|e| match e {
                Event::Call {
                    callee, ..
                } => *callee == body.procedure,
                Event::IndirectCall {
                    callee,
                    allocator: false,
                    ..
                } => summaries
                    .targets
                    .get(caller.procedure, *callee)
                    .procedures
                    .contains(body.procedure),
                _ => false,
            })
    })
}

/// The member chains that every witness released, when each one released only named members of
/// its argument.
fn released_members(
    built: &Built,
    witnesses: &[(usize, Span)],
) -> Option<Vec<Vec<jaic::intern::Sym>>> {
    let mut all = Vec::new();

    for &(j, _) in witnesses {
        let fields = freed(built, j).filter(|f| f.contents)?.fields.as_ref()?;

        all.extend(fields.iter().cloned());
    }

    (!all.is_empty()).then_some(all)
}

/// Whether two member chains name storage that can overlap: one is the other or lies inside it.
/// Chains that name different members at some level cannot (`bar.data` and `bar.scroll`).
fn overlaps<S: PartialEq<T>, T>(freed: &[S], used: &[T]) -> bool {
    freed.iter().zip(used).all(|(a, b)| a == b)
}

/// Whether reading the members `used` touches storage freed at the chain `freed`. Like `overlaps`,
/// except that a step through a pointer member is not named in a read (`a.inner.x`), and reading
/// only the pointer does not touch what it points at.
fn reaches_freed(freed: &[&str], used: &[&str]) -> bool {
    let mut at = 0;

    for step in freed {
        if *step == THROUGH_POINTER {
            if at == used.len() {
                return false;
            }

            continue;
        }

        match used.get(at) {
            None => return true,
            Some(name) if name == step => at += 1,
            Some(_) => return false,
        }
    }

    true
}

/// The members read through the expression at `at`, outermost first: `["bar", "names"]` for
/// `r.bar.names`. They are the field accesses in the events after it (`at` is a variable and the
/// members follow) or, when none follow, the ones that built it (`at` is the whole expression).
fn used_members(body: &LifetimeBody, at: Span) -> Vec<&str> {
    let operand = |o: &LifetimeOperand| match o {
        LifetimeOperand::Value(v) | LifetimeOperand::Place(v) => Some(*v),
        LifetimeOperand::Other => None,
    };

    for block in &body.blocks {
        let Some((first, mut current)) =
            block.events.iter().enumerate().find_map(|(i, e)| match e {
                Event::Use {
                    place,
                    span,
                    ..
                }
                | Event::Address {
                    place,
                    span,
                    ..
                } if *span == at => Some((i, *place)),
                Event::ReadMemory {
                    value,
                    span,
                } if *span == at => Some((i, *value)),
                Event::Expression {
                    span,
                    operand: o,
                    ..
                } if *span == at => operand(o).map(|v| (i, v)),
                _ => None,
            })
        else {
            continue;
        };
        let mut chain = Vec::new();

        for event in &block.events[first + 1..] {
            if let Event::Field {
                base,
                result,
                name,
                ..
            } = event
                && operand(base) == Some(current)
                && let Some(next) = operand(result)
            {
                chain.push(name.as_str());
                current = next;
            }
        }

        if chain.is_empty() {
            for event in block.events[..first].iter().rev() {
                match event {
                    Event::Field {
                        base,
                        result,
                        name,
                        ..
                    } if operand(result) == Some(current) => {
                        chain.push(name.as_str());
                        current = operand(base).unwrap_or(current);
                    }
                    Event::Call {
                        ..
                    }
                    | Event::IndirectCall {
                        ..
                    }
                    | Event::StatementEnd {
                        ..
                    } => break,
                    _ => {}
                }
            }

            chain.reverse();
        }

        return chain;
    }

    Vec::new()
}
