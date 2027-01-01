//! What a body says of its own frame: which storage is a local's, a parameter's or a result's,
//! which scope a boxed value lives in, and where the source wrote a value.
use super::super::{enclosing, inside};
use super::{
    Cx, Event, ExprKind, HashMap, HashSet, Kind, LifetimeBody, LifetimeOperand, Places, Resolver,
    ScopeId, Span, StmtKind, Summaries, TypeId, Val, walk,
};

/// The scope of a by-value parameter, which ends with the procedure.
pub(super) const PARAMETERS: ScopeId = ScopeId(u32::MAX);

#[derive(Default)]
pub(super) struct Frame {
    locals: HashMap<Val, ScopeId>,
    /// The parameters this procedure has a copy of, not those it reads in the caller's storage.
    parameters: HashSet<Val>,
    stack: HashSet<Val>,
    /// The slots of results that are returned in memory.
    results: HashSet<Val>,
    /// For each value boxed in an `Any`, the scope of the local `Any` that holds it.
    boxed: HashMap<Val, ScopeId>,
    /// The values some call releases, which may be handles rather than pointers.
    released: HashSet<Val>,
    value_spans: HashMap<(Val, TypeId), Span>,
    /// The right side of each assignment, and the base of each member.
    stored: HashMap<Span, Span>,
    bases: HashMap<Span, Span>,
}

impl Frame {
    pub(super) fn new(
        cx: &Cx,
        body: &LifetimeBody,
        summaries: &Summaries,
        places: &Places,
        resolver: &Resolver<'_>,
    ) -> Self {
        let mut this = Self {
            stack: body.stack_places.iter().copied().collect(),
            ..Self::default()
        };

        for event in body.blocks.iter().flat_map(|b| &b.events) {
            match event {
                Event::Local {
                    place,
                    scope,
                    ..
                } => {
                    this.locals.insert(*place, storage_scope(body, *scope));
                }
                Event::Parameter {
                    place, ..
                } if !body.caller_places.contains(place) => {
                    this.parameters.insert(*place);
                }
                Event::Expression {
                    operand: LifetimeOperand::Value(v),
                    ty,
                    span,
                    ..
                } => {
                    this.value_spans.entry((*v, *ty)).or_insert(*span);
                }
                Event::Return {
                    value,
                    ty,
                    ..
                } if cx.compiler.ir_ty(*ty).is_none() => {
                    this.results.insert(*value);
                }
                Event::Call {
                    args, ..
                }
                | Event::IndirectCall {
                    args,
                    allocator: false,
                    ..
                } => {
                    let released =
                        resolver.ended_formals(event, &summaries.procs, Kind::Free, false);

                    this.released
                        .extend(args.iter().filter_map(|a| match a.operand {
                            LifetimeOperand::Value(v) if released.contains(&a.formal) => Some(v),
                            _ => None,
                        }));
                }
                _ => {}
            }
        }

        if let Some(syntax) = body.syntax.body() {
            walk(&syntax.stmts, &mut |node, _| {
                if let Some(expr) = node.expr()
                    && let ExprKind::Member(base, member, _) = &expr.kind
                {
                    this.bases.insert(member.span, base.span);
                }

                if let Some(stmt) = node.stmt()
                    && let StmtKind::Assign {
                        lhs,
                        rhs,
                        ..
                    } = &stmt.kind
                    && let ([_], [value]) = (lhs.as_slice(), rhs.as_slice())
                {
                    this.stored.insert(stmt.span, value.span);
                }

                true
            });
        }

        this.box_scopes(cx, body, places);
        this
    }

    /// A local `Any` owns the spill the compiler boxes a value in, through that holder's scope.
    /// A transient call argument still has statement lifetime; a global/heap store is no holder.
    fn box_scopes(&mut self, cx: &Cx, body: &LifetimeBody, places: &Places) {
        for event in body.blocks.iter().flat_map(|b| &b.events) {
            let Event::Store {
                place,
                value,
                ty: TypeId::ANY,
                ..
            } = *event
            else {
                continue;
            };
            let root = match places.existing(place, TypeId::ANY) {
                Some(p) if places.unresolved(p) => continue,
                Some(p) => places.paths[p].0.0,
                None => place,
            };
            let Some(&scope) = self.locals.get(&root) else {
                continue;
            };

            self.boxed
                .entry(value)
                .and_modify(|old| {
                    *old = enclosing(cx, scope)
                        .find(|&around| inside(cx, *old, around))
                        .unwrap_or(*old);
                })
                .or_insert(scope);
        }
    }

    /// The scope that holds the storage of `p`, where that is in this frame.
    pub(super) fn scope(&self, places: &Places, p: usize) -> Option<ScopeId> {
        if places.unresolved(p) {
            return None;
        }

        let root = places.paths[p].0.0;

        (self.locals.get(&root).copied())
            .or_else(|| self.parameters.contains(&root).then_some(PARAMETERS))
    }

    /// Whether what is stored at `p` can be read after this procedure returns.
    pub(super) fn outlives(&self, places: &Places, p: usize) -> bool {
        let root = places.paths[p].0.0;

        !self.results.contains(&root) && (places.unresolved(p) || !self.stack.contains(&root))
    }

    /// The scope a value boxed in a temporary `Any` lives in, when a local holds that.
    pub(super) fn holder(&self, boxed: Val) -> Option<ScopeId> {
        self.boxed.get(&boxed).copied()
    }

    pub(super) fn is_result(&self, value: Val) -> bool {
        self.results.contains(&value)
    }

    pub(super) fn is_released(&self, value: Val) -> bool {
        self.released.contains(&value)
    }

    pub(super) fn value_span(&self, value: Val, ty: TypeId) -> Option<Span> {
        self.value_spans.get(&(value, ty)).copied()
    }

    /// Where the stored value is written, for the store at `span`.
    pub(super) fn stored_span(&self, span: Span) -> Span {
        self.stored.get(&span).copied().unwrap_or(span)
    }

    /// Where the pointer a member is read through is written, for the member at `span`.
    pub(super) fn base_span(&self, span: Span) -> Span {
        self.bases.get(&span).copied().unwrap_or(span)
    }
}

/// Only the expansion root shares its caller lifetime; explicit nested blocks do not.
fn storage_scope(body: &LifetimeBody, mut scope: ScopeId) -> ScopeId {
    for _ in 0..64 {
        let Some((_, caller)) = body.macro_owners.iter().find(|(root, _)| *root == scope) else {
            break;
        };

        scope = *caller;
    }

    scope
}
