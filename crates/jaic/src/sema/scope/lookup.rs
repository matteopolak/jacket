//! Name lookup through scopes, imports and using entries.
use super::model::{EntityId, EntityKind, Found, ScopeId, ScopeKind, UsingEntry, UsingProvider};
use super::module_lookup::filter_name;
use crate::few::Few;
use crate::sema::ast::UsingFilter;
use crate::sema::{Arc, Compiler, HashSet, ModuleId, Result, Sym};

/// Scopes with more imports than this are asked through an `import_plan`.
const IMPORT_PLAN_MIN: usize = 16;

impl Compiler {
    /// Look up `name` starting at `scope`, ignoring `using` struct members.
    pub fn lookup(&mut self, scope: ScopeId, name: Sym) -> Result<Few<EntityId>> {
        match self.lookup_full(scope, name)? {
            Found::Entities(ids) => Ok(ids),
            Found::Using(..) => Ok(Few::new()),
        }
    }

    /// Full lookup. Procedures from several scopes merge into one overload
    /// set; any other binding shadows everything outside it. `using` entries
    /// of a scope are consulted after its own names.
    pub fn lookup_full(&mut self, scope: ScopeId, name: Sym) -> Result<Found> {
        self.ide_note_lookup(scope, name);

        if self.ct.twin.recording() {
            self.ct.twin.note_reference(name);
        }

        let mut found = self.lookup_full_raw(scope, name)?;

        // What a module of the program found through its own scopes.
        if self.ns.files_then.is_some()
            && let Found::Entities(ids) = &mut found
            && ids.iter().any(|&e| !self.declared_later(e))
        {
            ids.retain(|&e| !self.declared_later(e));
        }

        if self.pr.waiting_depth > 0 && matches!(&found, Found::Entities(ids) if ids.is_empty()) {
            self.pr.missed_names.push(name);
        }

        self.note_outer_use(scope, name, &found);

        // A `#placeholder` reached through an import gives way to its definition (added
        // to the module by a metaprogram) found along with it.
        Ok(match found {
            Found::Entities(ids)
                if ids.len() > 1
                    && self.ns.placeholders_declared
                    && ids
                        .iter()
                        .any(|&e| matches!(self.entity(e).kind, EntityKind::Placeholder))
                    && ids
                        .iter()
                        .any(|&e| !matches!(self.entity(e).kind, EntityKind::Placeholder)) =>
            {
                Found::Entities(
                    ids.into_iter()
                        .filter(|&e| !matches!(self.entity(e).kind, EntityKind::Placeholder))
                        .collect(),
                )
            }
            other => other,
        })
    }

    /// Whether `entity` is of a file of the program that came after what is being checked again
    /// was first asked for (`Namespaces::files_then`).
    fn declared_later(&self, entity: EntityId) -> bool {
        self.ns.files_then.is_some_and(|files| {
            let file = self.entity(entity).span.file;

            file.0 >= files && !self.is_library_file(file)
        })
    }

    /// What a cached answer about `scope`'s own contents holds for: the generation of its kind.
    /// A module, file or root scope changes with `declaration_generation`; a struct's scope
    /// gains names when the struct is instantiated, which only `namespace_generation` counts.
    fn scope_generation(&self, scope: ScopeId) -> u64 {
        match self.scope(scope).kind {
            ScopeKind::Module | ScopeKind::File | ScopeKind::Root => {
                self.epochs.declaration_generation
            }
            _ => self.epochs.namespace_generation,
        }
    }

    fn lookup_full_raw(&mut self, scope: ScopeId, name: Sym) -> Result<Found> {
        // Body scopes hold only declarations, and a name declared as one local is final. The
        // walk up through them needs none of the machinery of module and file scopes.
        let mut start = scope;

        loop {
            let s = self.scope(start);
            // A struct body is as plain when it holds no `using` field, nothing is pending in
            // it and the name is not one of its own (checked below with the other kinds).
            let plain = match s.kind {
                ScopeKind::Proc | ScopeKind::Block => true,
                ScopeKind::Struct(_) => s.pending_done >= s.pending.len(),
                _ => false,
            };

            if !plain
                || !s.usings.is_empty()
                || !s.imports.is_empty()
                || (matches!(s.kind, ScopeKind::Struct(_)) && self.has_using_field(start))
            {
                break;
            }

            if let Some(ids) = self.scope_names(start, name) {
                if let &[id] = ids.as_slice()
                    && matches!(self.entity(id).kind, EntityKind::Local { .. })
                    && self.diag.dependencies.bindings.is_empty()
                {
                    return Ok(Found::Entities(Few::one(id)));
                }

                break;
            }

            match s.parent {
                Some(parent) => start = parent,
                None => break,
            }
        }

        // The answer from a file or module scope on only changes with the namespace.
        let remember = matches!(self.scope(start).kind, ScopeKind::File | ScopeKind::Module)
            && !self.ed.is_live()
            && !self.epochs.lookup_without_expansion
            && self.ns.reexport_visiting.is_empty()
            && self.ns.files_then.is_none()
            && self.diag.dependencies.bindings.is_empty();
        let generation = self.epochs.declaration_generation;

        if remember
            && let Some((at, ids)) = self.caches.scope_hits.get(&(start, name))
            && *at == generation
        {
            return Ok(Found::Entities(ids.clone()));
        }

        let outer = std::mem::replace(&mut self.caches.module_names_unsettled, false);
        let mut settled = true;
        let result = self.lookup_from(scope, start, name, &mut settled);
        let inner = self.caches.module_names_unsettled;

        self.caches.module_names_unsettled = outer || inner;

        if remember
            && settled
            && !inner
            && self.epochs.declaration_generation == generation
            && let Ok(Found::Entities(ids)) = &result
            && !ids.is_empty()
            && !ids.iter().any(|&e| self.entity_is_alias(e))
        {
            self.caches
                .scope_hits
                .insert((start, name), (generation, ids.clone()));
        }

        result
    }

    /// Looks `name` up from `start`, the first scope of the chain from `scope` that is more than
    /// a plain body scope. `settled` is cleared when something the answer rests on can change
    /// without the namespace changing.
    fn lookup_from(
        &mut self,
        scope: ScopeId,
        start: ScopeId,
        name: Sym,
        settled: &mut bool,
    ) -> Result<Found> {
        let mut found: Few<EntityId> = Few::new();
        // Has a scope's own declaration (not an import or a `using`) been collected yet?
        let mut declared = false;
        let mut current = Some(start);

        while let Some(sid) = current {
            // A name this scope already binds to a non-procedure is final (another
            // declaration would be a redefinition): pending items need not run first. Only
            // module and file scopes have pending items.
            let pending = {
                let s = self.scope(sid);
                s.pending_done < s.pending.len()
            };

            if pending && !self.epochs.lookup_without_expansion {
                let settled = self.scope_names(sid, name).is_some_and(|ids| {
                    ids.iter().any(|&e| {
                        !matches!(self.entity(e).kind, EntityKind::Placeholder)
                            && !self.entity_is_overloadable(e)
                    })
                });

                if !settled {
                    self.expand_pending(sid)?;
                }
            }

            if let Some(ids) = self.scope_names(sid, name) {
                let mut ids = self.diag.bound_entities(ids);

                if self.ns.files_then.is_some() {
                    ids.retain(|&e| !self.declared_later(e));
                }

                // A `#placeholder` gives way to the real declaration (possibly
                // added later by a metaprogram).
                let is_placeholder =
                    |e: &EntityId| matches!(self.entity(*e).kind, EntityKind::Placeholder);

                if ids.iter().any(is_placeholder) {
                    let defined = ids.iter().any(|e| !is_placeholder(e));

                    ids.retain(|e| !is_placeholder(e) || (!defined && found.is_empty()));
                }

                if !ids.is_empty() {
                    // What a module declares itself beats what its files import, though a file
                    // is nearer: only procedures from both sides form one overload set.
                    if !declared
                        && self.scope(sid).kind == ScopeKind::Module
                        && !found.is_empty()
                        && !ids.iter().all(|&e| self.overloadable_or_alias(e))
                    {
                        return Ok(Found::Entities(ids));
                    }

                    declared = true;

                    if self.collect(&mut found, ids) {
                        return Ok(Found::Entities(found));
                    }
                }
            }

            // What `sid`'s `using`s, imports and the implicit modules hold under `name` can
            // only change with the namespace: a miss is remembered for this generation.
            let generation = self.scope_generation(sid);
            let key = (sid, name);
            // Body scopes gain `using`s and imports without moving the generation.
            let stable = !matches!(
                self.scope(sid).kind,
                ScopeKind::Proc | ScopeKind::Block | ScopeKind::Macro
            );

            *settled &= stable && self.ns.reexport_visiting.is_empty();
            let known_miss = stable
                && self.caches.scope_misses.get(&key) == Some(&generation)
                && self.ns.reexport_visiting.is_empty();
            let try_remember = stable
                && !known_miss
                && self.ns.reexport_visiting.is_empty()
                && self.ns.files_then.is_none();
            let mut cacheable = try_remember;
            // Did the usings, imports or implicit modules of this scope hold the name at all?
            let mut contributed = false;

            if !known_miss {
                // Entries added while these are searched are not seen by this lookup.
                for k in 0..self.scope(sid).usings.len() {
                    let Some(entry) = self.scope(sid).usings.get(k) else {
                        break;
                    };

                    if let UsingEntry::Module(m, filter) = entry {
                        let Some(target) = filter_name(filter.as_deref(), name) else {
                            continue;
                        };
                        let m = *m;

                        if let Some(result) =
                            self.merge_module_lookup(&mut found, m, target, &mut contributed)?
                        {
                            return Ok(result);
                        }
                    } else {
                        cacheable = false;
                        *settled = false;
                        let entry = entry.clone();

                        if let Some(result) = self.merge_using_member(&mut found, &entry, name)? {
                            return Ok(result);
                        }
                    }
                }

                // A struct body also sees the constants and parameters of the structs its
                // `using` fields hold (`using v: Vec(3); extra: [N] int;`).
                if matches!(self.scope(sid).kind, ScopeKind::Struct(_)) && self.has_using_field(sid)
                {
                    cacheable = false;
                    *settled = false;

                    if found.is_empty()
                        && let Some(ids) = self.using_field_constants(sid, name)?
                        && self.collect(&mut found, ids.into_iter().collect())
                    {
                        return Ok(Found::Entities(found));
                    }
                }

                let imports = self.scope(sid).imports.len();
                let mut mid_mapping = false;
                // A module's files each write their own `#import "Basic";` into one scope, so
                // the same unfiltered module repeats many times: once it has been asked, asking
                // again cannot add a name. The editor's unused-import lint records each import.
                let mut settled_by_import: Option<Few<EntityId>> = None;
                let mut asked = [ModuleId(u32::MAX); 8];
                let mut asked_len = 0;
                let skip_repeats = !self.ed.is_live();
                let plan = if skip_repeats && imports > IMPORT_PLAN_MIN {
                    self.import_plan(sid)
                } else {
                    None
                };

                for n in 0..plan.as_ref().map_or(imports, |p| p.len()) {
                    let i = plan.as_ref().map_or(n, |p| p[n] as usize);

                    // One that waits for a use, and lacks the name: nothing to ask.
                    if self.waits_without(sid, i, name) {
                        continue;
                    }

                    let resolved = match self.scope(sid).imports[i].module {
                        Some(module) => Some(module),
                        // A mapper runs arbitrary compile-time code, which needs modules whose
                        // `#if`s are still expanding; it waits for an ordinary lookup.
                        None if self.epochs.lookup_without_expansion
                            && self.scope(sid).imports[i].is_mapped() =>
                        {
                            self.epochs.in_progress_misses += 1;
                            None
                        }
                        None => self.lookup_import(sid, i)?,
                    };
                    let Some(module) = resolved else {
                        cacheable = false;
                        *settled = false;

                        continue;
                    };

                    if skip_repeats
                        && matches!(self.scope(sid).imports[i].filter, UsingFilter::None)
                    {
                        if asked[..asked_len].contains(&module) {
                            continue;
                        }

                        if asked_len < asked.len() {
                            asked[asked_len] = module;
                            asked_len += 1;
                        }
                    }

                    // Names are still unmapped while the mapper runs: a miss now may be a hit
                    // once it has, so it must not be remembered.
                    if self.scope(sid).imports[i].is_mapped() {
                        mid_mapping = true;
                        *settled = false;
                    }

                    {
                        let Some(target) =
                            filter_name(Some(&self.scope(sid).imports[i].filter), name)
                        else {
                            continue;
                        };

                        // An earlier import settled the name on something that is not a
                        // procedure: a later one that declares another such thing makes the
                        // name ambiguous, which the use reports.
                        if let Some(settled) = &mut settled_by_import {
                            self.add_rival_declarations(settled, module, target)?;
                            continue;
                        }

                        let before = found.len();
                        let result =
                            self.merge_module_lookup(&mut found, module, target, &mut contributed)?;

                        if result.is_some() || found.len() > before {
                            self.ide_note_import_use(sid, i);
                            self.marks_import_used(sid, i);
                        }

                        match result {
                            Some(Found::Entities(ids)) => settled_by_import = Some(ids),
                            Some(other) => return Ok(other),
                            None => {}
                        }
                    }
                }

                if let Some(settled) = settled_by_import {
                    return Ok(Found::Entities(settled));
                }

                // Preload and Runtime_Support are implicitly visible to every module.
                if self.scope(sid).kind == ScopeKind::Module {
                    for implicit in [self.ns.preload, self.ns.runtime_support]
                        .into_iter()
                        .flatten()
                    {
                        if self.scope(sid).module == implicit {
                            continue;
                        }

                        if let Some(result) =
                            self.merge_module_lookup(&mut found, implicit, name, &mut contributed)?
                        {
                            return Ok(result);
                        }
                    }
                }

                if mid_mapping && !contributed {
                    if found.is_empty() {
                        self.epochs.in_progress_misses += 1;
                    }

                    cacheable = false;
                }

                if cacheable && !contributed && self.scope_generation(sid) == generation {
                    self.caches.scope_misses.insert(key, generation);
                }
            }

            current = self.scope(sid).parent;
        }

        if found.is_empty() {
            let mut current = Some(scope);

            while let Some(sid) = current {
                for fallback in self.scope(sid).fallbacks.clone() {
                    if let Found::Entities(ids) = self.lookup_full(fallback, name)?
                        && !ids.is_empty()
                    {
                        // The scopes a `Code` was made in answer for this scope only: the
                        // file it is inserted in must not remember them.
                        *settled = false;
                        return Ok(Found::Entities(ids));
                    }
                }

                current = self.scope(sid).parent;
            }

            if let Some(cycle) = self.blocked_declaration(scope, name) {
                return Err(cycle);
            }

            return Ok(Found::Entities(found));
        }

        Ok(Found::Entities(found))
    }

    /// The imports of `scope` a lookup has to ask, when it has many: each unfiltered module
    /// once, at its first import, and every filtered import. `None` while some import is not
    /// loaded yet. Kept for as long as the namespace stays as it was.
    fn import_plan(&mut self, scope: ScopeId) -> Option<Arc<[u32]>> {
        let generation = self.scope_generation(scope);
        let imports = &self.scope(scope).imports;

        if let Some((at, len, plan)) = self.caches.import_plans.get(&scope)
            && *at == generation
            && *len == imports.len()
        {
            return Some(plan.clone());
        }

        let mut plain: HashSet<ModuleId> = HashSet::default();
        let mut plan = Vec::new();

        for (i, entry) in imports.iter().enumerate() {
            if entry.deferred.is_some() {
                plan.push(i as u32);
                continue;
            }

            let module = entry.module?;

            if matches!(entry.filter, UsingFilter::None) && !plain.insert(module) {
                continue;
            }

            plan.push(i as u32);
        }

        let plan: Arc<[u32]> = plan.into();
        let len = imports.len();

        self.caches
            .import_plans
            .insert(scope, (generation, len, plan.clone()));
        Some(plan)
    }

    /// Adds to `settled`, the non-procedures an import of a scope brings in under a name, those
    /// that `module` declares under `name` and that are none of them yet. Procedures join the
    /// overloads of the name, not its declarations.
    fn add_rival_declarations(
        &mut self,
        settled: &mut Few<EntityId>,
        module: ModuleId,
        name: Sym,
    ) -> Result<()> {
        let Found::Entities(ids) = self.module_lookup(module, name)? else {
            return Ok(());
        };

        for id in ids {
            if !settled.contains(&id) && !self.overloadable_or_alias(id) {
                settled.push(id);
            }
        }

        Ok(())
    }

    /// The `using`s of the scope that provides `name` when two or more of them bring it in, so
    /// the name cannot say which one it means; empty otherwise. The same variable or type named
    /// by two `using`s is one provider.
    pub(in crate::sema) fn ambiguous_using_providers(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Result<Vec<UsingProvider>> {
        let mut current = Some(scope);

        while let Some(sid) = current {
            let mut providers = Vec::new();

            for k in 0..self.scope(sid).usings.len() {
                let entry = self.scope(sid).usings[k].clone();
                let provider = match (entry.place_entity(), entry.member_type()) {
                    (Some(entity), _) => UsingProvider::Variable(entity),
                    (None, Some(ty)) => UsingProvider::Type(ty),
                    (None, None) => continue,
                };

                if !providers.contains(&provider)
                    && self.aggregate_using_member(&entry, name)?.is_some()
                {
                    providers.push(provider);
                }
            }

            if !providers.is_empty() {
                return Ok(if providers.len() > 1 {
                    providers
                } else {
                    Vec::new()
                });
            }

            current = self.scope(sid).parent;
        }

        Ok(Vec::new())
    }

    /// Adds to `found` the procedures a `using` of an aggregate reaches under `name`, which
    /// join the overloads of outer scopes as the aggregate's own scope does. Returns the final
    /// answer when the lookup ends here.
    fn merge_using_member(
        &mut self,
        found: &mut Few<EntityId>,
        entry: &UsingEntry,
        name: Sym,
    ) -> Result<Option<Found>> {
        if !found.is_empty() {
            return Ok(None);
        }

        let Some((target, member)) = self.aggregate_using_member(entry, name)? else {
            return Ok(None);
        };
        let Some(procedures) = self.using_member_procedures(&target, member)? else {
            return Ok(Some(Found::Using(target, member)));
        };

        Ok(self
            .collect(found, procedures)
            .then(|| Found::Entities(std::mem::take(found))))
    }

    /// Merge `ids` into `found`; returns true when the lookup must stop
    /// (a non-procedure binding shadows everything outside it).
    /// The procedures a struct declares as `member`, when that is what the `using` entry
    /// `target` reaches under the name.
    fn using_member_procedures(
        &mut self,
        target: &UsingEntry,
        member: Sym,
    ) -> Result<Option<Few<EntityId>>> {
        let (UsingEntry::Place {
            ty, ..
        }
        | UsingEntry::Type(ty)) = target
        else {
            return Ok(None);
        };
        let ty = self.ty.types.pointee(*ty).unwrap_or(*ty);
        let Some(ids) = self.struct_constant(ty, member)? else {
            return Ok(None);
        };

        if ids.iter().all(|&e| self.entity_is_overloadable(e)) {
            Ok(Some(ids.into_iter().collect()))
        } else {
            Ok(None)
        }
    }

    pub(super) fn collect(&mut self, found: &mut Few<EntityId>, ids: Few<EntityId>) -> bool {
        let overloadable = ids.iter().all(|&e| self.overloadable_or_alias(e));

        if found.is_empty() {
            *found = ids;
            return !overloadable;
        }

        if overloadable {
            for id in ids {
                if !found.contains(&id) {
                    found.push(id);
                }
            }
        }

        false
    }
}
