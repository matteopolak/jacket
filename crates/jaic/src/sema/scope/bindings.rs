//! Creating scopes and binding entities into them.
use super::expand::may_overload;
use super::model::{
    Entity, EntityId, EntityKind, EntityState, ImportEntry, Pending, PendingState, Resolved, Scope,
    ScopeId, ScopeKind, UsingEntry,
};
use crate::diagnostics::Code;
use crate::sema::Diagnostics;
use crate::sema::calls::LARGE_OVERLOAD_SET;
use crate::sema::frames::NameMark;
use crate::sema::namespaces::Expanding;
use crate::sema::{
    Arc, Compiler, Diagnostic, FileId, HashMap, ModuleId, Result, Span, Sym, Value, ast,
};
use crate::types::TypeId;

/// A place in the source as an [`Entity::order`](super::model::Entity::order), which is four bytes
/// to keep every entity small.
fn source_order(place: u64) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// The order of what no statement being declared places: after every statement of the scope,
/// in the order it was made.
fn late_order(place: u64) -> u32 {
    LATE | source_order(place) & !LATE
}

const LATE: u32 = 1 << 31;

/// What [`Compiler::hide_names_after`] took out of a scope.
pub(in crate::sema) struct HiddenNames {
    names: Vec<(Sym, EntityId)>,
    usings: Vec<UsingEntry>,
}

impl Compiler {
    /// Adds an empty scope inside `parent` and returns its id. A procedure scope is one level deeper than its parent's `proc_depth`.
    pub fn new_scope(
        &mut self,
        kind: ScopeKind,
        parent: Option<ScopeId>,
        module: ModuleId,
        file: Option<FileId>,
    ) -> ScopeId {
        let proc_depth = parent.map_or(0, |p| self.ns.scopes[p.0 as usize].proc_depth)
            + u32::from(kind == ScopeKind::Proc);

        self.ns
            .scopes
            .push(Scope::new(kind, parent, module, file, proc_depth));
        let id = ScopeId(self.ns.scopes.len() as u32 - 1);

        if matches!(kind, ScopeKind::Module | ScopeKind::File) {
            self.ns.unsettled.insert(id);
        }

        if kind == ScopeKind::File
            && let Some(file) = file
        {
            self.ns.file_scopes.entry(file).or_insert(id);
        }

        id
    }

    /// Queue a top-level item of `scope` for expansion.
    pub fn push_pending(&mut self, scope: ScopeId, mut item: Pending) {
        // Just after the entities declared so far, or where the item being expanded sits.
        item.order = Expanding::order_in(self.ns.expanding, scope)
            .unwrap_or_else(|| late_order(2 * self.ns.entities.len() as u64 + 1));
        item.code_insert_depth = self.code_insert_depth;
        self.scope_mut(scope).pending.push(item);
        self.namespace_changed(scope);
        self.unsettle(scope);
    }

    /// Queue an unnamed (or `using`) import of `scope` for loading.
    pub fn push_import(&mut self, scope: ScopeId, entry: ImportEntry) {
        self.scope_mut(scope).imports.push(entry);
        self.namespace_changed(scope);
        self.unsettle(scope);
    }

    /// Add a `using` entry to `scope`.
    pub(in crate::sema) fn push_using(&mut self, scope: ScopeId, entry: UsingEntry) {
        self.scope_mut(scope).usings.push(entry);
        self.namespace_changed(scope);
    }

    /// Bind `name` in `scope` to `id` as well.
    pub(in crate::sema) fn bind_name(&mut self, scope: ScopeId, name: Sym, id: EntityId) {
        self.note_anonymous_enum_variable(scope, id);

        let ids = self
            .scope_mut(scope)
            .names_all_mut()
            .entry(name)
            .or_default();

        ids.push(id);

        // A name keeps its declarations in source order, though a conditional's are made when
        // it is expanded, after those written below it.
        if let [.., before, last] = **ids
            && self.declaration_key(last) < self.declaration_key(before)
        {
            let mut sorted = self.scope_all_names(scope)[&name].to_vec();

            sorted.sort_by_key(|&id| self.declaration_key(id));
            self.scope_mut(scope)
                .names_all_mut()
                .insert(name, crate::few::Few::from(sorted));
        }

        self.note_namespace_change(scope, Some(name));
    }

    /// Takes entity `id` out of the names of `scope`: the name no longer finds it. The entity
    /// stays in the table, so what pointed at it by number still reads.
    pub(crate) fn unbind_name(&mut self, scope: ScopeId, name: Sym, id: EntityId) {
        let names = self.scope_mut(scope).names_all_mut();

        if let Some(ids) = names.get(&name) {
            let kept: Vec<EntityId> = ids.iter().copied().filter(|&e| e != id).collect();

            if kept.is_empty() {
                names.remove(&name);
            } else {
                names.insert(name, crate::few::Few::from(kept));
            }
        }

        self.namespace_changed(scope);
    }

    /// How much `scope` has declared so far.
    pub(in crate::sema) fn name_mark(&self, scope: ScopeId) -> NameMark {
        NameMark {
            entities: self.ns.entities.len(),
            usings: self.scope(scope).usings.len(),
        }
    }

    /// Take out of `scope` the variables and `using`s declared since `mark`, to be put back
    /// with [`Self::restore_names`]. Constants are visible throughout their block.
    pub(in crate::sema) fn hide_names_after(
        &mut self,
        scope: ScopeId,
        mark: NameMark,
    ) -> HiddenNames {
        let names: Vec<(Sym, EntityId)> = self
            .scope_all_names(scope)
            .iter()
            .flat_map(|(&name, ids)| ids.iter().map(move |&id| (name, id)))
            .filter(|&(_, id)| {
                id.0 as usize >= mark.entities
                    && matches!(self.entity(id).kind, EntityKind::Local { .. })
            })
            .collect();

        for &(name, id) in &names {
            self.unbind_name(scope, name, id);
        }

        let usings = &mut self.scope_mut(scope).usings;
        let usings = usings.split_off(mark.usings.min(usings.len()));

        HiddenNames {
            names,
            usings,
        }
    }

    pub(in crate::sema) fn restore_names(&mut self, scope: ScopeId, hidden: HiddenNames) {
        for (name, id) in hidden.names {
            self.bind_name(scope, name, id);
        }

        self.scope_mut(scope).usings.extend(hidden.usings);
        self.namespace_changed(scope);
    }

    /// Something a name lookup through `scope` can see changed (a name, an import, a `using`,
    /// an expanded item). Bodies' own scopes are remade by every attempt to lower them, so
    /// only the others count: see `lower_epoch`. So are the parameter scopes of a struct
    /// instance: every use of `Box(int)` makes one and binds its parameters there before it
    /// finds the instance (or makes it), so no lookup made before could have passed through
    /// it. Counting those would make each failed body that names an instance wake the others
    /// that wait, and each of them wake it in turn, without end.
    pub(crate) fn namespace_changed(&mut self, scope: ScopeId) {
        self.note_namespace_change(scope, None);
    }

    /// `namespace_changed`, for a change that is `name` being declared in `scope`: a body that
    /// failed for want of that name is the one to try again (`Waiters`).
    fn note_namespace_change(&mut self, scope: ScopeId, name: Option<Sym>) {
        if self.count_namespace_change(scope) && self.pr.waiting_depth > 0 {
            self.pr.declared_log.push((name, scope));
        }
    }

    /// The finished prefix of the pending items of `scope` grew. A lookup answered from a cache
    /// must be made again, but no waiting body is woken: what the items declared was logged when
    /// they declared it.
    pub(crate) fn pending_caught_up(&mut self, scope: ScopeId) {
        self.count_namespace_change(scope);
    }

    /// Count a change lookups through `scope` can see, unless `scope` is one only its own body
    /// or struct instance reads. Returns whether it counted.
    fn count_namespace_change(&mut self, scope: ScopeId) -> bool {
        if matches!(
            self.scope(scope).kind,
            ScopeKind::Proc | ScopeKind::Block | ScopeKind::Macro | ScopeKind::StructParams
        ) {
            return false;
        }

        self.epochs.namespace_generation += 1;

        if matches!(
            self.scope(scope).kind,
            ScopeKind::Module | ScopeKind::File | ScopeKind::Root
        ) {
            self.epochs.declaration_generation += 1;
        }

        true
    }

    fn unsettle(&mut self, scope: ScopeId) {
        if matches!(self.scope(scope).kind, ScopeKind::Module | ScopeKind::File) {
            self.ns.unsettled.insert(scope);
        }
    }

    /// Has `expand_all` nothing left to do in `scope`: every item expanded, every import
    /// loaded, being loaded by a caller further up, or waiting for a use?
    pub(in crate::sema) fn settled(&self, scope: ScopeId) -> bool {
        let s = self.scope(scope);

        s.pending[s.pending_done..]
            .iter()
            .all(|p| p.state == PendingState::Done)
            && s.imports
                .iter()
                .all(|i| i.module.is_some() || i.loading || i.deferred.is_some())
    }

    /// The scope that `new_scope` makes next.
    pub(in crate::sema) fn next_scope(&self) -> ScopeId {
        ScopeId(self.ns.scopes.len() as u32)
    }

    /// Returns the scope `id`.
    pub fn scope(&self, id: ScopeId) -> &Scope {
        &self.ns.scopes[id.0 as usize]
    }

    /// Returns the scope `id` for change.
    pub fn scope_mut(&mut self, id: ScopeId) -> &mut Scope {
        &mut self.ns.scopes[id.0 as usize]
    }

    /// The place the statement being declared has among the declarations of `scope`.
    pub(crate) fn statement_place(&self, scope: ScopeId) -> Option<u32> {
        Expanding::order_in(self.ns.expanding, scope)
    }

    /// The entities bound to `name` in `scope` itself, in declaration order.
    pub fn scope_names(&self, scope: ScopeId, name: Sym) -> Option<&crate::few::Few<EntityId>> {
        self.scope(scope).names_get(name)
    }

    /// The entities bound to `name` in `scope` itself, to be changed.
    pub(crate) fn scope_names_mut(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Option<&mut crate::few::Few<EntityId>> {
        self.scope_mut(scope).names_get_mut(name)
    }

    /// Every name bound in `scope` itself. For code that lists a scope (suggestions, hints,
    /// `code_export`, the language server).
    pub fn scope_all_names(&self, scope: ScopeId) -> &HashMap<Sym, crate::few::Few<EntityId>> {
        self.scope(scope).names_all()
    }

    /// The declaration namespace, excluding synthetic Code lookup wrappers.
    pub(in crate::sema) fn binding_scope(&self, mut scope: ScopeId) -> ScopeId {
        while let Some(target) = self.scope(scope).inserted_into {
            scope = target;
        }

        scope
    }

    /// Returns the entity `id`.
    pub fn entity(&self, id: EntityId) -> &Entity {
        &self.ns.entities[id.0 as usize]
    }

    /// Returns the entity `id` for change.
    pub fn entity_mut(&mut self, id: EntityId) -> &mut Entity {
        &mut self.ns.entities[id.0 as usize]
    }

    /// The place of an entity among the declarations of its scope: the order they are written in.
    pub(in crate::sema) fn declaration_key(&self, id: EntityId) -> (u32, u32, u32, EntityId) {
        let e = &self.ns.entities[id.0 as usize];

        (e.order, e.span.file.0, e.span.start, id)
    }

    /// Every binding of `scope` as `(entity, name)`, in declaration order.
    ///
    /// The name map iterates in symbol-number order, and those numbers depend on which parse
    /// thread met a spelling first, so anything a user can see (diagnostics, suggestions,
    /// completion and type-table order) takes its order from here instead.
    pub fn declared(&self, scope: ScopeId) -> Vec<(EntityId, Sym)> {
        let mut out: Vec<(EntityId, Sym)> = self
            .scope_all_names(scope)
            .iter()
            .flat_map(|(&name, ids)| ids.iter().map(move |&id| (id, name)))
            .collect();

        out.sort_unstable_by_key(|&(id, _)| self.declaration_key(id));
        out
    }

    /// Declares `name` in `scope` as a new, unresolved entity and returns its id. Tells the editor, when one is attached, where the name is written.
    pub fn add_entity(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        kind: EntityKind,
        exported: bool,
    ) -> EntityId {
        let id = self.new_entity(scope, name, span, kind, exported);

        if self.ed.is_live() {
            self.ide_note_entity(id);
        }

        id
    }

    /// [`Self::add_entity`] without the editor's record of the declaration, for a caller that knows
    /// where the name is written (or that it is not).
    pub(in crate::sema) fn new_entity(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        kind: EntityKind,
        exported: bool,
    ) -> EntityId {
        let placeholder = matches!(
            &kind,
            EntityKind::Decl { .. } | EntityKind::Import(_) | EntityKind::Const { .. }
        )
        .then(|| self.generated_placeholder(scope, name, span))
        .flatten();
        let id = EntityId(self.ns.entities.len() as u32);

        self.ns.entities.push(Entity {
            name,
            span,
            scope,
            home: scope,
            exported,
            kind,
            state: EntityState::Unresolved,
            file_private: false,
            untyped_const: false,
            own_type: false,
            complement: false,
            written: None,
            baked_argument: false,
            order: Expanding::order_in(self.ns.expanding, scope)
                .unwrap_or_else(|| late_order(2 * u64::from(id.0) + 2)),
            used: std::sync::atomic::AtomicBool::new(false),
        });
        self.bind_name(scope, name, id);

        if let Some(placeholder) = placeholder {
            self.diag
                .dependencies
                .bindings
                .entry(placeholder)
                .or_default()
                .push(id);
        }

        id
    }

    /// A scoped source definition fulfills the visible explicit placeholder,
    /// including when a file Code scope sees its module's declaration. Keep
    /// the entity identity so other files/importers observe that same binding.
    fn generated_placeholder(&self, scope: ScopeId, name: Sym, span: Span) -> Option<EntityId> {
        // Without a placeholder anywhere there is nothing to find, however many entities share
        // the name.
        if !self.ns.placeholders_declared {
            return None;
        }

        if let Some(placeholder) = self.scope_names(scope, name).and_then(|entities| {
            entities
                .iter()
                .copied()
                .find(|&entity| matches!(self.entity(entity).kind, EntityKind::Placeholder))
        }) {
            return Some(placeholder);
        }

        if self.diag.dependencies.source_scopes.get(&span.file) != Some(&scope) {
            return None;
        }

        let module = self.scope(scope).module;
        let mut current = Some(scope);

        while let Some(scope) = current {
            let info = self.scope(scope);

            if info.module != module {
                break;
            }

            if let Some(entities) = self.scope_names(scope, name) {
                if let Some(placeholder) = entities
                    .iter()
                    .copied()
                    .find(|&entity| matches!(self.entity(entity).kind, EntityKind::Placeholder))
                {
                    return Some(placeholder);
                }

                return self.diag.dependencies.bindings.iter().find_map(
                    |(&placeholder, definitions)| {
                        let declaration = self.entity(placeholder);

                        (declaration.name == name
                            && self.scope(declaration.scope).module == module
                            && entities.iter().all(|entity| definitions.contains(entity)))
                        .then_some(placeholder)
                    },
                );
            }

            current = info.parent;
        }

        None
    }

    /// A declaration may not reuse a name declared in the same scope, except for procedures,
    /// which form an overload set (identical signatures are caught when the set is used).
    pub(in crate::sema) fn check_redeclared(
        &self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        decl: Option<&Arc<ast::Decl>>,
    ) -> Result<()> {
        if name.as_str() == "_" {
            return Ok(());
        }

        let own: &[EntityId] = self.scope_names(scope, name).map_or(&[], |ids| &ids[..]);
        let definitions = self
            .generated_placeholder(scope, name, span)
            .and_then(|placeholder| self.diag.dependencies.bindings.get(&placeholder));
        let joined;
        let ids: &[EntityId] = match definitions {
            Some(definitions) => {
                joined = [own, definitions].concat();
                &joined
            }
            None => own,
        };

        // A new procedure is refused only by an entity that is not one (or an import). Each
        // declaration of a name asks again, so the entities an earlier ask found harmless, which
        // are the start of the list as long as it only grew behind them, are not looked at again.
        let overloading = ids.len() >= LARGE_OVERLOAD_SET
            && decl.is_some_and(|new| may_overload(new))
            && definitions.is_none()
            && self.diag.dependencies.bindings.is_empty();
        let seen = if overloading {
            self.caches
                .redeclared
                .borrow()
                .get(&(scope, name))
                .copied()
                .filter(|&(count, last)| count <= ids.len() && ids[count - 1] == last)
                .map_or(0, |(count, _)| count)
        } else {
            0
        };

        // A placeholder permits its definition, not additional definitions after it.
        // Real declarations retain the ordinary duplicate/overload rules.
        for id in self.diag.bound_entities(&ids[seen..]) {
            crate::stats::REDECLARATION_ENTRIES.bump();

            match (&self.entity(id).kind, decl) {
                (
                    EntityKind::Decl {
                        decl: old, ..
                    },
                    Some(new),
                ) if Arc::ptr_eq(old, new) || (may_overload(old) && may_overload(new)) => {
                    continue;
                }
                (
                    EntityKind::Decl {
                        ..
                    }
                    | EntityKind::Import(_),
                    _,
                ) => {}
                _ => continue,
            }

            // The one written later is the repeat, whichever was entered first (a declaration
            // in a `#if` is entered after those written below it).
            let earlier = self.entity(id).span;
            let (again, first) = if earlier.file == span.file && earlier.start > span.start {
                (earlier, span)
            } else {
                (span, earlier)
            };

            return Err(Box::new(already_declared(name, again, first)));
        }

        if overloading && let Some(&last) = ids.last() {
            self.caches
                .redeclared
                .borrow_mut()
                .insert((scope, name), (ids.len(), last));
        }

        Ok(())
    }

    /// Declare a constant whose value is already known.
    pub fn add_const(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        value: Value,
        ty: TypeId,
    ) -> EntityId {
        let id = self.new_const(scope, name, span, value, ty);

        if self.ed.is_live() {
            self.ide_note_entity(id);
        }

        id
    }

    /// [`Self::add_const`] without the editor's record of the declaration: a constant the
    /// source does not declare at `span`.
    pub(in crate::sema) fn new_const(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        value: Value,
        ty: TypeId,
    ) -> EntityId {
        let id = self.new_entity(
            scope,
            name,
            span,
            EntityKind::Const {
                value: value.clone(),
                ty,
            },
            true,
        );

        self.entity_mut(id).state = EntityState::Done(Resolved::Const {
            value,
            ty,
        });
        id
    }
}

/// The error at `again`, a declaration of `name`, which `first` declares.
pub(crate) fn already_declared(name: Sym, again: Span, first: Span) -> Diagnostic {
    Diagnostic::new(
        Code::AlreadyDeclaredScope,
        again,
        format!("`{name}` is already declared in this scope"),
    )
    .with_label("declared again here")
    .with_note(first, format!("`{name}` is first declared here"))
}

impl Diagnostics {
    pub(in crate::sema) fn bound_entities(
        &self,
        entities: &[EntityId],
    ) -> crate::few::Few<EntityId> {
        // Nothing is bound to a definition in most programs, so each name stands for itself.
        if self.dependencies.bindings.is_empty() {
            return entities.iter().copied().collect();
        }

        let mut result = crate::few::Few::new();

        for &entity in entities {
            for &definition in self
                .dependencies
                .bindings
                .get(&entity)
                .map_or(std::slice::from_ref(&entity), Vec::as_slice)
            {
                if !result.contains(&definition) {
                    result.push(definition);
                }
            }
        }

        result
    }
}
