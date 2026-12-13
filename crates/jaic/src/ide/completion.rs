//! Names visible at a position, and the members of a receiver.
use super::facts::{IdeKind, IdeName, IdeReceiver, IdeRef, IdeWhat};
use crate::ast;
use crate::fxhash::HashSet;
use crate::intern::Sym;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Found, Resolved, ScopeId, ScopeKind};
use crate::sema::structs::MemberAlias;
use crate::sema::{Compiler, ModuleId, scope, value};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;
use crate::types::{ArrayKind, StructId, TypeKind};

/// Which names a lookup from a scope reaches, and whether they carry `IdeName::near`.
#[derive(Clone, Copy)]
struct Reach {
    /// Locals numbered `horizon` or above are left out: the checker had not declared them.
    horizon: u32,
    ranked: bool,
}

impl Reach {
    fn all() -> Self {
        Self {
            horizon: u32::MAX,
            ranked: false,
        }
    }
}

/// `IdeName::near` of a procedure's parameters: after every block, before file names.
const NEAR_PARAMETERS: u16 = 1000;
/// `IdeName::near` of the names of a file, module or type scope.
const NEAR_FILE: u16 = 2000;
/// `IdeName::near` of names an import brings in.
const NEAR_IMPORTED: u16 = 3000;

impl Compiler {
    /// Names visible at `offset` of `file` from `scope`: locals declared before the offset,
    /// enclosing declarations, imported modules' exports, Preload.
    pub fn ide_visible(&mut self, scope: ScopeId, file: FileId, offset: u32) -> Vec<IdeName> {
        self.ide_visible_matching(scope, file, offset, &|_| true, usize::MAX)
    }

    /// The first `cap` of [`Compiler::ide_visible`] whose names `keep` accepts. Only those are
    /// described: a file with thousands of declarations has thousands of names in scope.
    pub fn ide_visible_matching(
        &mut self,
        scope: ScopeId,
        file: FileId,
        offset: u32,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
    ) -> Vec<IdeName> {
        self.ide_visible_from(scope, file, offset, Reach::all(), keep, cap)
    }

    /// [`Compiler::ide_visible_matching`] without the locals numbered `horizon` or above: those
    /// the checker had not declared yet.
    fn ide_visible_from(
        &mut self,
        scope: ScopeId,
        file: FileId,
        offset: u32,
        reach: Reach,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
    ) -> Vec<IdeName> {
        let mut out: Vec<IdeName> = Vec::new();
        let mut seen: HashSet<Sym> = HashSet::default();
        let depth = self.scope(scope).proc_depth;
        let mut modules = Vec::new();
        let mut current = Some(scope);
        let (horizon, ranked) = (reach.horizon, reach.ranked);
        let mut blocks = 0u16;

        while let Some(sid) = current {
            // How near this scope is, when names are ranked by it: blocks by their distance
            // from the start, then the procedure's parameters, then file and module names.
            let near = match (ranked, self.scope(sid).kind) {
                (false, _) => 0,
                (true, ScopeKind::Proc) => NEAR_PARAMETERS,
                (true, ScopeKind::Block | ScopeKind::Macro) => {
                    blocks += 1;
                    blocks
                }
                (true, _) => NEAR_FILE,
            };
            let _ = self.expand_pending(sid);
            let mut names: Vec<(Sym, EntityId)> = self
                .scope(sid)
                .names
                .iter()
                .filter(|(n, _)| keep(n.as_str()))
                .filter_map(|(n, ids)| Some((*n, self.ide_pick(ids.iter().copied())?)))
                .collect();

            names.sort_by_key(|(n, _)| n.as_str());

            for (name, id) in names {
                let e = self.entity(id);

                if let EntityKind::Local {
                    depth: d, ..
                } = e.kind
                {
                    // Locals of enclosing procedures are out of reach; later ones not declared yet.
                    if d != depth
                        || id.0 >= horizon
                        || (e.span.file == file && e.span.start > offset)
                    {
                        continue;
                    }
                }

                if seen.contains(&name) {
                    continue;
                }

                if let Some(mut n) = self.ide_entity_name(id) {
                    seen.insert(name);
                    n.near = near;
                    out.push(n);

                    if out.len() == cap {
                        return out;
                    }
                }
            }

            let imports = self.scope(sid).imports.len();

            for i in 0..imports {
                if let Ok(Some(m)) = self.import_module(sid, i) {
                    modules.push((m, Some(self.scope(sid).imports[i].filter.clone())));
                }
            }

            for entry in self.scope(sid).usings.clone() {
                match entry {
                    scope::UsingEntry::Module(m, filter) => {
                        modules.push((m, filter.as_deref().cloned()));
                    }
                    scope::UsingEntry::Place {
                        ty, ..
                    } => {
                        let names = self.ide_members(IdeReceiver::Value(ty));

                        if Self::ide_add(&mut out, &mut seen, names, keep, cap, near) {
                            return out;
                        }
                    }
                    scope::UsingEntry::Type(ty) => {
                        let names = self.ide_members(IdeReceiver::Type(ty));

                        if Self::ide_add(&mut out, &mut seen, names, keep, cap, near) {
                            return out;
                        }
                    }
                    scope::UsingEntry::Filtered(..) => {
                        let names = self.ide_using_members(&entry);

                        if Self::ide_add(&mut out, &mut seen, names, keep, cap, near) {
                            return out;
                        }
                    }
                }
            }

            if self.scope(sid).kind == ScopeKind::Module {
                modules.extend(
                    [self.ns.preload, self.ns.runtime_support]
                        .into_iter()
                        .flatten()
                        .map(|m| (m, None)),
                );
            }

            current = self.scope(sid).parent;
        }

        while let Some((m, filter)) = modules.pop() {
            let mut names = self.ide_module_exports(m, &mut HashSet::default());

            if let Some(filter) = filter {
                Self::ide_filter_names(&mut names, &filter);
            }

            let near = if ranked {
                NEAR_IMPORTED
            } else {
                0
            };

            if Self::ide_add(&mut out, &mut seen, names, keep, cap, near) {
                break;
            }
        }

        out
    }

    /// Adds the names of `names` not seen yet that `keep` accepts, up to `cap` in all: whether
    /// `cap` was reached.
    fn ide_add(
        out: &mut Vec<IdeName>,
        seen: &mut HashSet<Sym>,
        names: Vec<IdeName>,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
        near: u16,
    ) -> bool {
        for mut n in names {
            if out.len() == cap {
                return true;
            }

            if keep(&n.name) && seen.insert(Sym::intern(&n.name)) {
                n.near = near;
                out.push(n);
            }
        }

        out.len() == cap
    }

    /// Exported names, applying each edge filter before merging transitive names.
    /// Only the active path is guarded: another filtered path to the same module
    /// may expose additional names and must still be traversed.
    fn ide_module_exports(
        &mut self,
        m: ModuleId,
        visiting: &mut HashSet<ModuleId>,
    ) -> Vec<IdeName> {
        self.ide_module_names(m, visiting, false)
    }

    fn ide_module_names(
        &mut self,
        m: ModuleId,
        visiting: &mut HashSet<ModuleId>,
        qualified: bool,
    ) -> Vec<IdeName> {
        if !visiting.insert(m) {
            return Vec::new();
        }

        let scope = self.ns.modules[m.0 as usize].scope;
        let _ = self.expand_pending(scope);
        let mut ids: Vec<EntityId> = self
            .scope(scope)
            .names
            .values()
            .filter_map(|ids| {
                self.ide_pick(
                    ids.iter()
                        .copied()
                        .filter(|&e| self.entity(e).exported || qualified),
                )
            })
            .collect();

        ids.sort_by_key(|&e| self.entity(e).name.as_str());
        let mut names = Vec::new();

        for id in ids {
            let entity = self.entity(id);

            if entity.file_private {
                continue;
            }

            // Export aliases and explicit type signatures with their resolved kind, so
            // opening a consumer cannot change a procedure type from a constant to a type.
            // The ordinary declaration resolver preserves visibility and lazy procedure bodies.
            if matches!(entity.state, EntityState::Unresolved)
                && let EntityKind::Decl {
                    decl, ..
                } = &entity.kind
                && decl.kind == ast::DeclKind::Const
                && matches!(
                    decl.value.get().map(|v| &v.kind),
                    Some(
                        ast::ExprKind::Ident(_)
                            | ast::ExprKind::Member(..)
                            | ast::ExprKind::TypeDirective { .. }
                            | ast::ExprKind::ProcType(_)
                            | ast::ExprKind::ArrayType { .. }
                    )
                )
            {
                let _ = self.resolve_entity(id);
            }

            if let Some(name) = self.ide_entity_name(id) {
                names.push(name);
            }
        }

        let imports = if qualified {
            &self.ns.modules[m.0 as usize].member_using_imports
        } else {
            &self.ns.modules[m.0 as usize].exported_using_imports
        }
        .clone();

        for index in imports {
            if let Ok(Some(inner)) = self.import_module(scope, index) {
                let mut inherited = self.ide_module_exports(inner, visiting);

                Self::ide_filter_names(&mut inherited, &self.scope(scope).imports[index].filter);
                names.extend(inherited);
            }
        }

        for used in self.ns.modules[m.0 as usize].using_modules.clone() {
            if !qualified && !used.exported {
                continue;
            }

            let mut inherited = self.ide_module_exports(used.module, visiting);

            if let Some(filter) = &used.filter {
                Self::ide_filter_names(&mut inherited, filter);
            }

            names.extend(inherited);
        }

        let usings = if qualified {
            self.scope(scope).usings.clone()
        } else {
            self.ns.modules[m.0 as usize].exported_usings.clone()
        };

        for entry in usings {
            names.extend(self.ide_using_members_inner(&entry, visiting));
        }

        visiting.remove(&m);
        let mut seen = HashSet::default();

        names.retain(|n| seen.insert(n.name.clone()));
        names
    }

    fn ide_filter_names(names: &mut Vec<IdeName>, filter: &ast::UsingFilter) {
        match filter {
            ast::UsingFilter::Map(pairs) => {
                *names = pairs
                    .iter()
                    .filter_map(|(new, old)| {
                        let mut n = names.iter().find(|n| n.name == old.name.as_str())?.clone();

                        n.name = new.name.to_string();
                        Some(n)
                    })
                    .collect();
            }
            filter => names.retain(|n| !scope::filter_hides(filter, Sym::intern(&n.name))),
        }
    }

    fn ide_using_members(&mut self, entry: &scope::UsingEntry) -> Vec<IdeName> {
        self.ide_using_members_inner(entry, &mut HashSet::default())
    }

    pub(super) fn ide_filter_targets(
        &self,
        file: FileId,
        offset: u32,
    ) -> Option<(Span, Vec<EntityId>)> {
        self.ed
            .facts()?
            .filter_targets
            .iter()
            .filter(|(span, _)| span.file == file && span.start <= offset && offset <= span.end)
            .min_by_key(|(span, _)| span.end - span.start)
            .map(|(&span, ids)| (span, ids.clone()))
    }

    /// Static filters contain selector names, not ordinary expressions. Record an
    /// existing visible target without turning nonexistent selectors into errors
    /// (the language permits them) or inventing source declarations for builtins.
    pub(crate) fn ide_note_filter_names(
        &mut self,
        entry: &scope::UsingEntry,
        filter: &ast::UsingFilter,
    ) {
        if !self.ed.is_live() {
            return;
        }

        let (ast::UsingFilter::Only(names) | ast::UsingFilter::Except(names)) = filter else {
            return;
        };

        for &name in names {
            if self.ide_wants(name.span.file) {
                self.ide_note_filter_target(entry, name, &mut HashSet::default());
            }
        }
    }

    fn ide_note_filter_target(
        &mut self,
        entry: &scope::UsingEntry,
        name: ast::Ident,
        visiting: &mut HashSet<(ModuleId, Sym)>,
    ) {
        match entry {
            scope::UsingEntry::Module(module, filter) => {
                let target = match filter.as_deref() {
                    Some(filter) => crate::sema::using::filter_target(filter, name.name),
                    None => Some(name.name),
                };
                let Some(target) = target else {
                    return;
                };

                if !visiting.insert((*module, target)) {
                    return;
                }

                match self.module_member_lookup(*module, target) {
                    Ok(Found::Entities(ids)) if !ids.is_empty() => {
                        if let Some(ide) = self.ed.facts_mut() {
                            if ids.len() > 1 {
                                ide.filter_targets.insert(name.span, ids.into_vec());
                            } else {
                                ide.push_ref(IdeRef {
                                    span: name.span,
                                    what: IdeWhat::Entity(ids[0]),
                                    ty: TypeId::COMPILE_TIME,
                                    decl: false,
                                    alias: None,
                                });
                            }
                        }
                    }
                    Ok(Found::Using(entry, target)) => self.ide_note_filter_target(
                        &entry,
                        ast::Ident {
                            name: target,
                            span: name.span,
                        },
                        visiting,
                    ),
                    _ => {}
                }
            }
            scope::UsingEntry::Filtered(base, filter) => {
                if let Some(target) = crate::sema::using::filter_target(filter, name.name) {
                    self.ide_note_filter_target(
                        base,
                        ast::Ident {
                            name: target,
                            span: name.span,
                        },
                        visiting,
                    );
                }
            }
            scope::UsingEntry::Type(ty)
            | scope::UsingEntry::Place {
                ty, ..
            } => {
                if let (Some(decl), Some(ty)) = (
                    self.ide_member_decl(*ty, name.name),
                    self.ide_field_type(*ty, name.name),
                ) {
                    self.ide_note_named_field(name.span, name.name, decl, ty);
                }
            }
        }
    }

    fn ide_using_members_inner(
        &mut self,
        entry: &scope::UsingEntry,
        visiting: &mut HashSet<ModuleId>,
    ) -> Vec<IdeName> {
        match entry {
            scope::UsingEntry::Place {
                ty, ..
            } => self.ide_members(IdeReceiver::Value(*ty)),
            scope::UsingEntry::Type(ty) => self.ide_members(IdeReceiver::Type(*ty)),
            scope::UsingEntry::Module(m, filter) => {
                let mut names = self.ide_module_exports(*m, visiting);

                if let Some(filter) = filter {
                    Self::ide_filter_names(&mut names, filter);
                }

                names
            }
            scope::UsingEntry::Filtered(base, filter) => {
                let mut names = self.ide_using_members_inner(base, visiting);

                Self::ide_filter_names(&mut names, filter);
                names
            }
        }
    }

    /// What `names[0].names[1]...` is, looked up from `scope`.
    pub fn ide_receiver(&mut self, scope: ScopeId, names: &[Sym]) -> Option<IdeReceiver> {
        self.ide_receiver_at(scope, None, names)
    }

    /// [`Compiler::ide_receiver`] as seen from `at` (file, offset): a local declared further down
    /// its block does not hide the name it shadows until then.
    pub fn ide_receiver_at(
        &mut self,
        scope: ScopeId,
        at: Option<(FileId, u32)>,
        names: &[Sym],
    ) -> Option<IdeReceiver> {
        self.ide_receiver_viewed(scope, at, names, true)
    }

    /// [`Compiler::ide_receiver_at`] with the type the instance in `scope` holds, where the
    /// other sees a constrained parameter through its constraint (`$T/interface I`): the
    /// members the body uses beyond what `I` declares are the instance's.
    pub fn ide_instance_receiver_at(
        &mut self,
        scope: ScopeId,
        at: Option<(FileId, u32)>,
        names: &[Sym],
    ) -> Option<IdeReceiver> {
        self.ide_receiver_viewed(scope, at, names, false)
    }

    fn ide_receiver_viewed(
        &mut self,
        scope: ScopeId,
        at: Option<(FileId, u32)>,
        names: &[Sym],
        constrained: bool,
    ) -> Option<IdeReceiver> {
        let (first, rest) = names.split_first()?;
        let mut from = scope;

        if let Some((file, offset)) = at {
            while self.scope(from).names.get(first).is_some_and(|ids| {
                !ids.is_empty()
                    && ids.iter().all(|&e| {
                        let e = self.entity(e);

                        matches!(e.kind, EntityKind::Local { .. })
                            && e.span.file == file
                            && e.span.start > offset
                    })
            }) && let Some(parent) = self.scope(from).parent
            {
                from = parent;
            }
        }

        // In a struct's body a field is named by itself: `ship.model = "x";`.
        let body = matches!(
            self.scope(from).kind,
            ScopeKind::File | ScopeKind::Struct(_)
        )
        .then(|| self.ide_body_field_type(from, at, *first))
        .flatten();
        let mut recv = match body {
            Some(ty) => IdeReceiver::Value(ty),
            None => match self.lookup_full(from, *first).ok()? {
                Found::Entities(ids) => self.ide_entity_receiver(*ids.first()?)?,
                Found::Using(entry, member) => {
                    let ty = entry.member_type()?;
                    IdeReceiver::Value(self.ide_field_type(ty, member)?)
                }
            },
        };

        // A local of a constrained polymorphic parameter is seen as its constraint.
        if constrained
            && rest.is_empty()
            && let IdeReceiver::Value(t) = recv
            && let Some(inst) = self.ide_instance_of_scope(from)
        {
            recv = IdeReceiver::Value(self.ide_constrained_view_in(inst, t));
        }

        for name in rest {
            recv = match recv {
                IdeReceiver::Value(t) => {
                    if let Some(field) = self.ide_field_type(t, *name) {
                        IdeReceiver::Value(field)
                    } else {
                        // A constant of the struct reached through a value (`context.Alias`).
                        let id = *self
                            .struct_constant_entities(self.ide_deref(t), *name)
                            .first()?;
                        self.ide_entity_receiver(id)?
                    }
                }
                IdeReceiver::Type(t) => {
                    // A type or constant declared in the struct (`Outer.Inner`) is the receiver;
                    // else a field named through its struct, or `Enum.MEMBER.`.
                    let nested = self
                        .struct_constant_entities(self.ide_deref(t), *name)
                        .first()
                        .and_then(|&id| self.ide_entity_receiver(id));

                    match nested {
                        Some(r) => r,
                        // `Type.field.CONSTANT`: the field named through its struct.
                        None => match self.ide_declared_field_type(t, *name) {
                            Some(field) => IdeReceiver::Value(field),
                            None => IdeReceiver::Value(t),
                        },
                    }
                }
                IdeReceiver::Module(m) => match self.module_member_lookup(m, *name).ok()? {
                    Found::Entities(ids) => self.ide_entity_receiver(*ids.first()?)?,
                    Found::Using(entry, member) => {
                        IdeReceiver::Value(self.ide_field_type(entry.member_type()?, member)?)
                    }
                },
                IdeReceiver::Scope(s, _) => match self.lookup_full(s, *name).ok()? {
                    Found::Entities(ids) => self.ide_entity_receiver(*ids.first()?)?,
                    Found::Using(entry, member) => {
                        IdeReceiver::Value(self.ide_field_type(entry.member_type()?, member)?)
                    }
                },
            };
        }

        Some(recv)
    }

    /// The type of the field `name` of the struct whose body is at `scope` or `at`.
    fn ide_body_field_type(
        &mut self,
        scope: ScopeId,
        at: Option<(FileId, u32)>,
        name: Sym,
    ) -> Option<TypeId> {
        let mut current = Some(scope);

        while let Some(sid) = current {
            if let ScopeKind::Struct(t) = self.scope(sid).kind {
                return self.ide_declared_field_type(t, name);
            }

            current = self.scope(sid).parent;
        }

        // A struct body is not a scope the editor records: the innermost struct whose text
        // holds the position.
        let (file, offset) = at?;
        let inside = (0..self.ns.scopes.len())
            .filter_map(|i| match self.scope(ScopeId(i as u32)).kind {
                ScopeKind::Struct(t) => Some(t),
                _ => None,
            })
            .filter_map(|t| match self.ty.types.kind(t) {
                TypeKind::Struct(s) => Some((t, self.ty.types.struct_info(*s).span)),
                _ => None,
            })
            .filter(|(_, span)| span.file == file && span.start <= offset && offset <= span.end)
            .min_by_key(|(_, span)| span.end - span.start)?;

        self.ide_declared_field_type(inside.0, name)
    }

    /// The type of the field `name` declared by the struct `t` itself or reached through its
    /// `using` members.
    fn ide_declared_field_type(&mut self, t: TypeId, name: Sym) -> Option<TypeId> {
        let t = self.ide_deref(t);

        matches!(self.ty.types.kind(t), TypeKind::Struct(_)).then_some(())?;
        self.ide_member_type(t, name)
    }

    fn ide_entity_receiver(&mut self, id: EntityId) -> Option<IdeReceiver> {
        Some(match self.entity(id).kind.clone() {
            EntityKind::Local {
                ty, ..
            } => IdeReceiver::Value(ty),
            EntityKind::Const {
                value: value::Value::Type(t),
                ..
            } => IdeReceiver::Type(t),
            EntityKind::Const {
                value: value::Value::Scope(scope),
                ..
            } => IdeReceiver::Scope(scope, u32::MAX),
            EntityKind::Const {
                ty, ..
            } => IdeReceiver::Value(ty),
            EntityKind::Builtin(scope::Builtin::Type(t)) => IdeReceiver::Type(t),
            _ => match self.resolve_entity(id).ok()? {
                Resolved::Const {
                    value: value::Value::Type(t),
                    ..
                } => IdeReceiver::Type(t),
                Resolved::Const {
                    ty, ..
                }
                | Resolved::Global {
                    ty, ..
                } => IdeReceiver::Value(ty),
                Resolved::Module(m) => IdeReceiver::Module(m),
                _ => return None,
            },
        })
    }

    /// Strip pointers and distinct wrappers: what `.` reaches.
    pub(super) fn ide_deref(&self, mut t: TypeId) -> TypeId {
        for _ in 0..8 {
            t = match self.ty.types.kind(t) {
                TypeKind::Pointer(inner) => *inner,
                TypeKind::Distinct(d) => self.ty.types.distincts[d.0 as usize].base,
                _ => return t,
            };
        }

        t
    }

    fn ide_field_type(&mut self, t: TypeId, name: Sym) -> Option<TypeId> {
        self.ide_members(IdeReceiver::Value(t))
            .into_iter()
            .find(|n| n.name == name.as_str())
            .and_then(|_| self.ide_member_type(t, name))
    }

    fn ide_member_type(&mut self, t: TypeId, name: Sym) -> Option<TypeId> {
        let t = self.ide_deref(t);

        match self.ty.types.kind(t) {
            TypeKind::Struct(s) => {
                let s = *s;

                for f in self.ty.types.struct_info(s).fields.clone().iter() {
                    if f.name == Some(name) {
                        return Some(f.ty);
                    }

                    if f.using
                        && let Some(inner) = self.ide_member_type(f.ty, name)
                    {
                        return Some(inner);
                    }
                }

                let aliases = self.ty.member_aliases.get(&s).cloned().unwrap_or_default();

                for alias in aliases {
                    let Some(old) = alias.target_name(name) else {
                        continue;
                    };
                    let mut target = t;

                    for step in &alias.path {
                        target = self.ide_member_type(target, *step)?;
                    }

                    if let Some(found) = self.ide_member_type(target, old) {
                        return Some(found);
                    }
                }

                None
            }
            TypeKind::String
            | TypeKind::Array {
                ..
            } => match name.as_str() {
                "count" | "allocated" => Some(TypeId::S64),
                "data" => Some(match self.ty.types.kind(t).clone() {
                    TypeKind::Array {
                        elem, ..
                    } => self.ty.types.pointer(elem),
                    _ => TypeId::U8_PTR,
                }),
                _ => None,
            },
            TypeKind::Any => match name.as_str() {
                "value_pointer" => Some(TypeId::VOID_PTR),
                _ => None,
            },
            _ => None,
        }
    }

    /// The members a `using,only(..) path;` statement of the struct `t` exposes.
    fn ide_alias_members(&mut self, t: TypeId, alias: &MemberAlias) -> Vec<IdeName> {
        let mut target = t;

        for step in &alias.path {
            let Some(next) = self.ide_declared_field_type(target, *step) else {
                return Vec::new();
            };

            target = next;
        }

        let inner = self.ide_members(IdeReceiver::Value(target));

        if let ast::UsingFilter::Map(pairs) = &alias.filter {
            return pairs
                .iter()
                .filter_map(|(new, old)| {
                    let mut name = inner.iter().find(|n| n.name == old.name.as_str())?.clone();

                    name.name = new.name.to_string();
                    Some(name)
                })
                .collect();
        }

        inner
            .into_iter()
            .filter(|n| alias.target_name(Sym::intern(&n.name)).is_some())
            .collect()
    }

    fn ide_using_constants(&mut self, s: StructId, seen: &mut Vec<StructId>) -> Vec<IdeName> {
        let mut out = Vec::new();
        let fields = self.ty.types.struct_info(s).fields.clone();

        for f in fields.iter().filter(|f| f.using) {
            let ty = self.ide_deref(f.ty);
            let TypeKind::Struct(inner) = *self.ty.types.kind(ty) else {
                continue;
            };

            if seen.contains(&inner) {
                continue;
            }

            seen.push(inner);
            out.extend(self.ide_struct_constants(ty));
            out.extend(self.ide_using_constants(inner, seen));
        }

        // `using name :: Base(T).{};` stores nothing, but its type's constants are the struct's.
        for base in self.using_constant_bases(s, false) {
            let ty = self.ide_deref(base);
            let TypeKind::Struct(inner) = *self.ty.types.kind(ty) else {
                continue;
            };

            if seen.contains(&inner) {
                continue;
            }

            seen.push(inner);
            out.extend(self.ide_struct_constants(ty));
            out.extend(self.ide_using_constants(inner, seen));
        }

        out
    }

    /// The scopes of the struct `t`: a polymorphic struct has one per instance. The scopes made
    /// since the last ask are looked through, not all of them: a question about a program's
    /// struct comes with every completion, and a trial check of a member leaves scopes behind.
    /// Scopes are only ever added once the program is compiled; one that is fewer than last time
    /// starts the search again.
    pub(super) fn struct_scopes_of(&self, t: TypeId) -> Vec<ScopeId> {
        let mut index = self.caches.struct_scopes.borrow_mut();
        let len = self.ns.scopes.len();

        if len < index.0 {
            *index = (0, crate::fxhash::HashMap::default());
        }

        for i in index.0..len {
            let s = ScopeId(i as u32);

            if let ScopeKind::Struct(of) = self.scope(s).kind {
                index.1.entry(of).or_default().push(s);
            }
        }

        index.0 = len;
        index.1.get(&t).cloned().unwrap_or_default()
    }

    /// The constants, nested types and parameters declared in the struct `t`'s scope.
    fn ide_struct_constants(&self, t: TypeId) -> Vec<IdeName> {
        let scopes = self.struct_scopes_of(t);
        let mut out = Vec::new();

        for s in scopes {
            let ids: Vec<EntityId> = self
                .scope(s)
                .names
                .values()
                .filter_map(|v| v.first().copied())
                .collect();

            for id in ids {
                let constant = match &self.entity(id).kind {
                    EntityKind::Decl {
                        decl, ..
                    } => decl.kind == ast::DeclKind::Const,
                    EntityKind::Const {
                        ..
                    } => true,
                    _ => false,
                };

                if constant && let Some(n) = self.ide_entity_name(id) {
                    out.push(n);
                }
            }
        }

        out
    }

    /// Members reachable with `.` on a value or type.
    pub fn ide_members(&mut self, recv: IdeReceiver) -> Vec<IdeName> {
        let mut out = Vec::new();

        match recv {
            IdeReceiver::Module(m) => {
                return self.ide_module_names(m, &mut HashSet::default(), true);
            }
            IdeReceiver::Scope(scope, horizon) => {
                return self.ide_visible_from(
                    scope,
                    Span::NONE.file,
                    u32::MAX,
                    Reach {
                        horizon,
                        ranked: true,
                    },
                    &|_| true,
                    usize::MAX,
                );
            }
            IdeReceiver::Type(t) => {
                if let TypeKind::Enum(e) = self.ty.types.kind(t) {
                    let info = self.ty.types.enum_info(*e);
                    let strict = info.loose_of.map_or(*e, |t| match self.ty.types.kind(t) {
                        TypeKind::Enum(strict) => *strict,
                        _ => *e,
                    });

                    if info.loose_of.is_none() {
                        // `Enum.loose` is the same enum with implicit conversions.
                        out.push(field("loose", "Type"));
                    }

                    // `using Other;` in an enum body: names reachable through this enum too.
                    let borrowed: Vec<(crate::intern::Sym, i128)> = self
                        .ty
                        .enum_borrowed
                        .get(&t)
                        .into_iter()
                        .flatten()
                        .filter_map(|&(n, id)| Some((n, self.borrowed_enum_value(id)?)))
                        .collect();
                    let info = self.ty.types.enum_info(*e);

                    for (n, v) in info.members.iter().chain(borrowed.iter()) {
                        out.push(IdeName {
                            deprecated: false,
                            partial: false,
                            near: 0,
                            docs: None,
                            name: n.to_string(),
                            kind: IdeKind::EnumMember,
                            detail: format!("{} = {v}", info.name),
                            ty: Some(t),
                            decl: self
                                .ed
                                .facts()
                                .and_then(|ide| ide.enum_decls.get(&(strict, *n)).copied())
                                .unwrap_or(Span::NONE),
                            call: None,
                        });
                    }
                }

                out.extend(self.ide_struct_constants(t));

                // Constants of `using` members are reached through the type too, and a field
                // named through its struct is its type (`Type.field.CONSTANT`).
                if let TypeKind::Struct(s) = *self.ty.types.kind(t) {
                    let mut seen = vec![s];

                    out.extend(self.ide_using_constants(s, &mut seen));
                    let fields = self.ide_members(IdeReceiver::Value(t));

                    out.extend(fields.into_iter().filter(|n| n.kind == IdeKind::Field));
                }
            }
            IdeReceiver::Value(t) => {
                let t = self.ide_deref(t);

                match self.ty.types.kind(t).clone() {
                    TypeKind::Struct(s) => {
                        // Constants and parameters of the struct are members of its values too.
                        out.extend(self.ide_struct_constants(t));

                        for base in self.using_constant_bases(s, false) {
                            let base = self.ide_deref(base);

                            out.extend(self.ide_struct_constants(base));
                        }

                        let fields = self.ty.types.struct_info(s).fields.clone();

                        for f in fields.iter() {
                            if let Some(n) = f.name {
                                out.push(IdeName {
                                    deprecated: false,
                                    partial: false,
                                    near: 0,
                                    docs: None,
                                    name: n.to_string(),
                                    kind: IdeKind::Field,
                                    detail: self.ty.types.name(f.ty),
                                    decl: f.span,
                                    call: None,
                                    ty: Some(f.ty),
                                });
                            }

                            if f.using {
                                out.extend(self.ide_members(IdeReceiver::Value(f.ty)));
                            }
                        }

                        // `using,only(a, b) field.inner;` names members of a nested field.
                        let aliases = self.ty.member_aliases.get(&s).cloned().unwrap_or_default();

                        for alias in aliases {
                            out.extend(self.ide_alias_members(t, &alias));
                        }
                    }
                    TypeKind::String => {
                        for (n, d) in [("count", "s64"), ("data", "*u8")] {
                            out.push(field(n, d));
                        }
                    }
                    TypeKind::Array {
                        elem,
                        kind,
                    } => {
                        let elem = self.ty.types.name(elem);

                        out.push(field("count", "s64"));
                        out.push(field("data", &format!("*{elem}")));

                        if kind == ArrayKind::Resizable {
                            out.push(field("allocated", "s64"));
                            out.push(field("allocator", "Allocator"));
                        }
                    }
                    // `code.type`: the type of the expression a `Code` value holds.
                    TypeKind::Code => out.push(field("type", "Type")),
                    TypeKind::Any => {
                        out.push(field("type", "*Type_Info"));
                        out.push(field("value_pointer", "*void"));
                    }
                    TypeKind::Enum(_) => {
                        // `loose` belongs to the enum type, not to its values.
                        let mut members = self.ide_members(IdeReceiver::Type(t));

                        members.retain(|n| n.kind != IdeKind::Field);

                        return members;
                    }
                    _ => {}
                }
            }
        }

        out
    }
}

pub(super) fn field(name: &str, detail: &str) -> IdeName {
    IdeName {
        deprecated: false,
        partial: false,
        docs: None,
        name: name.into(),
        kind: IdeKind::Field,
        detail: detail.into(),
        decl: Span::NONE,
        call: None,
        ty: None,
        near: 0,
    }
}

/// A declaration's header as one line, bounded: the text up to its body, with comments dropped
/// and the line breaks and indentation of a header written over several lines collapsed.
///
/// ```text
/// copy :: (
///     using source: Bits, // the bits to copy
///     extra := 0,
/// ) -> Bits {             =>  copy :: (using source: Bits, extra := 0) -> Bits
/// ```
pub(super) fn one_line(text: &str) -> String {
    const LIMIT: usize = 160;
    let mut out = String::new();
    let mut depth = 0usize;
    let mut space = false;
    let mut chars = text.trim().chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                while chars.next_if(|&c| c != '\n').is_some() {}
                space = true;

                continue;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut open = 1;

                while open > 0
                    && let Some(c) = chars.next()
                {
                    if c == '/' && chars.next_if_eq(&'*').is_some() {
                        open += 1;
                    } else if c == '*' && chars.next_if_eq(&'/').is_some() {
                        open -= 1;
                    }
                }

                space = true;

                continue;
            }
            c if c.is_whitespace() => {
                space = true;
                continue;
            }
            // The body, or the end of the declaration; `.{` is a literal.
            '{' if depth == 0 && !out.ends_with('.') => break,
            ';' if depth == 0 => break,
            _ => {}
        }

        let closer = matches!(c, ')' | ']' | '}');

        if closer && out.ends_with(',') {
            out.pop();
        }

        // `(` and `[` hug what they enclose.
        let hugged = out.ends_with(['(', '[']) || matches!(c, ')' | ']');

        if space && !out.is_empty() && !hugged {
            out.push(' ');
        }

        space = false;
        out.push(c);

        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '"' => {
                while let Some(c) = chars.next() {
                    out.push(c);

                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    if out.len() > LIMIT {
        let end = out.floor_char_boundary(LIMIT);

        out.truncate(end);
        out.push('…');
    }

    out
}
