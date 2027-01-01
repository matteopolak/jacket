//! Resolving names, headers and callees while exporting.
use super::Exporter;
use super::constants::node;
use super::flags::{decl_flags, inst_flags};
use super::procs::procedure_flags;
use crate::records::{Field, FieldRef, Item, Record, RecordTag};
use crate::sema::scope::{Entity, EntityId, EntityKind, Resolved};
use crate::sema::typed::Recorded;
use crate::sema::typed::{Declared, Place, Target, TypedCall};
use crate::sema::{ProcId, Span, Sym, TypeId, Value, ast, procs};

/// A constant's declaration runs from its name to the end of its value.
pub(super) fn declaration_span(entity: &Entity) -> Span {
    match &entity.kind {
        EntityKind::Decl {
            decl, ..
        } => decl.span,
        _ => entity.span,
    }
}

impl Exporter<'_> {
    /// The declaration record `name` refers to here: a parameter or local of the tree being
    /// exported, else what the scope's lookup finds (a declaration made for it once).
    pub(super) fn resolve_name(&mut self, name: Sym) -> Option<i64> {
        if let Some(&(_, decl)) = self.locals.iter().rev().find(|(n, _)| *n == name) {
            return Some(decl);
        }

        let scope = self.scope;
        let c = self.c.as_deref_mut()?;

        c.meta.export.refresh_name_caches(c.ns.entities.len());
        let id = if let Some(&cached) = c.meta.export.name_lookups.get(&(scope, name)) {
            cached?
        } else {
            let found = c
                .lookup(scope, name)
                .ok()
                .and_then(|ids| ids.first().copied());

            c.meta.export.name_lookups.insert((scope, name), found);
            found?
        };

        self.entity_declaration(name, id)
    }

    /// What checking found the name or member access `node` to refer to.
    pub(super) fn typed_target(&self, node: ast::AstId) -> Option<Target> {
        let c = self.c.as_deref()?;

        c.meta.typed.target(self.place()?, node)
    }

    /// The type checking found for the expression `node`; `Some(None)` when it found several.
    pub(super) fn typed_type(&self, node: ast::AstId) -> Option<Option<Recorded>> {
        let c = self.c.as_deref()?;

        c.meta.typed.ty(self.place()?, node)
    }

    /// The type a metaprogram reads for what checking recorded.
    pub(super) fn recorded_type(&mut self, checked: Recorded) -> Option<TypeId> {
        match checked {
            Recorded::Type(ty) => (ty != TypeId::COMPILE_TIME).then_some(ty),
            Recorded::Procedure(p) => {
                let c = self.c.as_deref_mut()?;
                let span = c.proc(p).span;

                c.proc_type(p, span).ok()
            }
        }
    }

    /// The variable the `index`th name of `decl` was checked to declare.
    pub(super) fn declared(&self, decl: ast::AstId, index: usize) -> Option<Declared> {
        let c = self.c.as_deref()?;

        c.meta.typed.declared(self.place()?, decl, index)
    }

    /// Notes that `record` declares the variable `declared`, for the names that refer to it.
    pub(super) fn note_declaration(&mut self, declared: Option<Declared>, record: i64) {
        if let Some(entity) = declared.and_then(|declared| declared.entity)
            && let Some(c) = self.c.as_deref_mut()
        {
            c.meta.export.resolved_decls.insert(entity, record);
        }
    }

    /// The declaration record of what checking said a name refers to.
    pub(super) fn target_declaration(&mut self, name: Sym, target: Target) -> Option<i64> {
        match target {
            Target::Field {
                owner,
                name,
            } => self.field_declaration(owner, name),
            Target::Entity(id) => self.entity_declaration(name, id),
        }
    }

    /// Fills `resolved_declaration` and `type` of the identifier `rec`.
    pub(super) fn resolve_to(
        &mut self,
        rec: &mut Record,
        decl: Option<i64>,
        checked: Option<Recorded>,
    ) {
        let ty = checked.and_then(|checked| self.recorded_type(checked));
        let mut ty = self.node_type(ty);

        if let Some(decl) = decl {
            rec.ptr("resolved_declaration", decl);

            if ty == 0
                && let Some(FieldRef::Ref(declared)) = self.r.field(decl, "type")
            {
                ty = declared;
            }
        }

        if ty != 0 {
            rec.ptr("type", ty);
        }
    }

    /// The declaration `resolved_declaration` points to for the entity `id`, made once.
    pub(super) fn entity_declaration(&mut self, name: Sym, id: EntityId) -> Option<i64> {
        let c = self.c.as_deref_mut()?;

        if let Some(&decl) = c.meta.export.resolved_decls.get(&id) {
            return Some(decl);
        }

        let entity = c.entity(id);
        let span = declaration_span(entity);
        // A constant of a file or a module.
        let constant = decl_flags::IS_CONSTANT | decl_flags::IS_GLOBAL;
        let (ty, header, flags) = match entity.kind.clone() {
            EntityKind::Local {
                ty, ..
            } => (Some(ty), None, 0),
            // Builtin procedures (`size_of`, `type_of`...) have no declaration.
            EntityKind::Builtin(_) => return None,
            _ => match c.resolve_entity(id).ok()? {
                Resolved::Proc(p)
                | Resolved::Const {
                    value: Value::Proc(p),
                    ..
                } => {
                    let ty = c.signature(p, span).ok().map(|s| s.ty);
                    (ty, Some(p), constant)
                }
                Resolved::ProcSet(ps) => (None, ps.first().copied(), constant),
                Resolved::Const {
                    ty, ..
                } => (Some(ty), None, constant),
                Resolved::Global {
                    ty, ..
                } => (Some(ty), None, decl_flags::IS_GLOBAL),
                Resolved::PolyStruct(_) => (Some(TypeId::TYPE), None, constant),
                Resolved::Module(_) | Resolved::Library(_) => (None, None, constant),
            },
        };
        let expression = header.map_or(0, |p| self.resolved_header(p));
        let decl = self.reference_decl(name, ty, expression, flags, span);
        // A procedure's notes follow its body, so the declaration carries the same ones as its
        // header (`@after:a @without:B` is read from `declaration.notes`).
        let header_notes = match self.r.field(expression, "notes") {
            Some(FieldRef::List(list)) => list
                .iter()
                .filter_map(|item| match item {
                    Item::Ref(id) => Some(id),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };

        if !header_notes.is_empty() {
            self.r.get_mut(decl).unwrap().refs("notes", header_notes);
        }

        self.c
            .as_deref_mut()?
            .meta
            .export
            .resolved_decls
            .insert(id, decl);
        Some(decl)
    }

    /// A `Code_Declaration` that only describes a name (type, value) for resolution: not part
    /// of the tree being exported, so not in `sub`.
    fn reference_decl(
        &mut self,
        name: Sym,
        ty: Option<TypeId>,
        expression: i64,
        flags: i64,
        span: Span,
    ) -> i64 {
        let inst = if let Some(result) = ty.filter(|_| self.reads("Code_Declaration", "type_inst"))
            && let result = self.ty(result)
            && result != 0
        {
            let mut inst = self.node(
                RecordTag::CodeTypeInstantiation,
                node::TYPE_INSTANTIATION,
                span,
            );

            inst.ptr("result", result).ptr("type", result);
            self.r.add(inst)
        } else {
            0
        };
        let ty = self.node_type(ty);
        let mut rec = self.node(RecordTag::CodeDeclaration, node::DECLARATION, span);

        rec.str("name", name.as_str().as_bytes())
            .ptr("type", ty)
            .ptr("type_inst", inst)
            .ptr("expression", expression)
            .int("flags", flags);
        self.r.add_numbered(rec, "serial")
    }

    /// Move the start of node `id` back to the `..` written before `ty`.
    fn start_node_at_dots(&mut self, id: i64, ty: Span) {
        let Some(c) = self.c.as_deref() else {
            return;
        };

        if ty.file.0 as usize >= c.src.sources.len() {
            return;
        }

        let source = c.src.sources.get(ty.file);
        let Some(before) = source.text.get(..ty.start as usize) else {
            return;
        };
        let before = before.trim_end();

        if !before.ends_with("..") {
            return;
        }

        let (line, column) = source.line_col(before.len() as u32 - 2);

        if let Some(rec) = self.r.get_mut(id) {
            rec.set("l0", Field::Item(Item::Int(line as i64)));
            rec.set("c0", Field::Item(Item::Int(column as i64)));
        }
    }

    /// Set `.VARARGS` in the `inst_flags` of a variadic parameter's declaration (`args: ..Any`),
    /// which checkers such as Check's @`PrintLike` read; adds the instantiation when the
    /// declaration has none (a polymorphic header's unresolved type).
    pub(super) fn mark_varargs(&mut self, decl: i64, param: &ast::Param) {
        let span = param.span;
        let inst =
            if let Some(FieldRef::Ref(id)) = self.r.get(decl).and_then(|d| d.field("type_inst")) {
                id
            } else {
                let rec = self.node(
                    RecordTag::CodeTypeInstantiation,
                    node::TYPE_INSTANTIATION,
                    span,
                );
                let id = self.r.add_numbered(rec, "serial");

                if let Some(d) = self.r.get_mut(decl) {
                    d.set("type_inst", Field::Item(Item::Ref(id)));
                }

                id
            };

        // The node of `..T` starts at the `..`; the type expression's own span does not.
        if let Some(ty) = &param.ty {
            self.start_node_at_dots(inst, ty.span);
        }

        if let Some(rec) = self.r.get_mut(inst) {
            let existing = match rec.field("inst_flags") {
                Some(FieldRef::Int(flags)) => flags,
                _ => 0,
            };

            rec.set(
                "inst_flags",
                Field::Item(Item::Int(existing | inst_flags::VARARGS)),
            );
        }
    }

    /// The header `resolved_procedure_expression` points to: name, typed arguments and
    /// returns, flags. Made once per procedure; no body.
    pub(super) fn resolved_header(&mut self, p: ProcId) -> i64 {
        let own = self.own;
        let Some(c) = self.c.as_deref_mut() else {
            return 0;
        };

        if let Some(&h) = c.meta.export.resolved_headers.get(&(p, own)) {
            return h;
        }

        // The header is shared by every body that calls `p`, so its nodes (its notes) are no
        // body's subexpressions: counted in the first caller's, they made that body larger
        // than an identical one exported after it.
        let outer = std::mem::take(&mut self.sub);
        let id = self.new_resolved_header(p, own);

        self.sub = outer;
        id
    }

    fn new_resolved_header(&mut self, p: ProcId, own: bool) -> i64 {
        let Some(c) = self.c.as_deref_mut() else {
            return 0;
        };
        let id = self.r.reserve(RecordTag::CodeProcedureHeader);

        c.meta.export.resolved_headers.insert((p, own), id);
        let info = c.proc(p);
        let (name, lit, span, is_poly, generic) = (
            info.name,
            info.lit.clone(),
            info.span,
            info.is_poly,
            info.generic,
        );

        // Called ordinary procedures and polymorph instances both need a body
        // event once lowered, regardless of where their declarations live.
        if !own && !is_poly && !info.is_macro && lit.has_body() {
            let scope = info.bindings.unwrap_or(info.scope);

            c.meta.export.schedule_body(p, id, scope);
        }

        let sig = if is_poly {
            None
        } else {
            c.signature(p, span).ok()
        };
        let h = &lit.header;
        // As in `proc_flagged`: a body's names refer to these.
        let bodies = !self.c.as_deref().is_some_and(|c| c.meta.export.omit_bodies);
        let mut arguments = Vec::new();
        let mut runtime_index = 0;

        for param in &h.params {
            if !bodies && !self.reads("Code_Procedure_Header", "arguments") {
                break;
            }

            let ty = self.parameter_type(Some(p), param, sig.as_deref(), &mut runtime_index);
            let name = param.name.map_or(Sym::intern(""), |n| n.name);
            let arg = self.reference_decl(name, ty, 0, 0, param.span);

            if param.variadic {
                self.mark_varargs(arg, param);
            }

            arguments.push(arg);
        }

        let mut returns = Vec::new();

        for (i, ret) in h.returns.iter().enumerate() {
            if !bodies && !self.reads("Code_Procedure_Header", "returns") {
                break;
            }

            let ty = sig.as_ref().and_then(|s| s.returns.get(i)).copied();
            let name = ret.name.map_or(Sym::intern(""), |n| n.name);

            returns.push(self.reference_decl(name, ty, 0, 0, ret.span));
        }

        let flags = procedure_flags(h, is_poly);
        let ty = self.node_type(sig.as_ref().map(|s| s.ty));
        // Checkers such as MetaThreadSafe read the callee's notes (`@thread`).
        let decl_notes = match self.c.as_deref() {
            Some(c) => c.proc(p).decl_notes.clone(),
            None => Vec::new(),
        };
        let notes = crate::sema::decl_notes::merged(&h.notes, &decl_notes);

        let notes = if self.reads("Code_Procedure_Header", "notes")
            || self.reads("Code_Declaration", "notes")
        {
            self.notes(&notes)
        } else {
            Vec::new()
        };
        let source = generic.map(|g| self.resolved_header(g));
        let constants = if self.follows("Code_Procedure_Header", "constants_block") {
            self.constants_block(p, span)
        } else {
            0
        };
        let mut rec = self.node(RecordTag::CodeProcedureHeader, node::PROCEDURE_HEADER, span);

        rec.ptr("constants_block", constants);

        if let Some(source) = source {
            rec.ptr("polymorph_source_header", source);
        }


        rec.refs("arguments", arguments)
            .refs("returns", returns)
            .refs("notes", notes)
            .str("name", name.as_str().as_bytes())
            .ptr("type", ty)
            .int("procedure_flags", flags)
            .int("serial", id);
        self.r.fill(id, rec);
        id
    }

    /// Baked parameters have bindings but occupy no runtime signature slot.
    pub(super) fn parameter_type(
        &mut self,
        procedure: Option<ProcId>,
        param: &ast::Param,
        signature: Option<&procs::Signature>,
        runtime_index: &mut usize,
    ) -> Option<TypeId> {
        if !param.baked {
            let index = *runtime_index;

            *runtime_index += 1;

            return signature.and_then(|s| s.params.get(index)).map(|p| p.ty);
        }

        let c = self.c.as_deref_mut()?;
        let bindings = c.proc(procedure?).bindings?;
        let entities = c.lookup(bindings, param.name?.name).ok()?;

        match c.resolve_entity(*entities.first()?).ok()? {
            Resolved::Const {
                ty, ..
            } => Some(ty),
            _ => None,
        }
    }

    /// The procedures the name `callee` stands for, when it is a plain name that no local
    /// variable shadows: more than one when the name is an overload set.
    fn call_candidates(&mut self, callee: &ast::Expr) -> Vec<ProcId> {
        let ast::ExprKind::Ident(name) = &callee.kind else {
            return Vec::new();
        };
        let name = *name;

        if self.locals.iter().any(|(n, _)| *n == name) {
            return Vec::new();
        }

        let scope = self.scope;
        let Some(c) = self.c.as_deref_mut() else {
            return Vec::new();
        };
        let Ok(found) = c.lookup(scope, name) else {
            return Vec::new();
        };
        let mut procs = Vec::new();

        for id in found {
            if matches!(c.entity(id).kind, EntityKind::Builtin(_)) {
                continue;
            }

            match c.resolve_entity(id) {
                Ok(
                    Resolved::Proc(p)
                    | Resolved::Const {
                        value: Value::Proc(p),
                        ..
                    },
                ) => procs.push(p),
                Ok(Resolved::ProcSet(ps)) => procs.extend(ps),
                _ => {}
            }
        }

        procs
    }

    /// The headers of every procedure a call to the overload set `callee` may reach, for the
    /// call's `overloads`; empty when `callee` names at most one procedure.
    pub(super) fn call_overloads(&mut self, callee: &ast::Expr) -> Vec<i64> {
        let procs = self.call_candidates(callee);

        if procs.len() <= 1 {
            return Vec::new();
        }

        procs.into_iter().map(|p| self.resolved_header(p)).collect()
    }

    /// What checking recorded for the call written as `node`, and where.
    pub(super) fn typed_call(&self, node: ast::AstId) -> Option<(Place, TypedCall)> {
        let c = self.c.as_deref()?;
        let (place, call) = c.meta.typed.call(self.place()?, node)?;

        Some((place, call.clone()))
    }

    /// For a call nothing checked (a polymorphic template's, quoted code that cannot be checked
    /// on its own): the procedure its name stands for, when it stands for only one.
    pub(super) fn sole_callee(&mut self, callee: &ast::Expr) -> Option<ProcId> {
        match self.call_candidates(callee)[..] {
            [only] => Some(only),
            _ => None,
        }
    }
}
