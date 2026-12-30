//! What each event of a body does, as the operations a candidate follows. Each event has one
//! arm here, a call one in `calls`, which says everything it does: to pointers into storage
//! that can move and to pointers to storage that can be released.
use jaic::ast::walk::walk;
use jaic::ast::{ExprKind, StmtKind};
use jaic::ide::lifetimes::LifetimeArgument;
use jaic::ir::Val;
use jaic::sema::{ProcId, ScopeId};

use self::frame::{Frame, PARAMETERS};
use super::effects::{End, Release, What, Who};
use super::resources::Origin;
use super::{
    Action, Borrow, Cell, Cells, Cx, Event, Facts, HashMap, HashSet, Kind, LifetimeBody,
    LifetimeOperand, Mutation, Op, Part, Places, Prepared, Projection, Resolver, Selector, Site,
    Span, Summaries, TypeId, TypeKind, resizable, tasks, view,
};

mod calls;
mod escapes;
mod frame;

/// For each call and each place whose storage it moves, the calls below it that lead there.
pub(super) type Chains = HashMap<(Span, usize), Vec<(Span, bool)>>;

pub(super) struct Lower<'a> {
    cx: &'a Cx<'a>,
    places: &'a mut Places,
    cells: &'a mut Cells,
    summaries: &'a Summaries,
    chains: &'a mut Chains,
    resolver: Resolver<'a>,
    elements: Facts<'a>,
    frame: Frame,
    tasks: tasks::Builder,
    /// The arrays that `Event::Grow` says a call moves.
    grown: HashMap<Span, usize>,
    /// The values loaded from a dynamic array's data, and the array.
    array_data: HashMap<usize, usize>,
    /// Where an address is only compared, which reads nothing through it.
    address_queries: HashSet<Span>,
    /// The operations of the event being lowered.
    ops: Vec<Op>,
}

impl<'a> Lower<'a> {
    pub(super) fn new(
        cx: &'a Cx<'a>,
        body: &'a LifetimeBody,
        prepared: &Prepared<'a>,
        places: &'a mut Places,
        cells: &'a mut Cells,
        summaries: &'a Summaries,
        chains: &'a mut Chains,
    ) -> Self {
        let mut resolver = Resolver::for_prepared(cx.compiler, body, prepared, summaries);

        Self {
            tasks: tasks::Builder::new(cx, body, summaries, places, &mut resolver),
            frame: Frame::new(cx, body, summaries, places, &resolver),
            elements: Facts::new(cx.compiler, body),
            address_queries: address_queries(cx, body, summaries),
            grown: HashMap::default(),
            array_data: HashMap::default(),
            ops: Vec::new(),
            cx,
            places,
            cells,
            summaries,
            chains,
            resolver,
        }
    }

    /// The operations of `event`, in the order they happen.
    pub(super) fn event(&mut self, event: &Event, at: Site) -> Vec<Op> {
        self.select(event);

        match *event {
            Event::Initialize {
                place,
                ty,
                ..
            } => {
                let p = self.places.place(place, ty);

                self.ops.push(Op::Replace(p));

                if resizable(self.cx, self.places, p) {
                    self.ops.push(Op::EmptyArray(p));
                }
            }
            Event::Branch {
                condition,
                span,
                then_block,
                else_block,
            } => {
                let completes = self.tasks.completion(condition, &self.elements, at);

                self.ops.push(Op::Decision(
                    span, then_block, else_block, completes, condition,
                ));
            }
            Event::Iteration {
                region,
                ty,
                index,
                reverse,
                name,
                index_name,
                span,
                advance,
            } => {
                let region = self.places.place(region, ty);
                let index = self.places.place(index, TypeId::S64);

                self.ops.push(Op::Iteration {
                    region,
                    index,
                    reverse,
                    name,
                    index_name,
                    span,
                    advance,
                });
            }
            Event::ReadMemory {
                value,
                span,
            } => {
                let cell = self.scalar(value);

                self.ops.push(Op::Use(cell, span));
            }
            Event::Use {
                place,
                ty,
                span,
            } => {
                let p = self.places.place(place, ty);
                let cell = self.held(p);

                if !self.cx.compiler.ty.types.is_pointer(ty) {
                    self.ops.push(Op::Use(cell, span));
                } else if !self.address_queries.contains(&span) {
                    self.ops.push(Op::ObserveValue(cell, span));
                }
            }
            Event::Address {
                place,
                ty,
                span,
            } => {
                let p = self.places.place(place, ty);
                let cell = self.scalar(place);

                if self.frame.is_parameter(place) {
                    self.seed(cell, Origin::Stack(PARAMETERS), span);
                } else {
                    self.frame_pointer(cell, p, span);
                }
            }
            Event::Borrow {
                value,
                region,
                region_ty,
                span,
            } => {
                let region = self.places.place(region, region_ty);
                let cell = self.scalar(value);

                if !self.borrow_element(cell, value, at, span) {
                    self.borrow_storage(cell, region, span);
                }

                if self.fixed_array(region_ty) {
                    self.frame_pointer(cell, region, span);
                }
            }
            Event::Load {
                place,
                value,
                ty,
                span,
            } => self.load((place, value, ty), span),
            Event::Store {
                place,
                value,
                ty,
                span,
                ..
            } => {
                self.stored_escapes(event);
                self.store((place, value, ty), at, span);
            }
            Event::Copy {
                value,
                source,
            } => {
                let pair = (self.scalar(value), self.scalar(source));

                self.ops.push(Op::Copy(vec![pair]));
            }
            Event::Offset {
                value,
                source,
                span,
                ..
            } => {
                let (target, source) = (self.scalar(value), self.scalar(source));

                self.ops.push(Op::Copy(vec![(target, source)]));
                self.ops.push(Op::ForgetElement(target));
                self.borrow_element(target, value, at, span);
            }
            Event::View {
                value,
                source,
                from,
                to,
                span,
            } => {
                let target = self.value(value, to);
                let region = self.places.place(source, from);

                if super::super::lifetime_summary::borrows_view(self.cx.compiler, from, to) {
                    // The array borrows the elements without owning them: releasing it frees
                    // nothing of the source, and the source stays usable.
                    self.ops.push(Op::Define(target));
                } else if resizable(self.cx, self.places, region) {
                    self.borrow_storage(target, region, span);
                } else {
                    let source = self.value(source, from);

                    self.ops.push(Op::Copy(vec![(target, source)]));
                }

                let place = self.places.place(value, to);
                let cell = self.held(place);

                self.ops.push(Op::Copy(vec![(cell, target)]));

                if self.fixed_array(from) {
                    self.frame_pointer(cell, region, span);
                }
            }
            Event::Field {
                ..
            } => self.member(event),
            Event::BoxAny {
                value,
                place,
                ty,
                temporary,
                span,
            } => {
                let p = self.places.place(place, ty);
                let cell = self.value(value, TypeId::ANY);

                if !temporary && self.frame.is_parameter(place) {
                    self.seed(cell, Origin::Stack(PARAMETERS), span);
                } else if !temporary {
                    self.frame_pointer(cell, p, span);
                } else if let Some(scope) = self.frame.holder(value) {
                    self.seed(cell, Origin::Stack(scope), span);
                } else {
                    self.seed(cell, Origin::Statement(span), span);
                }
            }
            Event::ScopeEnd {
                scope,
                span,
            } => self.ops.push(Op::ends(What::Scope(scope), span)),
            Event::StatementEnd {
                span,
            } => self.ops.push(Op::ends(What::Statement(span), span)),
            Event::Return {
                value,
                index: result,
                ty,
                span,
                ..
            } => {
                let mut cells = vec![self.value(value, ty)];

                if self.cx.compiler.ir_ty(ty).is_none() {
                    let parent = self.places.place(value, ty);

                    for child in self.places.descendants(parent) {
                        cells.push(self.held(child));
                    }
                }

                self.ops.extend(cells.into_iter().map(|cell| Op::Return {
                    cell,
                    span,
                    result,
                }));
            }
            Event::Grow {
                region,
                ty,
                span,
            } => {
                let region = self.places.place(region, ty);

                self.grown.insert(span, region);
                self.ops.push(Op::ends(What::Buffer(region), span));
            }
            Event::Barrier => self.ops.push(Op::Barrier),
            Event::Call {
                ..
            }
            | Event::IndirectCall {
                ..
            } => self.call(event, at),
            _ => {}
        }

        self.take()
    }

    fn take(&mut self) -> Vec<Op> {
        std::mem::take(&mut self.ops)
    }

    fn strict(&self) -> bool {
        self.cx.lifetime_mode == jacket_config::LifetimeMode::Strict
    }

    /// The cell of a value the source has in a register.
    fn scalar(&mut self, value: Val) -> usize {
        self.cells.id(Cell::Value(value))
    }

    /// The cell of what the place `p` holds.
    fn held(&mut self, p: usize) -> usize {
        self.cells.id(Cell::Place(p))
    }

    /// The cell of a value, which is in memory when its type does not fit a register.
    fn value(&mut self, value: Val, ty: TypeId) -> usize {
        if self.cx.compiler.ir_ty(ty).is_none() {
            let p = self.places.place(value, ty);

            self.held(p)
        } else {
            self.scalar(value)
        }
    }

    fn operand(&mut self, operand: LifetimeOperand, ty: TypeId) -> Option<usize> {
        match operand {
            LifetimeOperand::Value(v) => Some(self.value(v, ty)),
            LifetimeOperand::Place(v) => {
                let p = self.places.place(v, ty);

                Some(self.held(p))
            }
            LifetimeOperand::Other => None,
        }
    }

    fn argument(&mut self, args: &[LifetimeArgument], formal: usize) -> Option<usize> {
        let arg = args.iter().find(|a| a.formal == formal)?;

        self.operand(arg.operand, arg.ty)
    }

    fn fixed_array(&self, ty: TypeId) -> bool {
        matches!(
            self.cx.compiler.ty.types.kind(ty),
            TypeKind::Array {
                kind: super::ArrayKind::Fixed(_),
                ..
            }
        )
    }

    fn seed(&mut self, cell: usize, origin: Origin, span: Span) {
        self.ops.push(Op::Seed {
            possible: false,
            cell,
            origin,
            span,
        });
    }

    /// The cell takes the address of `p`, or of its elements: it dangles once the scope that
    /// holds them ends.
    fn frame_pointer(&mut self, cell: usize, p: usize, span: Span) {
        if let Some(scope) = self.frame.scope(self.places, p) {
            self.seed(cell, Origin::Stack(scope), span);
        }
    }

    /// The cell takes a pointer to the storage `region` keeps its elements in.
    fn borrow_storage(&mut self, cell: usize, region: usize, span: Span) {
        if resizable(self.cx, self.places, region) {
            self.borrow(cell, region, Part::Whole, span);
        } else {
            let held = self.held(region);

            self.ops.push(Op::Copy(vec![(cell, held)]));
        }
    }

    /// The cell takes a pointer to the array element that `value` points at, when it is known
    /// to point at one.
    fn borrow_element(&mut self, cell: usize, value: Val, at: Site, span: Span) -> bool {
        let Some(position) = self.elements.position(value, at).filter(|p| p.bounded) else {
            return false;
        };
        let region = self.places.import(&self.elements.places, position.region);
        let length = self.elements.fixed_length(position.region);

        self.borrow(cell, region, Part::Element(position.selector, length), span);
        true
    }

    fn borrow(&mut self, cell: usize, region: usize, part: Part, span: Span) {
        self.ops.push(Op::Borrow(Box::new(Borrow {
            cell,
            region,
            part,
            span,
        })));

        // It dangles already if the array's storage was released.
        if resizable(self.cx, self.places, region) {
            let data = self.data_cell(region);

            self.ops.push(Op::Inherit((cell, data)));
        }
    }

    /// The cell that holds the data pointer of the dynamic array `region`, as far as releases go.
    fn data_cell(&mut self, region: usize) -> usize {
        let data = self
            .places
            .project(region, Projection::Field(jaic::intern::Sym::intern("data")));

        self.held(data)
    }

    fn load(&mut self, (place, value, ty): (Val, Val, TypeId), span: Span) {
        let p = self.places.place(place, ty);
        let target = self.value(value, ty);

        if let Some(&(array, at)) = self.places.data.get(&p) {
            self.borrow_storage(target, array, at);

            if resizable(self.cx, self.places, array) {
                self.array_data.insert(target, array);
            }

            return;
        }

        let source = self.held(p);

        self.ops.push(
            if self.cx.compiler.ty.types.is_pointer(ty)
                || view(self.cx, ty)
                || self.frame.is_released(value)
            {
                Op::PointerLoad(target, source, p, span)
            } else {
                Op::Copy(vec![(target, source)])
            },
        );
    }

    /// A member read through a pointer, and the `data` of a fixed array, which is in the frame.
    fn member(&mut self, event: &Event) {
        let Event::Field {
            base,
            base_ty,
            result,
            result_ty,
            name,
            indirect,
            descriptor,
            span,
            ..
        } = *event
        else {
            return;
        };

        if indirect && let Some(cell) = self.operand(base, base_ty) {
            let span = self.frame.base_span(span);

            self.ops.push(Op::Read {
                cell,
                span,
                members: None,
            });
        }

        if descriptor
            && name.as_str() == "data"
            && self.fixed_array(base_ty)
            && let (LifetimeOperand::Place(base), LifetimeOperand::Value(value)) = (base, result)
        {
            let p = self.places.place(base, base_ty);
            let cell = self.scalar(value);
            let span = self.frame.value_span(value, result_ty).unwrap_or(span);

            self.frame_pointer(cell, p, span);
        }
    }

    fn store(&mut self, (place, value, ty): (Val, Val, TypeId), at: Site, span: Span) {
        let p = self.places.place(place, ty);
        let target = self.held(p);
        let counted = self.elements.place_of(place, ty);

        self.ops.push(Op::IndexWrite(p));

        if let Some(parent) = self.elements.count_parent(counted) {
            let region = self.places.import(&self.elements.places, parent);
            let selector = self.elements.selector(value, Some(parent), at);

            self.ops.push(Op::ends(
                What::Elements(region, Box::new(Mutation::new(Action::Count, selector))),
                span,
            ));
        }

        if self.places.unresolved(p) && !self.frame.is_result(self.places.paths[p].0.0) {
            self.ops.push(Op::Barrier);
        }

        self.ops.push(Op::Replace(p));

        if let Some(&array) = self.places.descriptor_fields.get(&p)
            && !self.elements.is_count(counted)
        {
            self.ops.push(Op::Replace(array));
        }

        let mut copies = vec![(target, self.value(value, ty))];

        if self.cx.compiler.ir_ty(ty).is_none() {
            let source = self.places.place(value, ty);

            for (to, from) in self.places.copied_fields(p, source) {
                copies.push((self.held(to), self.held(from)));
            }
        }

        self.ops.push(Op::Copy(copies));

        if let Some(&(parent, _)) = self.places.data.get(&p)
            && let Some(&ty) = self.places.types.get(&parent)
            && view(self.cx, ty)
        {
            let pair = (self.held(parent), self.scalar(value));

            self.ops.push(Op::Copy(vec![pair]));
        }
    }

    /// The elements this event lets be other ones: a write to what a subscript reads, a loop's
    /// next element, or a subscript that follows no variable and is evaluated again.
    fn select(&mut self, event: &Event) {
        let places = &mut *self.places;
        let (own, selected) = match *event {
            Event::Store {
                place, ..
            }
            | Event::Initialize {
                place, ..
            } => (None, places.selected_by(place)),
            Event::Iteration {
                index, ..
            } => (None, places.selected_by(index)),
            Event::Address {
                place,
                ty,
                ..
            } => {
                let base = places.place(place, ty);

                (None, places.selected_within(base))
            }
            Event::IteratorCopy {
                place,
                ty,
            } => (Some(places.place(place, ty)), places.selected_by(place)),
            Event::Index {
                result,
                result_ty,
                index: None,
                ..
            } if !places.follows_variable(result) => {
                (Some(places.place(result, result_ty)), [].as_slice())
            }
            _ => return,
        };

        self.ops
            .extend(own.iter().chain(selected).map(|&p| Op::Select(p)));
    }
}

fn address_queries(cx: &Cx, body: &LifetimeBody, summaries: &Summaries) -> HashSet<Span> {
    let mut spans = HashSet::default();

    for event in body.blocks.iter().flat_map(|b| &b.events) {
        match event {
            Event::Call {
                callee,
                args,
                ..
            } => {
                let direct =
                    crate::rules::lifetime_summary::address_query(cx.compiler, *callee, args);

                spans.extend(
                    args.iter()
                        .filter(|a| {
                            direct && a.formal == 3
                                || summaries
                                    .procs
                                    .get(callee)
                                    .is_some_and(|s| s.address_queries.contains(&a.formal))
                        })
                        .map(|a| a.span),
                );
            }
            Event::IndirectCall {
                args,
                allocator: true,
                ..
            } if args.iter().find(|a| a.formal == 0).and_then(|a| a.constant) == Some(9) => {
                spans.extend(args.iter().filter(|a| a.formal == 3).map(|a| a.span));
            }
            _ => {}
        }
    }

    spans
}
