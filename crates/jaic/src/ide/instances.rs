//! Which instances of the generic structs of the recorded files are in use. A struct with none
//! is sketched with stand-in types, and one with some is described by them: an edit that changes
//! the set is checked as a program.
use super::Owner;
use crate::fxhash::{HashMap, HashSet};
use crate::ide::Recorder;
use crate::sema::Compiler;
use crate::sema::value::PolyStructId;
use crate::types::{StructId, TypeId, TypeKind};

/// The instances in use, each by its generic struct and name (an instance made again for a type
/// that was declared again is a new type of the same name), sorted.
pub(crate) type InstancesInUse = Vec<(PolyStructId, String)>;

impl Compiler {
    /// The running owner asked for `instance` of a generic struct.
    pub(crate) fn ide_note_struct_instance(&mut self, instance: TypeId) {
        if self.ed.sketching() {
            return;
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.struct_instances.insert(facts.owner, instance);
        }
    }

    /// The instances of generic structs of the recorded files that something other than an
    /// instance asked for, and those they ask for in turn: an instance that only itself names
    /// (`next: *Node(T)`) is not in use.
    pub(crate) fn ide_instances_in_use(&mut self) -> InstancesInUse {
        let mut recorded: Vec<(PolyStructId, TypeId)> = Vec::new();

        for i in 0..self.ty.poly_structs.len() {
            let p = &self.ty.poly_structs[i];
            let file = p.lit.span.file;
            let instances: Vec<TypeId> = p.instances.values().copied().collect();

            if !instances.is_empty() && self.ide_wants_pub(file) {
                recorded.extend(instances.into_iter().map(|t| (PolyStructId(i as u32), t)));
            }
        }

        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        // What the layout of each instance, or the creation of a struct's instances, asked for.
        let mut layouts: HashMap<StructId, TypeId> = HashMap::default();
        let mut creations: HashMap<PolyStructId, Vec<TypeId>> = HashMap::default();

        for &(ps, t) in &recorded {
            if let TypeKind::Struct(s) = *self.ty.types.kind(t) {
                layouts.insert(s, t);
            }

            creations.entry(ps).or_default().push(t);
        }

        let mut asks: HashMap<TypeId, Vec<TypeId>> = HashMap::default();
        let mut work: Vec<TypeId> = Vec::new();

        for &(_, t) in &recorded {
            for owner in facts.struct_instances.owners_of(&t) {
                let askers: &[TypeId] = match owner {
                    Owner::Layout(s) => match layouts.get(&s) {
                        Some(asker) => std::slice::from_ref(asker),
                        None => &[],
                    },
                    Owner::PolyStruct(ps) => creations.get(&ps).map_or(&[], Vec::as_slice),
                    _ => &[],
                };

                if askers.is_empty() {
                    work.push(t);
                }

                for &asker in askers {
                    asks.entry(asker).or_default().push(t);
                }
            }
        }

        let mut used: HashSet<TypeId> = HashSet::default();

        while let Some(t) = work.pop() {
            if used.insert(t) {
                work.extend(asks.get(&t).into_iter().flatten().copied());
            }
        }

        let mut out: InstancesInUse = recorded
            .iter()
            .filter(|(_, t)| used.contains(t))
            .map(|&(ps, t)| (ps, self.ty.types.name(t)))
            .collect();

        out.sort_by(|a, b| (a.0.0, &a.1).cmp(&(b.0.0, &b.1)));

        out
    }
}
