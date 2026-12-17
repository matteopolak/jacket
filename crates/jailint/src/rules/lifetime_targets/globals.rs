//! Closed program-data procedure slots. Exports and exposed addresses keep an open-world member.
use jaic::ir::{GlobalId, RelocTarget, Storage};
use jaic::types::TypeId;

use super::{
    Compiler, Event, HashMap, HashSet, LifetimeBody, LifetimeOperand, ProcId, Set, Val, procedure,
};

#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub global: GlobalId,
    pub ty: TypeId,
    pub private: bool,
}

use jaic::sema::{
    procs::ProcTarget,
    scope::{EntityState, Resolved},
};

#[derive(Default, PartialEq, Debug)]
pub(in crate::rules) struct Globals {
    pub initial: HashMap<GlobalId, Set>,
    pub users: HashMap<GlobalId, HashSet<ProcId>>,
    pub used_by: HashMap<ProcId, HashSet<GlobalId>>,
}

pub(super) fn slots(compiler: &Compiler, body: &LifetimeBody) -> HashMap<Val, Slot> {
    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .filter_map(|e| {
            let Event::Expression {
                operand: LifetimeOperand::Place(v),
                ty,
                entity: Some(entity),
                ..
            } = e
            else {
                return None;
            };

            if !procedure(compiler, *ty) {
                return None;
            }

            let EntityState::Done(Resolved::Global {
                storage: Storage::Data(id),
                ..
            }) = compiler.entity(*entity).state
            else {
                return None;
            };

            Some((
                *v,
                Slot {
                    global: id,
                    ty: *ty,
                    private: compiler.entity(*entity).file_private
                        || !compiler.entity(*entity).exported,
                },
            ))
        })
        .collect()
}

impl Globals {
    /// What `build` would find over only the procedures of `valid`, taken from what it found
    /// over a program that holds them. That holds when every user of a global that a procedure
    /// of `valid` uses is itself in `valid`, as the dependency closure of `selected::retain` is.
    pub(in crate::rules) fn restricted(mut self, valid: &HashMap<ProcId, &LifetimeBody>) -> Self {
        self.used_by.retain(|id, _| valid.contains_key(id));
        self.users
            .retain(|_, users| users.iter().any(|id| valid.contains_key(id)));
        self.initial.retain(|id, _| self.users.contains_key(id));
        self
    }

    pub(in crate::rules) fn build(
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
    ) -> Self {
        let mut this = Self::default();
        let mut exposed = HashSet::default();
        let mut private = HashSet::default();

        for (&id, body) in valid {
            let slots = slots(compiler, body);

            for slot in slots.values() {
                let global = slot.global;

                if slot.private {
                    private.insert(global);
                }

                this.users.entry(global).or_default().insert(id);
                this.used_by.entry(id).or_default().insert(global);
            }

            for event in body.blocks.iter().flat_map(|b| &b.events) {
                if let Event::Address {
                    place, ..
                }
                | Event::BoxAny {
                    place, ..
                } = event
                    && let Some(global) = slots.get(place)
                {
                    exposed.insert(global.global);
                }
            }
        }

        if this.users.is_empty() {
            return this;
        }

        let mut targets = HashMap::default();

        for (id, proc) in compiler.pr.iter() {
            let key = match proc.target {
                Some(ProcTarget::Func(f)) => Some(RelocTarget::Func(f)),
                Some(ProcTarget::Foreign(f)) => Some(RelocTarget::Foreign(f)),
                None => None,
            };

            if let Some(key) = key {
                targets.insert(key, id);
            }
        }

        for &id in this.users.keys() {
            let global = &compiler.out.program.globals[id.0 as usize];
            let retained = compiler
                .ed
                .facts()
                .and_then(|f| f.lifetime_procedure_globals.get(&id));
            let relocs = retained.map_or(global.relocs.as_slice(), |(_, relocs)| relocs.as_slice());
            let mut set = Set {
                unknown: global.export.is_some()
                    || exposed.contains(&id)
                    || (!global.read_only && !private.contains(&id)),
                ..Set::default()
            };

            if relocs.is_empty() {
                set.unknown |= retained.map_or_else(
                    || global.init.iter().any(|&b| b != 0),
                    |(nonzero, _)| *nonzero,
                );
            } else {
                for reloc in relocs {
                    if reloc.offset == 0
                        && reloc.addend == 0
                        && let Some(&proc) = targets.get(&reloc.target)
                    {
                        set.procedures.insert(proc);
                    } else {
                        set.unknown = true;
                    }
                }
            }

            this.initial.insert(id, set);
        }

        this
    }
}
