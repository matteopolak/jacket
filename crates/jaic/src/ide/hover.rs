//! Hover text and struct layouts at a position.
use super::completion::one_line;
use super::definition::IdeModuleName;
use super::facts::{IdeFieldSite, IdeHover, IdeLayout, IdeRef, IdeWhat, same_what};
use crate::intern::Sym;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved, ScopeId, ScopeKind};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, value};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;
use crate::types::{StructId, TypeKind};

impl Compiler {
    /// The innermost recorded scope at `offset` of `file`, else the file's own scope: for a segment
    /// (text typed into a kept compile), the scope of the file it was cut from.
    pub fn ide_scope_at(&self, file: FileId, offset: u32) -> Option<ScopeId> {
        let inner = self.ed.facts().and_then(|ide| {
            ide.scopes
                .iter()
                .filter(|(s, _)| s.file == file && s.start <= offset && offset <= s.end)
                .min_by_key(|(s, _)| s.end - s.start)
                .map(|(_, id)| *id)
        });

        inner.or_else(|| {
            let file = self.ide_origin_file(file);

            (0..self.ns.scopes.len())
                .map(|i| ScopeId(i as u32))
                .find(|&s| {
                    self.scope(s).kind == ScopeKind::File && self.scope(s).file == Some(file)
                })
        })
    }

    /// Every recorded scope as small as the innermost one at `offset` of `file`: a polymorphic
    /// body is checked once per instance, and each instance records scopes of its own for the
    /// same text.
    pub fn ide_innermost_scopes_at(&self, file: FileId, offset: u32) -> Vec<ScopeId> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let covering = || {
            ide.scopes
                .iter()
                .filter(move |(s, _)| s.file == file && s.start <= offset && offset <= s.end)
        };
        let Some(smallest) = covering().map(|(s, _)| s.end - s.start).min() else {
            return Vec::new();
        };
        let mut found: Vec<ScopeId> = covering()
            .filter(|(s, _)| s.end - s.start == smallest)
            .map(|(_, id)| *id)
            .collect();

        found.sort_by_key(|id| id.0);
        found.dedup();
        found
    }

    /// A `#bake_arguments` copy of a procedure checks the original's source with the baked
    /// parameters bound as constants, so its records for a name share a span with the
    /// original's records of the parameter. Where both exist the original's say what the source
    /// means, whichever body was checked last; the copy's stand alone only when the original's
    /// body was not checked.
    pub(super) fn ide_prefer_own_parameters(&self, here: &mut Vec<&IdeRef>) {
        let baked =
            |r: &IdeRef| matches!(r.what, IdeWhat::Entity(e) if self.entity(e).baked_argument);

        if here.iter().any(|r| !baked(r)) {
            here.retain(|r| !baked(r));
        }
    }

    /// The innermost recorded name at `offset` of `file`, and whether every record of that
    /// exact span agrees (a polymorphic body is checked once per instance).
    fn ide_hover_ref(&self, file: FileId, offset: u32) -> Option<(IdeRef, bool)> {
        let facts = self.ed.facts()?;
        let mut here = facts.refs_at(file, offset);

        // A polymorph whose instances failed is also sketched with stand-in types: what an
        // instance recorded is what the program means.
        if here.iter().any(|r| !facts.sketched(r)) {
            here.retain(|r| !facts.sketched(r));
        }

        self.ide_prefer_own_parameters(&mut here);
        let r = here.iter().copied().min_by_key(|r| r.innermost_key())?;
        let same = here.iter().filter(|o| o.span == r.span).all(|o| {
            o.ty == r.ty
                && (same_what(&o.what, &r.what)
                    || self.same_local(&o.what, &r.what)
                    || self.same_type(&o.what, &r.what))
        });

        Some((r.clone(), same))
    }

    /// The entities the name `r` stands for, over every expansion and instance that checked it,
    /// without repeats and in the order they were first seen: one for an ordinary name, several
    /// when a macro's body means a different declaration at each call site (`scope.name`).
    pub(super) fn ide_name_entities(&self, file: FileId, offset: u32, r: &IdeRef) -> Vec<EntityId> {
        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        let mut here = facts.refs_at(file, offset);

        if here.iter().any(|o| !facts.sketched(o)) {
            here.retain(|o| !facts.sketched(o));
        }

        self.ide_prefer_own_parameters(&mut here);

        let mut found: Vec<EntityId> = Vec::new();

        for o in here.into_iter().filter(|o| o.span == r.span) {
            if let IdeWhat::Entity(e) = o.what
                && !found.contains(&e)
            {
                found.push(e);
            }
        }

        if found.is_empty()
            && let IdeWhat::Entity(e) = r.what
        {
            found.push(e);
        }

        found
    }

    /// The names of the types the locals declared where `r` is (one per instance of a
    /// polymorph) have, sorted and without repeats.
    fn ide_local_types(&self, file: FileId, offset: u32, r: &IdeRef) -> Vec<String> {
        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        let mut names: Vec<String> = facts
            .refs_at(file, offset)
            .into_iter()
            .filter(|o| o.span == r.span && !facts.sketched(o) && self.same_local(&o.what, &r.what))
            .map(|o| self.ty.types.name(o.ty))
            .collect();

        names.sort();
        names.dedup();
        names
    }

    /// The declared type, as written, of the parameter local `id` when it is restricted
    /// (`thing: $T/interface I`, `thing: *$T/I`).
    fn ide_constrained_param_text(&self, id: EntityId) -> Option<String> {
        let e = self.entity(id);

        if !matches!(e.kind, EntityKind::Local { .. })
            || e.span.end <= e.span.start
            || (e.span.file.0 as usize) >= self.src.sources.len()
        {
            return None;
        }

        let text = self.src.sources.snippet(e.span);
        let rest = text.strip_prefix(e.name.as_str())?.trim_start();
        let declared = rest.strip_prefix(':')?.trim();
        let declared = declared.split(" =").next()?.trim();
        let bare = declared.trim_start_matches(['*', '[', ']', '.', ' ']);
        let restriction = bare.strip_prefix('$')?;

        restriction.contains('/').then(|| declared.to_string())
    }

    /// A type's name and the type: a header evaluated for a rejected overload records the
    /// type it names, a checked one the declaration.
    fn same_type(&self, a: &IdeWhat, b: &IdeWhat) -> bool {
        let named = |w: &IdeWhat| match w {
            IdeWhat::Type(t) => Some(*t),
            IdeWhat::Entity(e) => match &self.entity(*e).state {
                EntityState::Done(Resolved::Const {
                    value: value::Value::Type(t),
                    ..
                }) => Some(*t),
                _ => None,
            },
            _ => None,
        };
        matches!((named(a), named(b)), (Some(x), Some(y)) if self.ty.types.repr(x) == self.ty.types.repr(y))
    }

    /// Two locals for one declaration: a body checked again (after a statement in it failed)
    /// declares its parameters and locals afresh.
    fn same_local(&self, a: &IdeWhat, b: &IdeWhat) -> bool {
        let (IdeWhat::Entity(x), IdeWhat::Entity(y)) = (a, b) else {
            return false;
        };
        let (x, y) = (self.entity(*x), self.entity(*y));

        matches!(x.kind, EntityKind::Local { .. })
            && matches!(y.kind, EntityKind::Local { .. })
            && x.span == y.span
            && x.name == y.name
    }

    /// Every record of the name `r` at `offset`: one for each instance or expansion that
    /// checked it, in the order they were made.
    pub(super) fn ide_records_of(&self, file: FileId, offset: u32, r: &IdeRef) -> Vec<IdeRef> {
        let Some(facts) = self.ed.facts() else {
            return vec![r.clone()];
        };
        let mut here = facts.refs_at(file, offset);

        if here.iter().any(|o| !facts.sketched(o)) {
            here.retain(|o| !facts.sketched(o));
        }

        self.ide_prefer_own_parameters(&mut here);
        here.retain(|o| o.span == r.span && o.what.rank() == r.what.rank());

        if here.is_empty() {
            return vec![r.clone()];
        }

        here.into_iter().cloned().collect()
    }

    /// Where what a record names is written, to order the records of one name by.
    fn ide_written_at(&self, what: &IdeWhat) -> Span {
        let nowhere = Span {
            file: FileId(0),
            start: 0,
            end: 0,
        };

        match what {
            IdeWhat::Entity(e) => self.entity(*e).span,
            IdeWhat::Procs(ps) => ps.first().map_or(nowhere, |&p| self.proc(p).span),
            IdeWhat::Type(t) => match self.ty.types.kind(*t) {
                TypeKind::Struct(s) => self.ty.types.struct_info(*s).span,
                TypeKind::Enum(e) => self.ty.types.enum_info(*e).span,
                _ => nowhere,
            },
            IdeWhat::Member(_) | IdeWhat::Module(_) => nowhere,
        }
    }

    /// What one record of the name `name` says it is.
    fn ide_record_text(&mut self, name: &str, r: &IdeRef) -> String {
        match &r.what {
            IdeWhat::Entity(e) => self.ide_entity_hover(*e, Some(r.ty)),
            IdeWhat::Member(_) => format!("{name}: {}", self.ide_value_type(r.ty)),
            IdeWhat::Type(t) => self.ide_type_hover(name, *t),
            // An overload set may include aliases (`print :: print_to_builder;`): show each
            // under the name used.
            IdeWhat::Procs(ps) => ps
                .iter()
                .map(|&p| format!("{name} :: {}", one_line(&self.ide_header_text(p))))
                .collect::<Vec<_>>()
                .join("\n"),
            IdeWhat::Module(m) => {
                format!(
                    "{name} :: #import \"{}\"",
                    self.ns.modules[m.0 as usize].name
                )
            }
        }
    }

    /// Describes what is at byte `offset` of `file` for a hover, or `None` when there is nothing to
    /// show.
    pub fn ide_hover(&mut self, file: FileId, offset: u32) -> Option<IdeHover> {
        self.ide_note_callee_at(file, offset);

        if let Some((span, ids)) = self.ide_filter_targets(file, offset) {
            let text = ids
                .iter()
                .map(|&id| self.ide_entity_hover(id, None))
                .collect::<Vec<_>>()
                .join("\n");

            return Some(IdeHover {
                span,
                text,
                layout: None,
            });
        }

        let Some((r, same)) = self.ide_hover_ref(file, offset) else {
            if let Some(hover) = self.ide_field_hover(file, offset) {
                return Some(hover);
            }

            return match self.ide_module_name_at(file, offset)? {
                IdeModuleName::Alias(span, module) => Some(IdeHover {
                    span,
                    text: format!(
                        "{} :: #import \"{}\"",
                        self.src.sources.snippet(span),
                        self.ns.modules[module.0 as usize].name
                    ),
                    layout: None,
                }),
                IdeModuleName::Member(span, ids) => {
                    let text = ids
                        .iter()
                        .map(|&id| self.ide_entity_hover(id, None))
                        .collect::<Vec<_>>()
                        .join("\n");

                    Some(IdeHover {
                        span,
                        text,
                        layout: None,
                    })
                }
            };
        };
        let name = self.src.sources.snippet(r.span).to_string();

        // `Poly(args)`: the instance, not the polymorphic struct.
        if let IdeWhat::Entity(e) = r.what
            && matches!(
                self.entity(e).state,
                EntityState::Done(Resolved::PolyStruct(_))
            )
            && let Some(Some(t)) = self.ed.facts()?.instance(r.span)
        {
            let name = self.ty.types.name(t);
            let text = self.ide_type_hover(&name, t);
            let layout = if same {
                self.ide_type_layout(t)
            } else {
                None
            };

            return Some(IdeHover {
                span: r.span,
                text,
                layout,
            });
        }

        let text = match &r.what {
            // A parameter declared `$T/I` or `$T/interface I` is written against `I`: show the
            // declaration, not the type of one instance.
            IdeWhat::Entity(e) if let Some(declared) = self.ide_constrained_param_text(*e) => {
                format!("{name}: {declared}")
            }
            // A polymorph's parameter has a type per instance: each, in an order that does not
            // depend on which instance was checked first.
            IdeWhat::Entity(e)
                if !same
                    && matches!(self.entity(*e).kind, EntityKind::Local { .. })
                    && let types = self.ide_local_types(file, offset, &r)
                    && types.len() > 1 =>
            {
                types
                    .iter()
                    .map(|t| format!("{name}: {t}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            // A macro's body can mean a different declaration at each call site, and a
            // polymorph's `$T` a different type in each instance: show each.
            _ => {
                let records = if same {
                    vec![r.clone()]
                } else {
                    self.ide_records_of(file, offset, &r)
                };
                let mut lines: Vec<((u32, u32, u32), String)> = Vec::new();

                for o in &records {
                    let span = self.ide_written_at(&o.what);
                    let line = (
                        (span.file.0, span.start, span.end),
                        self.ide_record_text(&name, o),
                    );

                    if !lines.contains(&line) {
                        lines.push(line);
                    }
                }

                // In the order the declarations are written, then by what each says: the
                // records come in the order the check made them, which an edit (or an
                // earlier request) changes.
                lines.sort();
                lines
                    .into_iter()
                    .map(|(_, line)| line)
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        let layout = if same {
            match &r.what {
                IdeWhat::Entity(e) => self.ide_entity_layout(*e),
                IdeWhat::Member(m) => self.ide_member_layout(r.span, *m),
                IdeWhat::Type(t) => self.ide_type_layout(*t),
                IdeWhat::Procs(_) | IdeWhat::Module(_) => None,
            }
        } else {
            None
        };

        Some(IdeHover {
            span: r.span,
            text,
            layout,
        })
    }

    /// The declarations `ide_hover` describes, for reading their doc comments: one per
    /// overload, in the order of the hover's lines.
    pub fn ide_hover_decls(&mut self, file: FileId, offset: u32) -> Vec<Span> {
        if let Some((_, ids)) = self.ide_filter_targets(file, offset) {
            return self.ide_narrow_decls(
                ids.iter()
                    .map(|&id| (self.entity(id).span, self.entity(id).name.to_string()))
                    .collect(),
            );
        }

        let Some((r, _)) = self.ide_hover_ref(file, offset) else {
            let Some(site) = self.ed.facts().and_then(|ide| {
                ide.field_sites()
                    .find(|(s, _)| s.file == file && s.start <= offset && offset <= s.end)
                    .and_then(|(_, site)| site)
            }) else {
                // A module alias or member with no recorded use: what the hover describes.
                return self.ide_definition_in_sources(file, offset);
            };
            let f = &self.ty.types.struct_info(site.declaring).fields[site.field];
            let named = f.name.map(|n| (f.span, n.to_string()));

            return self.ide_narrow_decls(named.into_iter().collect());
        };

        // An alias with docs of its own shows them rather than those of what it names.
        let named = match &r.what {
            IdeWhat::Entity(e) => Some(*e),
            _ => r.alias,
        };

        if let Some(e) = named {
            let span = self.entity(e).span;
            let own = self.src.sources.try_get(span.file).is_some_and(|source| {
                crate::docs::alias_target(&source.text, span.start as usize).is_some()
                    && crate::docs::declaration(&source.text, span.start as usize).is_some()
            });

            if own {
                return vec![span];
            }
        }

        // One list per instance or expansion, in the order of the hover's lines.
        let mut lists: Vec<Vec<ProcId>> = Vec::new();

        for o in self.ide_records_of(file, offset, &r) {
            let list = self.ide_record_procs(&o.what);

            if !list.is_empty() && !lists.contains(&list) {
                lists.push(list);
            }
        }

        lists.sort_by_key(|ps| {
            let span = self.proc(ps[0]).span;

            (span.file.0, span.start, span.end)
        });

        let mut procs: Vec<ProcId> = Vec::new();

        for p in lists.into_iter().flatten() {
            if !procs.contains(&p) {
                procs.push(p);
            }
        }

        // Docs are read where the declaration is, generated text included.
        if procs.is_empty() {
            return self.ide_definition_in_sources(file, offset);
        }

        let spans = procs
            .iter()
            .map(|&p| (self.proc(p).span, self.proc(p).name.to_string()))
            .collect();
        self.ide_narrow_decls(spans)
    }

    /// The procedures a record names, itself or through a constant bound to them.
    fn ide_record_procs(&mut self, what: &IdeWhat) -> Vec<ProcId> {
        match what {
            IdeWhat::Procs(ps) => ps.clone(),
            IdeWhat::Entity(e) => match self.entity(*e).kind {
                EntityKind::Decl {
                    ..
                }
                | EntityKind::Import(_) => match self.resolve_entity(*e).ok() {
                    Some(
                        Resolved::Proc(p)
                        | Resolved::Const {
                            value: value::Value::Proc(p),
                            ..
                        },
                    ) => vec![p],
                    Some(Resolved::ProcSet(ps)) => ps,
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// The name of a field where its struct declares it. A field laid out in several structs
    /// (the instances of a polymorphic struct) has no one type and layout to show.
    fn ide_field_hover(&mut self, file: FileId, offset: u32) -> Option<IdeHover> {
        let (span, site) = self
            .ed
            .facts()?
            .field_sites()
            .find(|(s, _)| s.file == file && s.start <= offset && offset <= s.end)?;
        // A polymorphic struct's field: its declaration as written (`items: [N] T`).
        let Some(site) = site else {
            let file = &self.src.sources.try_get(span.file)?.text;
            let rest = file.get(span.start as usize..)?;
            let text = rest[..rest.find([';', '\n', '}']).unwrap_or(rest.len())].trim_end();

            return Some(IdeHover {
                span,
                text: text.to_string(),
                layout: None,
            });
        };
        let f = &self.ty.types.struct_info(site.declaring).fields[site.field];
        let text = format!("{}: {}", f.name?, self.ty.types.name(f.ty));

        Some(IdeHover {
            span,
            text,
            layout: Some(self.ide_field_layout(site)),
        })
    }

    /// Lay out what a hover describes (the program may not have needed its layout).
    pub(super) fn ide_laid_out(&mut self, t: TypeId) -> bool {
        let span = Span {
            file: FileId(0),
            start: 0,
            end: 0,
        };
        self.ensure_complete(t, span).is_ok()
    }

    /// Size and alignment of a type, and for a struct the bytes its fields leave unused.
    fn ide_type_layout(&mut self, t: TypeId) -> Option<IdeLayout> {
        // A stand-in for a type the program does not know has no layout to show.
        if matches!(
            self.ty.types.kind(t),
            TypeKind::Void
                | TypeKind::CompileTimeOnly
                | TypeKind::PolyParam
                | TypeKind::PolyStruct { .. }
        ) || self.ide_is_own_stand_in(t)
            || !self.ide_laid_out(t)
        {
            return None;
        }

        let size = self.ty.types.size_of(t);
        let padding = match self.ty.types.kind(t) {
            TypeKind::Struct(s) => {
                let mut spans: Vec<(u64, u64)> = self
                    .ty
                    .types
                    .struct_info(*s)
                    .fields
                    .iter()
                    .map(|f| (f.offset, f.offset + self.ty.types.size_of(f.ty)))
                    .collect();

                spans.sort_unstable();
                let mut covered = 0;
                let mut reached = 0;

                for (start, end) in spans {
                    let start = start.max(reached);

                    if end > start {
                        covered += end - start;
                        reached = end;
                    }
                }

                size.saturating_sub(covered)
            }
            _ => 0,
        };

        Some(IdeLayout {
            offset: None,
            size,
            align: self.ty.types.align_of(t),
            padding,
        })
    }

    /// A named type's layout, or a variable's or constant's when its type is an aggregate.
    fn ide_entity_layout(&mut self, id: EntityId) -> Option<IdeLayout> {
        let ty = match &self.entity(id).kind {
            EntityKind::Local {
                ty, ..
            } => *ty,
            EntityKind::Const {
                value: value::Value::Type(t),
                ..
            } => return self.ide_type_layout(*t),
            EntityKind::Const {
                ty, ..
            } => *ty,
            EntityKind::Decl {
                ..
            } => match &self.entity(id).state {
                EntityState::Done(Resolved::Const {
                    value: value::Value::Type(t),
                    ..
                }) => return self.ide_type_layout(*t),
                EntityState::Done(
                    Resolved::Const {
                        ty, ..
                    }
                    | Resolved::Global {
                        ty, ..
                    },
                ) => *ty,
                _ => return None,
            },
            _ => return None,
        };

        if !self.ide_aggregate(ty) {
            return None;
        }

        self.ide_type_layout(ty)
    }

    /// Structs, unions, arrays, strings and `Any`: types whose size is worth showing on a value.
    fn ide_aggregate(&self, ty: TypeId) -> bool {
        match self.ty.types.kind(ty) {
            TypeKind::Struct(_)
            | TypeKind::Array {
                ..
            }
            | TypeKind::String
            | TypeKind::Any => true,
            TypeKind::Distinct(d) => self.ide_aggregate(self.ty.types.distincts[d.0 as usize].base),
            _ => false,
        }
    }

    /// The field `name` of the value left of the `.` at `span`.
    fn ide_member_layout(&mut self, span: Span, name: Sym) -> Option<IdeLayout> {
        let mut ty = self.ed.facts()?.receiver(span)??;

        while let Some(p) = self.ty.types.pointee(ty) {
            ty = p;
        }

        let TypeKind::Struct(s) = *self.ty.types.kind(self.ty.types.repr(ty)) else {
            return None;
        };

        if !self.ide_laid_out(ty) {
            return None;
        }

        let site = self.ide_find_field(s, name, 0, 0)?;
        Some(self.ide_field_layout(site))
    }

    /// Where `name` is in struct `s` (through `using` members held by value), `base` bytes
    /// into the struct the search started from.
    fn ide_find_field(
        &self,
        s: StructId,
        name: Sym,
        base: u64,
        depth: u32,
    ) -> Option<IdeFieldSite> {
        let fields = &self.ty.types.struct_info(s).fields;

        if let Some(at) = fields.iter().position(|f| f.name == Some(name)) {
            return Some(IdeFieldSite {
                owner: s,
                declaring: s,
                field: at,
                offset: base + fields[at].offset,
            });
        }

        if depth > 16 {
            return None;
        }

        fields.iter().filter(|f| f.using).find_map(|f| {
            let TypeKind::Struct(inner) = *self.ty.types.kind(self.ty.types.repr(f.ty)) else {
                return None;
            };
            self.ide_find_field(inner, name, base + f.offset, depth + 1)
        })
    }

    /// A field's offset (in the struct it is reached through or declared in), size, alignment
    /// and the bytes skipped before it.
    fn ide_field_layout(&self, site: IdeFieldSite) -> IdeLayout {
        let info = self.ty.types.struct_info(site.declaring);
        let f = &info.fields[site.field];
        let padding = if f.overlay || info.is_union {
            0
        } else {
            let before = info.fields[..site.field]
                .iter()
                .filter(|g| !g.overlay)
                .map(|g| g.offset + self.ty.types.size_of(g.ty))
                .max()
                .unwrap_or(0);
            f.offset.saturating_sub(before)
        };

        IdeLayout {
            offset: Some(site.offset),
            size: self.ty.types.size_of(f.ty),
            align: f.align,
            padding,
        }
    }
}
