//! Logical-entry return contracts and selector substitution.
use super::{Def, LifetimeArgument, Path, Procs, Resolver, Root, Selector, Val, value};
use crate::rules::lifetime_summary::Seen;

impl Resolver<'_> {
    /// The definitions of the value that `value` is a copy of, behind copies and the variables
    /// that are written once and that nothing else can write.
    pub(super) fn settled(&self, mut value: Val) -> &[Def<'_>] {
        // A longer chain is a loop that copies a variable to itself.
        for _ in 0..24 {
            let defs = self.values.get(&value).map_or(&[][..], Vec::as_slice);

            value = match *defs {
                [Def::Copy(source)] => source,
                [Def::Load(place, _)] => match self.written_once(place) {
                    Some(source) => source,
                    None => return defs,
                },
                _ => return defs,
            };
        }

        &[]
    }

    /// The only value the local `place` ever holds.
    fn written_once(&self, place: usize) -> Option<Val> {
        let [value] = self.writes.get(&place)?.as_slice() else {
            return None;
        };

        (self.owned.contains(&self.places.root_of(place)) && !self.exposed.contains(&place))
            .then_some(*value)
    }

    /// The place whose address `value` is.
    pub(in crate::rules) fn stored_address(&self, value: Val) -> Option<usize> {
        let [Def::Address(place), more @ ..] = self.settled(value) else {
            return None;
        };

        more.iter()
            .all(|def| matches!(def, Def::Address(other) if other == place))
            .then_some(*place)
    }

    pub(super) fn swap_effect(
        &self,
        event: &super::Event,
        all: &Procs,
        facts: &crate::rules::lifetime_movement::facts::Facts,
        site: crate::rules::lifetime_movement::facts::Site,
    ) -> Option<super::Effect> {
        let super::Event::Call {
            callee,
            args,
            ..
        } = event
        else {
            return None;
        };

        if !super::swap::swaps_arguments(self.compiler, *callee) {
            return None;
        }

        let position =
            |formal| facts.position(value(args.iter().find(|a| a.formal == formal)?)?, site);
        let a = position(0)?;
        let b = position(1)?;

        if a.region != b.region || !a.bounded || !b.bounded {
            return None;
        }

        let p = self.places.lookup(&facts.places, a.region)?;
        let mut target = self.location(p, all, &mut Seen::default(), 0)?;

        if !matches!(target.root, Root::Parameter(_)) {
            return None;
        }

        target.steps.push(super::Step::Storage);
        Some(super::Effect::new(
            target,
            super::Kind::Mutation(super::lifetime_movement::Mutation {
                action: super::lifetime_movement::Action::Swap,
                first: a.selector,
                second: b.selector,
            }),
        ))
    }

    /// Writing a built-in descriptor count changes its logical extent. A by-value
    /// descriptor's header is private to the callee and must not shrink the caller's view.
    pub(super) fn count_effect(&self, event: &super::Event, all: &Procs) -> Option<super::Effect> {
        let super::Event::Store {
            place,
            ty,
            constant: Some(n),
            ..
        } = *event
        else {
            return None;
        };
        let p = self.places.existing(place, ty)?;

        if !matches!(self.places.paths[p].1.last(), Some(super::Projection::Field(name)) if name.as_str() == "count")
        {
            return None;
        }

        let parent = *self.places.descriptor_fields.get(&p)?;
        let mut target = self.location(parent, all, &mut Seen::default(), 0)?;
        let Root::Parameter(formal) = target.root else {
            return None;
        };
        let by_pointer = self
            .params
            .values()
            .any(|(n, ty)| *n == formal && self.compiler.ty.types.is_pointer(*ty));

        if !by_pointer && !target.steps.contains(&super::Step::Deref) {
            return None;
        }

        target.steps.push(super::Step::Storage);
        Some(super::Effect::new(
            target,
            super::Kind::Mutation(super::lifetime_movement::Mutation::new(
                super::lifetime_movement::Action::Count,
                Selector::Constant(n as i64 as i128),
            )),
        ))
    }

    pub(super) fn selector_actual(
        &self,
        selector: Selector,
        args: &[LifetimeArgument],
        all: &Procs,
    ) -> Selector {
        match selector {
            Selector::Formal(formal) => {
                args.iter()
                    .find(|a| a.formal == formal)
                    .map_or(Selector::Unknown, |a| {
                        if let Some(n) = a.constant {
                            return Selector::Constant(n as i64 as i128);
                        }

                        let Some(v) = value(a) else {
                            return Selector::Unknown;
                        };

                        match self.value(v, all) {
                            Some(Path {
                                root: Root::Parameter(p),
                                steps,
                            }) if steps.is_empty() => Selector::Formal(p),
                            _ => Selector::Local(v),
                        }
                    })
            }
            Selector::Local(_) => Selector::Unknown,
            other => other,
        }
    }

    /// The array and the selector of the element a call returned as `value`.
    pub(crate) fn element(&self, value: Val, all: &Procs) -> Option<(Path, Selector)> {
        let [Def::Call(callee, args, index)] = self.settled(value) else {
            return None;
        };
        let (path, key) = all.get(callee)?.elements.get(index)?;

        Some((
            self.substitute(path, args, all, &mut Seen::default(), 0)?,
            self.selector_actual(*key, args, all),
        ))
    }
}
