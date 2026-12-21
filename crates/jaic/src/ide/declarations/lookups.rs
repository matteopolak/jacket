//! Which bodies and units looked a name up, for an edit that makes the name again.
use super::DeclarationRefused;
use crate::fxhash::{HashMap, HashSet};
use crate::ide::Owner;
use crate::intern::Sym;
use crate::sema::Compiler;
use crate::sema::scope::{EntityKind, ScopeId};
use crate::sema::value::ProcId;

impl Compiler {
    /// The scopes a lookup from `start` can reach declarations in: `start`, the scopes around
    /// it, and the modules those import (and the modules those import, for `using`).
    fn ide_reachable(&self, start: ScopeId) -> HashSet<ScopeId> {
        let mut seen = HashSet::default();
        let mut work = vec![start];

        while let Some(scope) = work.pop() {
            if !seen.insert(scope) {
                continue;
            }

            let s = self.scope(scope);

            work.extend(s.parent);
            work.extend(s.inserted_into);
            work.extend(s.fallbacks.iter().copied());

            for import in &s.imports {
                if let Some(module) = import.module {
                    work.push(self.ns.modules[module.0 as usize].scope);
                }
            }
        }

        seen
    }

    /// The bodies that looked up `name` from a scope that can see declarations of `scope`: what
    /// adding or removing a declaration of `name` there can change the check of.
    #[must_use]
    pub fn ide_bodies_looking_up(&self, scope: ScopeId, name: Sym) -> Vec<ProcId> {
        self.ide_bodies_looking_up_any(&[(scope, name)])
    }

    /// The owners that looked up one of `names` from a scope that reaches the name's scope,
    /// found in one pass over the recorded lookups.
    fn ide_owners_looking_up(
        &self,
        names: &[(ScopeId, Sym)],
        reach: &mut HashMap<ScopeId, HashSet<ScopeId>>,
    ) -> Vec<Owner> {
        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        let mut wanted: HashMap<Sym, Vec<ScopeId>> = HashMap::default();

        for &(scope, name) in names {
            let scopes = wanted.entry(name).or_default();

            if !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }

        let mut found: Vec<Owner> = Vec::new();

        for &(from, looked) in facts.lookups.keys() {
            let Some(scopes) = wanted.get(&looked) else {
                continue;
            };
            let reached = reach
                .entry(from)
                .or_insert_with(|| self.ide_reachable(from));

            if !scopes.iter().any(|s| reached.contains(s)) {
                continue;
            }

            for owner in facts.lookups.owners_of(&(from, looked)) {
                // The body of an instance a sketch made (with stand-in types) is not one a fresh
                // check makes: what looked the name up is the sketch, which is made again with
                // its procedure.
                let owner = match owner {
                    Owner::Body(made) => facts
                        .sketched
                        .iter()
                        .find(|(_, range)| range.contains(&(made.0 as usize)))
                        .map_or(owner, |(&origin, _)| Owner::Sketch(origin)),
                    other => other,
                };

                if !found.contains(&owner) {
                    found.push(owner);
                }
            }
        }

        found
    }

    /// The bodies that looked up any of `names` (see `ide_bodies_looking_up`), in id order.
    pub(super) fn ide_bodies_looking_up_any(&self, names: &[(ScopeId, Sym)]) -> Vec<ProcId> {
        let mut bodies: Vec<ProcId> = self
            .ide_owners_looking_up(names, &mut HashMap::default())
            .into_iter()
            .filter_map(|o| match o {
                Owner::Body(id) => Some(id),
                _ => None,
            })
            .collect();

        bodies.sort_by_key(|id| id.0);
        bodies
    }

    /// The owners that looked up one of `names`, to make again. The edit is refused when one of
    /// them is a check made once as the program loaded: a directive, the entity of a named
    /// import (whose arguments are evaluated when it resolves) or the layout of the `Context`
    /// (the types of its `#add_context` members). Nothing makes those again.
    pub(super) fn ide_owners_to_redo(
        &self,
        names: &[(ScopeId, Sym)],
        reach: &mut HashMap<ScopeId, HashSet<ScopeId>>,
    ) -> Result<Vec<Owner>, DeclarationRefused> {
        let owners = self.ide_owners_looking_up(names, reach);
        let context = self
            .ty
            .context_type
            .and_then(|ty| self.ty.types.as_struct(ty));
        let read = owners.iter().any(|owner| match owner {
            Owner::Directive(_) => true,
            Owner::Layout(s) => Some(*s) == context,
            Owner::Entity(id) => matches!(self.entity(*id).kind, EntityKind::Import(_)),
            _ => false,
        });

        if read {
            return Err(DeclarationRefused::ReadByDirective);
        }

        Ok(owners)
    }
}
