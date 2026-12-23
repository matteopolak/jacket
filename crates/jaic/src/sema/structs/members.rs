//! Finding members by name: fields, constants and promoted members.
use super::model::{FieldUsing, MemberResolution, PathStep, UsingFilters, using_candidates};
use crate::diagnostics::Code;
use crate::few::Few;
use crate::ir::Ty;
use crate::sema::err_help;
use crate::sema::lower::FnCtx;
use crate::sema::scope::{EntityKind, ScopeKind};
use crate::sema::{
    Arc, Compiler, EntityId, PreludeType, ProcTypeParams, Result, ScopeId, Span, Sym, TypeId, ast,
    err, ir,
};
use crate::types::Field;
use crate::types::{ArrayKind, LayoutState, StructId, TypeKind};

impl Compiler {
    /// The names of the built-in members of a non-struct type, in layout order (none for a
    /// type that has none).
    pub(in crate::sema) fn builtin_member_names(&self, ty: TypeId) -> &'static [&'static str] {
        match self.ty.types.kind(ty) {
            TypeKind::String
            | TypeKind::Array {
                kind: ArrayKind::View,
                ..
            } => &["count", "data"],
            TypeKind::Array {
                kind: ArrayKind::Resizable,
                ..
            } => &["count", "data", "allocated", "allocator"],
            TypeKind::Any => &["type", "value_pointer"],
            _ => &[],
        }
    }

    /// Built-in aggregate members of non-struct types.
    pub(in crate::sema) fn builtin_members(
        &mut self,
        ty: TypeId,
        span: Span,
    ) -> Result<Vec<(Sym, TypeId, u64)>> {
        let mut members = Vec::new();

        for &name in self.builtin_member_names(ty) {
            if let Some((member, offset)) = self.builtin_member(ty, name, span)? {
                members.push((Sym::intern(name), member, offset));
            }
        }

        Ok(members)
    }

    /// The type and offset of the built-in member `name` of a non-struct type, if it has one.
    pub(in crate::sema) fn builtin_member(
        &mut self,
        ty: TypeId,
        name: &str,
        span: Span,
    ) -> Result<Option<(TypeId, u64)>> {
        let layout = *self.ty.types.builtins();
        let (view, array) = match *self.ty.types.kind(ty) {
            TypeKind::String => (Some(layout.view), None),
            TypeKind::Array {
                elem,
                kind: ArrayKind::View,
            } => (Some(layout.view), Some(elem)),
            TypeKind::Array {
                elem,
                kind: ArrayKind::Resizable,
            } => {
                let r = layout.resizable;

                return Ok(match name {
                    "count" => Some((TypeId::S64, r.count)),
                    "data" => Some((self.ty.types.pointer(elem), r.data)),
                    "allocated" => Some((TypeId::S64, r.allocated)),
                    "allocator" => Some((
                        self.preload_type(PreludeType::Allocator, span)?,
                        r.allocator,
                    )),
                    _ => None,
                });
            }
            TypeKind::Any => {
                return Ok(match name {
                    "type" => {
                        let ti = self.preload_type(PreludeType::TypeInfo, span)?;

                        Some((self.ty.types.pointer(ti), layout.any.type_))
                    }
                    "value_pointer" => Some((TypeId::VOID_PTR, layout.any.value_pointer)),
                    _ => None,
                });
            }
            _ => (None, None),
        };
        let Some(view) = view else {
            return Ok(None);
        };

        Ok(match name {
            "count" => Some((TypeId::S64, view.count)),
            "data" => Some((
                array.map_or(TypeId::U8_PTR, |elem| self.ty.types.pointer(elem)),
                view.data,
            )),
            _ => None,
        })
    }

    /// Find `name` among the fields of `ty`, following `using` fields.
    pub fn find_member(
        &mut self,
        ty: TypeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<(Few<PathStep>, TypeId)>> {
        Ok(self
            .find_member_in(ty, name, span, &mut Vec::new())?
            .map(|(path, ty, _)| (path, ty)))
    }

    /// The header of the selected field, following the same filtered/using
    /// paths as actual member access. Equal offsets do not imply equal headers.
    pub fn callable_member_parameters(
        &mut self,
        ty: TypeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<Arc<ProcTypeParams>>> {
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        Ok(self
            .find_member_in(ty, name, span, &mut Vec::new())?
            .and_then(|(_, _, origin)| origin)
            .and_then(|origin| self.pr.callable_fields.get(&origin).cloned()))
    }

    /// The byte offset and type of field `name` of `ty`, when it sits inline (not behind a
    /// `using` pointer).
    pub fn member_offset(
        &mut self,
        ty: TypeId,
        name: &str,
        span: Span,
    ) -> Result<Option<(u64, TypeId)>> {
        let Some((path, fty)) = self.find_member(ty, Sym::intern(name), span)? else {
            return Ok(None);
        };
        let mut offset = 0;

        for step in &path {
            match step {
                PathStep::Offset(o) => offset += o,
                PathStep::Deref => return Ok(None),
                PathStep::UnderAligned => {}
            }
        }

        Ok(Some((offset, fty)))
    }

    /// Where `Source_Code_Location`'s path, line and column sit in it.
    pub fn location_layout(&mut self, span: Span) -> Result<crate::interp::LocationLayout> {
        let ty = self.preload_type(PreludeType::SourceCodeLocation, span)?;
        let mut at = |name: &str| -> Result<u64> {
            match self.member_offset(ty, name, span)? {
                Some((offset, _)) => Ok(offset),
                None => err(
                    Code::PreloadMissingDeclaration,
                    span,
                    format!("Preload's `Source_Code_Location` has no `{name}`"),
                ),
            }
        };

        Ok(crate::interp::LocationLayout {
            path: at("fully_pathed_filename")?,
            line: at("line_number")?,
            column: at("character_number")?,
        })
    }

    /// Whether a `member` at `offset` in an `owner` may be at an address that is not a multiple of
    /// its alignment: `#align` below it, or `#no_padding`, whose size spaces an array's elements.
    pub(in crate::sema) fn under_aligned(
        &mut self,
        owner: TypeId,
        offset: u64,
        member: TypeId,
        span: Span,
    ) -> Result<bool> {
        let owner = self.ty.types.repr_struct(owner);
        let Some(s) = self.ty.types.as_struct(owner) else {
            return Ok(false);
        };
        let info = self.ty.types.struct_info(s);

        // Nearly every struct: nothing to work out per access.
        if !info.under_aligned_members {
            return Ok(false);
        }

        let layout = (info.align, info.size);

        self.placed_below_alignment(offset, layout, member, span)
    }

    /// Whether any of the `fields` of a struct of this alignment and size is such a member.
    pub(in crate::sema) fn any_under_aligned(
        &mut self,
        fields: &[Field],
        layout: (u64, u64),
        span: Span,
    ) -> Result<bool> {
        for field in fields {
            if self.placed_below_alignment(field.offset, layout, field.ty, span)? {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Whether a `member` at `offset`, in a struct of this alignment and size, is at an address
    /// that need not be a multiple of the member's alignment.
    fn placed_below_alignment(
        &mut self,
        offset: u64,
        (align, size): (u64, u64),
        member: TypeId,
        span: Span,
    ) -> Result<bool> {
        // The lowest set bit: the largest power of two that divides the offset, the alignment and
        // the size, which spaces the elements of an array.
        let guaranteed = (offset | align | size).isolate_lowest_one();

        Ok(guaranteed != 0 && guaranteed < self.align_of(member, span)?)
    }

    /// `find_member`, skipping structs already searched: `using` pointers can form a cycle
    /// (`S :: struct { using next: *S; }`), which would otherwise recurse forever.
    pub(super) fn find_member_in(
        &mut self,
        ty: TypeId,
        name: Sym,
        span: Span,
        searched: &mut Vec<StructId>,
    ) -> Result<Option<MemberResolution>> {
        let ty = self.ty.types.repr_struct(ty);
        let Some(s) = self.ty.types.as_struct(ty) else {
            return Ok(self
                .builtin_member(ty, name.as_str(), span)?
                .map(|(t, o)| (Few::one(PathStep::Offset(o)), t, None)));
        };

        if searched.contains(&s) {
            return Ok(None);
        }

        self.layout_struct(s, span)?;
        // Without cloning the field list: this runs for every member access.
        let fields = &self.ty.types.struct_info(s).fields;

        if let Some((index, f)) = fields
            .iter()
            .enumerate()
            .find(|(_, f)| f.name == Some(name))
        {
            let (offset, fty) = (f.offset, f.ty);
            let mut path = Few::one(PathStep::Offset(offset));

            if self.under_aligned(ty, offset, fty, span)? {
                path.push(PathStep::UnderAligned);
            }

            return Ok(Some((path, fty, Some((s, index)))));
        }

        let no_filters = UsingFilters::default();
        let filters = self.ty.using_filters.get(&s).unwrap_or(&no_filters);
        let candidates = using_candidates(fields, filters, name);

        // Only a search that goes on into `using` members needs to remember `s`.
        searched.push(s);

        if let Some(found) = self.find_promoted_member(candidates, Some(ty), span, searched)? {
            // The access goes through the `using` member without naming it.
            self.note_converting_members(ty);

            return Ok(Some(found));
        }

        let aliases = self.ty.member_aliases.get(&s).cloned().unwrap_or_default();

        for alias in aliases {
            let Some(target) = alias.target_name(name) else {
                continue;
            };
            let mut full = Few::new();
            let mut at = ty;
            let mut origin = None;

            for &step in alias.path.iter().chain([&target]) {
                // A pointer field on the path is followed.
                if let Some(p) = self.ty.types.pointee(at)
                    && self.ty.types.as_struct(p).is_some()
                {
                    full.push(PathStep::Deref);
                    at = p;
                }

                let Some((path, t, field)) =
                    self.find_member_in(at, step, span, &mut Vec::new())?
                else {
                    return err_help(
                        Code::StructNotMember,
                        span,
                        format!("`{step}` is not a member of `{}`", self.ty.types.name(at)),
                        "name a member of the type",
                    );
                };

                if let Some((s, index)) = field {
                    self.note_member_read(s, index);
                }

                full.extend(path);
                at = t;
                origin = field;
            }

            return Ok(Some((full, at, origin)));
        }

        Ok(None)
    }

    /// Shared promoted-field resolution for completed structs and the laid-out
    /// prefix at a #place/#overlay directive. A dynamic pointer step is explicit.
    pub(super) fn find_promoted_member(
        &mut self,
        candidates: Vec<(TypeId, u64, Sym)>,
        // The struct holding the `using` members, once it is laid out.
        owner: Option<TypeId>,
        span: Span,
        searched: &mut Vec<StructId>,
    ) -> Result<Option<MemberResolution>> {
        for (field_ty, offset, name) in candidates {
            let (inner, deref) = match self.ty.types.pointee(field_ty) {
                Some(p) if self.ty.types.as_struct(p).is_some() => (p, true),
                _ => (field_ty, false),
            };

            if let Some((path, ty, origin)) = self.find_member_in(inner, name, span, searched)? {
                let mut full = Few::one(PathStep::Offset(offset));

                if let Some(owner) = owner
                    && self.under_aligned(owner, offset, field_ty, span)?
                {
                    full.push(PathStep::UnderAligned);
                }

                if deref {
                    full.push(PathStep::Deref);
                }

                full.extend(path);

                return Ok(Some((full, ty, origin)));
            }
        }

        Ok(None)
    }

    /// Constant members of a struct type (declared in its body), including through `using`.
    pub fn struct_constant(&mut self, ty: TypeId, name: Sym) -> Result<Option<Vec<EntityId>>> {
        self.struct_constant_in(ty, name, &mut Vec::new())
    }

    /// Whether the struct whose body is `scope` has a `using` field, which is what a lookup in
    /// its body needs to look into. Most structs have none.
    pub(in crate::sema) fn has_using_field(&self, scope: ScopeId) -> bool {
        let ScopeKind::Struct(owner_ty) = self.scope(scope).kind else {
            return false;
        };

        if let Some(order) = self.ty.field_using_order.get(&scope) {
            return !order.is_empty();
        }

        self.ty
            .types
            .as_struct(self.ty.types.repr_struct(owner_ty))
            .and_then(|owner| self.ty.struct_asts.get(&owner))
            .is_some_and(|ast| {
                ast.lit.body.iter().any(|stmt| {
                    matches!(&stmt.kind, ast::StmtKind::Decl(decl)
                        if decl.using && decl.kind == ast::DeclKind::Var)
                })
            })
    }

    /// The constants `name` names in the structs held by the `using` fields of the struct whose
    /// body is `scope`: what a lookup inside that body reaches. Works while the fields are still
    /// being collected, from the `using` fields declared so far.
    pub(in crate::sema) fn using_field_constants(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Result<Option<Vec<EntityId>>> {
        let ScopeKind::Struct(owner_ty) = self.scope(scope).kind else {
            return Ok(None);
        };
        let Some(owner) = self.ty.types.as_struct(self.ty.types.repr_struct(owner_ty)) else {
            return Ok(None);
        };
        let candidates = self
            .ty
            .field_using_order
            .get(&scope)
            .cloned()
            .unwrap_or_else(|| {
                self.ty.struct_asts[&owner]
                    .lit
                    .body
                    .iter()
                    .filter_map(|stmt| match &stmt.kind {
                        ast::StmtKind::Decl(decl)
                            if decl.using && decl.kind == ast::DeclKind::Var =>
                        {
                            Some(FieldUsing::Declaration(scope, decl.clone()))
                        }
                        _ => None,
                    })
                    .collect()
            });
        // Made at the first candidate that names something: most lookups never get there.
        let mut searched: Option<Vec<StructId>> = None;

        for candidate in candidates {
            let (ty, filter) = match candidate {
                FieldUsing::Declaration(home, decl) => {
                    // A field whose own type is being worked out asks nothing of itself.
                    if self.ty.field_type_pending.contains(&(home, decl.id))
                        || self.ty.field_filter_pending.contains(&(home, decl.id))
                    {
                        continue;
                    }

                    let Ok(ty) = self.resolve_field_decl_type(home, &decl) else {
                        continue;
                    };
                    // A filter is worked out, and its errors reported, where the field is used;
                    // a filter that is not ready or failed names nothing here.
                    let filter = if decl.using_filter().is_some() {
                        match self.ty.field_filter_cache.get(&(home, decl.id)) {
                            Some(filter) => filter.clone(),
                            None => continue,
                        }
                    } else {
                        ast::UsingFilter::None
                    };

                    (ty, filter)
                }
                FieldUsing::Inline(ty, filter) => (ty, filter),
            };
            let Some(target) = crate::sema::using::filter_target(&filter, name) else {
                continue;
            };
            let inner = self.ty.types.pointee(ty).unwrap_or(ty);

            let searched = searched.get_or_insert_with(|| vec![owner]);

            if let Some(ids) = self.struct_constant_in(inner, target, searched)? {
                return Ok(Some(ids));
            }
        }

        Ok(None)
    }

    /// `struct_constant`, skipping structs already searched (cycles of `using` pointers).
    fn struct_constant_in(
        &mut self,
        ty: TypeId,
        name: Sym,
        searched: &mut Vec<StructId>,
    ) -> Result<Option<Vec<EntityId>>> {
        let ty = self.ty.types.repr_struct(ty);
        let Some(s) = self.ty.types.as_struct(ty) else {
            return Ok(None);
        };

        if searched.contains(&s) {
            return Ok(None);
        }

        searched.push(s);

        if let Some(src) = self.ty.struct_asts.get(&s) {
            let scope = src.scope;

            self.expand_pending(scope)?;

            if let Some(ids) = self.scope_names(scope, name)
                && !ids.is_empty()
            {
                return Ok(Some(ids.to_vec()));
            }
        }

        // Constants of `using` fields are reachable too (`context.default_allocator`). A struct
        // being laid out has no fields yet: a name looked up from its own field types finds
        // only its declared constants.
        // A struct being laid out has no fields yet; its collected members say which are `using`.
        // A struct that writes no `using` field has nothing to collect: its field types, which
        // may need the very name being looked up, stay unresolved.
        let declares_using = self
            .ty
            .struct_asts
            .get(&s)
            .is_none_or(|src| src.using_fields);
        let usings: Vec<TypeId> = if self.ty.types.struct_info(s).layout == LayoutState::Done {
            let fields = &self.ty.types.struct_info(s).fields;
            fields.iter().filter(|f| f.using).map(|f| f.ty).collect()
        } else if !declares_using {
            Vec::new()
        } else {
            match self.struct_members(s)? {
                Some(members) => members
                    .fields
                    .iter()
                    .filter(|f| f.using)
                    .map(|f| f.ty)
                    .collect(),
                None => return Ok(None),
            }
        };

        for field_ty in usings {
            let inner = self.ty.types.pointee(field_ty).unwrap_or(field_ty);

            if let Some(ids) = self.struct_constant_in(inner, name, searched)? {
                return Ok(Some(ids));
            }
        }

        // `using name :: Base(T).{};` stores nothing, but its type's constants are the struct's.
        for base in self.using_constant_bases(s, false) {
            if let Some(ids) = self.struct_constant_in(base, name, searched)? {
                return Ok(Some(ids));
            }
        }

        Ok(None)
    }

    /// Returns whether the type `ty`, or the type it points to, has a member called `name`.
    pub fn type_has_member(&mut self, ty: TypeId, name: Sym) -> Result<bool> {
        let target = self.ty.types.pointee(ty).unwrap_or(ty);

        if let Some(&scope) = self.ty.enum_member_scopes.get(&target) {
            return Ok(self.scope_names(scope, name).is_some_and(|ids| {
                ids.iter()
                    .any(|&id| matches!(self.entity(id).kind, EntityKind::EnumMember { .. }))
            }));
        }

        if let TypeKind::Enum(e) = self.ty.types.kind(target) {
            return Ok(self
                .ty
                .types
                .enum_info(*e)
                .members
                .iter()
                .any(|(n, _)| *n == name)
                || self
                    .ty
                    .enum_borrowed
                    .get(&target)
                    .is_some_and(|names| names.iter().any(|(n, _)| *n == name)));
        }

        if self.struct_constant(target, name)?.is_some() {
            return Ok(true);
        }

        // Whether a member exists needs the struct's declarations, not its storage: laying it out
        // could need the struct asking, when a field type of that one is looked up through a
        // `using g;` of a global of this struct (no_api's `using gpu_context;`).
        if let Some(s) = self.ty.types.as_struct(self.ty.types.repr_struct(target))
            && self.ty.types.struct_info(s).layout != LayoutState::Done
            && self.ty.struct_asts.contains_key(&s)
        {
            if self.struct_members(s)?.is_some() {
                return Ok(self
                    .declared_member_type(target, name, Span::NONE, &mut Vec::new())?
                    .is_some());
            }

            // Its members are being collected: only what is declared so far.
            let src = &self.ty.struct_asts[&s];
            let tag = src.lit.tag.as_ref().map(|t| t.name.name);
            let declared = self
                .ty
                .field_declarations
                .get(&src.scope)
                .is_some_and(|fields| fields.contains_key(&name));

            return Ok(tag == Some(name) || declared);
        }

        Ok(self.find_member(target, name, Span::NONE)?.is_some())
    }

    /// A copy of the `ty` value at `addr` where the type's alignment holds.
    pub fn aligned_copy(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        addr: ir::Val,
        span: Span,
    ) -> Result<ir::Val> {
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let copy = f.b.alloca(size.max(1), align);

        f.b.copy(copy, addr, size);
        Ok(copy)
    }

    pub(in crate::sema) fn mark_under_aligned(&mut self, f: &mut FnCtx, addr: ir::Val) {
        let ptr_bytes = self.options.layout.ptr_bytes();

        f.b.mark_under_aligned(addr, ptr_bytes);
    }

    pub(in crate::sema) fn apply_path(
        &mut self,
        f: &mut FnCtx,
        mut addr: ir::Val,
        path: &[PathStep],
    ) -> ir::Val {
        for step in path {
            addr = match step {
                PathStep::Offset(o) => f.b.ptr_offset(addr, *o),
                PathStep::Deref => f.b.load(Ty::Ptr, addr),
                PathStep::UnderAligned => {
                    self.mark_under_aligned(f, addr);
                    addr
                }
            };
        }

        addr
    }
}
