//! Where a value leaves the frame: it is stored, by this body or by a callee, in a place that
//! can be read after the procedure returns.
use super::super::inside;
use super::calls::{Call, UNKNOWN};
use super::frame::PARAMETERS;
use super::{Event, LifetimeOperand, Lower, Op, Origin, Span, Val};
use crate::rules::lifetime_summary::{Root, Seen};

impl Lower<'_> {
    /// The value of a store, where its place outlives it.
    pub(super) fn stored_escapes(&mut self, event: &Event) {
        let Event::Store {
            place,
            value,
            ty,
            span,
            ..
        } = *event
        else {
            return;
        };
        let procs = &self.summaries.procs;
        let p = self.places.place(place, ty);

        if self.places.unresolved(p)
            && let Some(local) = self.resolver.local_destination(place, ty, procs)
        {
            let local = self.places.import(&self.resolver.places, local);

            if !self.frame.outlives(self.places, local) && self.survives(local, value) {
                return;
            }
        }

        if !self.frame.outlives(self.places, p) {
            return;
        }

        let mut stored = vec![(self.value(value, ty), p)];

        // Pointer outputs are replayed at their callers. Concrete value sinks need separate
        // observations for each stored aggregate field.
        if !self.places.unresolved(p) && self.cx.compiler.ir_ty(ty).is_none() {
            let source = self.places.place(value, ty);

            for (to, from) in self.places.copied_fields(p, source) {
                stored.push((self.held(from), to));
            }
        }

        let span = self.frame.stored_span(span);
        let parameter = self.writes_temporary(event);
        let temporary = self.places.unresolved(p)
            && (self.in_temporary(place) || self.in_temporary(self.places.paths[p].0.0));

        for (cell, to) in stored {
            self.escape((cell, span), to, true, parameter, temporary);
        }
    }

    /// The values a call stores in places that outlive them.
    pub(super) fn call_escapes(&mut self, call: &Call<'_>) {
        let adds =
            call.callee != UNKNOWN && self.cx.compiler.proc_has_note(call.callee, "AddsToArray");

        if adds {
            self.added(call);
        }

        self.temporary_stores(call);

        // A field the callee always leaves holding an argument holds it here too.
        for (dest, arg) in self.resolver.retained(call.event, &self.summaries.procs) {
            let Some(p) = self.resolver.materialize_place(&dest) else {
                continue;
            };
            let Some(source) = self.operand(arg.operand, arg.ty) else {
                continue;
            };
            let p = self.places.import(&self.resolver.places, p);
            let held = self.held(p);

            // `added` has looked at the value already; a second look at the same place would
            // end the first one's retention. Temporary storage is left to `temporary_stores`:
            // whether the holder outlives a reset depends on how it was allocated.
            if !adds && self.frame.outlives(self.places, p) {
                self.escape((source, arg.span), p, true, true, false);
            }

            self.ops.push(Op::Copy(vec![(held, source)]));
        }
    }

    /// The value added to an array that outlives it.
    fn added(&mut self, call: &Call<'_>) {
        let find = |formal| call.args.iter().find(|a| a.formal == formal);
        let (Some(array), Some(value)) = (find(0), find(1)) else {
            return;
        };
        let (LifetimeOperand::Value(v) | LifetimeOperand::Place(v)) = array.operand else {
            return;
        };
        let p = if let Some(p) = self.resolver.object(array) {
            self.places.import(&self.resolver.places, p)
        } else {
            let types = &self.cx.compiler.ty.types;

            self.places
                .place(v, types.pointee(array.ty).unwrap_or(array.ty))
        };

        if self.frame.outlives(self.places, p)
            && let Some(cell) = self.operand(value.operand, value.ty)
        {
            let parameter = self.writes_temporary(call.event);
            let temporary = self.in_temporary(self.places.paths[p].0.0);

            self.escape((cell, value.span), p, false, parameter, temporary);
        }
    }

    /// The places a callee leaves holding temporary storage, checked where it is known whether
    /// they outlive it.
    fn temporary_stores(&mut self, call: &Call<'_>) {
        let procs = &self.summaries.procs;
        let strict = self.strict();
        let sure = (self.resolver).temporary_destinations(call.event, procs, true);

        for own in (self.resolver).temporary_destinations(call.event, procs, !strict) {
            let root = (self.resolver)
                .location(own, procs, &mut Seen::default(), 0)
                .map(|path| path.root);
            let p = self.places.import(&self.resolver.places, own);
            let cell = self.held(p);

            self.ops.push(Op::Seed {
                possible: !sure.contains(&own),
                cell,
                origin: Origin::Temporary,
                span: call.span,
            });

            if self.frame.outlives(self.places, p) {
                let parameter = matches!(root, Some(Root::Parameter(_)));
                let temporary = root == Some(Root::Temporary);

                self.escape((cell, call.span), p, false, parameter, temporary);
            }
        }
    }

    fn escape(
        &mut self,
        (cell, span): (usize, Span),
        to: usize,
        store: bool,
        parameter_target: bool,
        temporary_target: bool,
    ) {
        let target = self.held(to);

        self.ops.push(Op::Escape {
            cell,
            span,
            pointer: self.places.unresolved(to),
            target,
            store,
            temporary_target,
            parameter_target,
        });
    }

    /// Whether callers look at what this event stores: its summary says it stores temporary
    /// storage where they can.
    fn writes_temporary(&mut self, event: &Event) -> bool {
        !(self.resolver)
            .temporary_writes(event, &self.summaries.procs)
            .is_empty()
    }

    fn in_temporary(&self, pointer: Val) -> bool {
        (self.resolver.value(pointer, &self.summaries.procs))
            .is_some_and(|p| p.root == Root::Temporary)
    }

    /// Whether the storage `value` points at lasts as long as the local that `target` is in.
    fn survives(&self, target: usize, value: Val) -> bool {
        let Some(holder) = self.frame.scope(self.places, target) else {
            return true;
        };
        let Some(Root::Local(source)) =
            (self.resolver.value(value, &self.summaries.procs)).map(|path| path.root)
        else {
            return true;
        };

        self.frame
            .scope(&self.resolver.places, source)
            .is_none_or(|scope| scope == PARAMETERS || inside(self.cx, holder, scope))
    }
}
