//! Laying a struct out: offsets, alignment and `using` clashes.
use super::model::{
    CollectedFields, FieldDecl, FieldItem, FieldUsing, LayoutItem, OffsetNode, PathStep,
    StructMembers, StructSource, UsingFilters,
};
use crate::diagnostics::Code;
use crate::ide::{Owner, Recorder};
use crate::sema::err_help;
use crate::sema::using::using_note;
use crate::sema::{
    Arc, Compiler, Diagnostic, HashMap, Result, ScopeId, Span, Sym, TypeId, ast, err, scope,
};
use crate::types::{Field, LayoutState, MAX_SIZE, StructId, TypeKind};

fn solve_offsets(nodes: &[OffsetNode]) -> Result<Vec<u64>> {
    let mut state = vec![0u8; nodes.len()];
    let mut values = vec![0; nodes.len()];
    let mut stack = Vec::new();

    for root in 0..nodes.len() {
        if state[root] == 2 {
            continue;
        }

        stack.push(root);

        while let Some(&at) = stack.last() {
            state[at] = 1;
            let node = nodes[at];
            let base = if let Some(dep) = node.dependency {
                match state[dep] {
                    0 => {
                        stack.push(dep);
                        continue;
                    }
                    1 => {
                        return Err(Box::new(
                            Diagnostic::new(
                                Code::StructCycleFieldLayout,
                                node.span,
                                "the position of these members depends on each other",
                            )
                            .with_note(nodes[dep].span, "this storage offset depends on itself")
                            .with_help("overlay one of the members on a member that does not itself overlay the other"),
                        ));
                    }
                    _ => values[dep],
                }
            } else {
                0u64
            };

            values[at] = base
                .checked_add(node.addend)
                .and_then(|n| n.checked_next_multiple_of(node.align))
                .filter(|&n| n <= MAX_SIZE)
                .ok_or_else(|| {
                    Box::new(Diagnostic::new(
                        Code::StructTooLargeLimit,
                        node.span,
                        format!("struct is too large (the limit is {MAX_SIZE} bytes)"),
                    ))
                })?;
            state[at] = 2;
            stack.pop();
        }
    }

    Ok(values)
}

/// What one name of a `#place`/`#overlay` anchor path refers to, for the editor to link.
#[derive(Clone)]
enum AnchorNote {
    /// A field of the struct being laid out.
    Field {
        name: Sym,
        decl: Span,
        ty: TypeId,
    },
    /// A member of `owner` (a `using` field's type, or the type reached by the path so far).
    Member {
        owner: TypeId,
        name: Sym,
    },
}

impl Compiler {
    /// Lays out struct `s`: its member types, sizes and offsets. Does nothing if it is already laid out. Fails with `StructContainsItselfUse` if the layout needs itself; on any error the layout stays pending.
    pub fn layout_struct(&mut self, s: StructId, span: Span) -> Result<()> {
        self.out.begin_runtime_storage_dependencies();
        let result = self.layout_struct_with_runtime_dependencies(s, span);
        let values = self.out.end_runtime_storage_dependencies()?;

        if result.is_ok() {
            self.finish_runtime_storage_layout(s, &values);

            // Descriptors that pointers to this struct were waiting for.
            if !self.ty.deferred_infos.is_empty() && self.ty.building_infos.is_empty() {
                let _ =
                    self.flush_deferred_infos(span, crate::sema::typeinfo::InfoFlush::AfterLayout);
            }
        }

        result
    }

    fn layout_struct_with_runtime_dependencies(&mut self, s: StructId, span: Span) -> Result<()> {
        // A struct whose members a member query is collecting is as far into its layout as one
        // being laid out.
        let layout = match self.ty.types.struct_info(s).layout {
            LayoutState::Pending if self.ty.members_collecting.contains(&s) => {
                LayoutState::InProgress
            }
            layout => layout,
        };

        match layout {
            LayoutState::Done => return Ok(()),
            LayoutState::InProgress => {
                self.epochs.in_progress_misses += 1;
                let name = self.ty.types.struct_info(s).name;

                return err(
                    Code::StructContainsItselfUse,
                    span,
                    format!("struct `{name}` contains itself (use a pointer)"),
                );
            }
            LayoutState::Pending => {
                if let Some(error) = self.layout_failure(s) {
                    return Err(Box::new(error.clone()));
                }
            }
        }

        self.ty.types.struct_info_mut(s).layout = LayoutState::InProgress;
        let frame = self.ide_enter(Owner::Layout(s));

        crate::stats::STRUCT_LAYOUTS.bump();
        let misses = self.epochs.in_progress_misses;
        let result = self.layout_struct_inner(s);

        self.ide_leave(frame);

        if let Err(error) = &result {
            crate::stats::STRUCT_LAYOUT_FAILURES.bump();
            self.ed.failed(Owner::Layout(s), error);
            self.ty.types.struct_info_mut(s).layout = LayoutState::Pending;

            // A name or module member nothing declares yet fails again until a declaration appears; any other
            // failure is only kept for the editor, which reuses it until something changes. A lookup that
            // may not expand pending items (`lookup_without_expansion`) misses names those items declare,
            // so what it fails on says nothing about the layout once they are expanded. Neither does
            // what it reached while that was being made (`get_type_table()` in the size of a member
            // describes the structs that hold it).
            let may_succeed_later = self.epochs.in_progress_misses != misses;

            if !may_succeed_later
                && (self.ed.counts_scope_changes()
                    || (!self.epochs.lookup_without_expansion
                        && matches!(
                            error.code,
                            Code::UnknownIdentifier | Code::UnknownModuleMember
                        )))
            {
                let epoch = self.layout_failure_epoch(s);

                self.ty.layout_failures.insert(s, (epoch, error.clone()));
            }
        }

        result
    }

    /// Why the layout of struct `s` failed, if nothing that could change that has happened since.
    pub(in crate::sema) fn layout_failure(&self, s: StructId) -> Option<&Diagnostic> {
        let (epoch, error) = self.ty.layout_failures.get(&s)?;

        (*epoch == self.layout_failure_epoch(s)).then_some(error)
    }

    /// The members of struct `s`, collected without laying out its storage if nothing has yet.
    /// `None` while they are being collected (the caller is part of that) or for a struct with
    /// no declaration.
    pub(in crate::sema) fn struct_members(
        &mut self,
        s: StructId,
    ) -> Result<Option<Arc<StructMembers>>> {
        if let Some(members) = self.ty.struct_members.get(&s) {
            return Ok(Some(members.clone()));
        }

        if self.ty.types.struct_info(s).layout != LayoutState::Pending
            || self.ty.members_collecting.contains(&s)
        {
            return Ok(None);
        }

        let Some(src) = self.ty.struct_asts.get(&s).cloned() else {
            return Ok(None);
        };

        self.ty.members_collecting.insert(s);
        let frame = self.ide_enter(Owner::Layout(s));
        let items = self.struct_field_items(&src);

        self.ide_leave(frame);
        self.ty.members_collecting.remove(&s);
        let items = items?;
        let members = Arc::new(StructMembers::of(&items));

        self.ty.struct_members.insert(s, members.clone());
        self.ty.collected_fields.insert(s, CollectedFields(items));
        Ok(Some(members))
    }

    /// The field items layout consumes: those [`Self::struct_members`] already collected, or a
    /// fresh collection. No summary is kept for the fresh one: once laid out, member queries read
    /// the struct's info.
    fn take_field_items(&mut self, s: StructId, src: &StructSource) -> Result<Vec<FieldItem>> {
        if let Some(collected) = self.ty.collected_fields.remove(&s) {
            return Ok(collected.0);
        }

        self.struct_field_items(src)
    }

    /// The members of a struct in declaration order: its fields, aliases and layout directives,
    /// with the field declarations of `using` members resolved.
    fn struct_field_items(&mut self, src: &StructSource) -> Result<Vec<FieldItem>> {
        self.at_instance_depth_of(src.scope, |c| c.collect_field_items(src))
    }

    fn collect_field_items(&mut self, src: &StructSource) -> Result<Vec<FieldItem>> {
        let mut items = Vec::new();

        self.ty.field_types.remove(&src.scope);
        self.ty.field_using_order.remove(&src.scope);

        if let Some(ast::UnionTag {
            name: tag,
            ty,
            value,
        }) = &src.lit.tag
        {
            // `union tag: T { ... }`: the tag field, then an anonymous union of the members.
            let tag_ty = match (ty, value) {
                (Some(ty), _) => self.eval_type(src.scope, ty)?,
                (None, Some(value)) => self.eval_const(src.scope, value, None)?.ty(),
                (None, None) => {
                    return err(Code::InternalError, tag.span, "union tag needs a type");
                }
            };

            // `.A ,, a: int;`: each member's tag value names a member of the tag's enum.
            if self.ed.is_live() {
                for stmt in &src.lit.body {
                    if let ast::StmtKind::Decl(d) = &stmt.kind
                        && let Some(t) = &d.union_tag()
                        && let ast::ExprKind::InferredMember(m) = &t.kind
                    {
                        self.ide_note_member_use(m.span, tag_ty, m.name);
                        self.ide_note_member_ref(m.span, m.name, tag_ty);
                    }
                }
            }

            let mut members = (*src.lit).clone();

            members.id = ast::AstId::fresh();
            members.tag = None;
            members.params = Vec::new();
            members.notes = Vec::new();
            let members = self.new_struct_type(
                Sym::intern("anonymous"),
                Arc::new(members),
                src.scope,
                Vec::new(),
                None,
            );
            let tag_init = value.as_deref().cloned();

            for (name, ty, using, init) in [
                (Some(tag.name), tag_ty, false, tag_init),
                (None, members, true, None),
            ] {
                items.push(FieldItem::Field(FieldDecl {
                    name,
                    ty,
                    using,
                    as_: false,
                    notes: Vec::new(),
                    span: tag.span,
                    init,
                    scope: src.scope,
                    align: None,
                    filter: None,
                }));
            }
        } else {
            self.collect_fields(src.scope, &src.lit.body, &mut items)?;
        }

        for (decl, scope) in &src.extra {
            self.ty.collect_decl_fields(*scope, decl, &mut items)?;
        }

        let mut using_order = Vec::new();

        for item in &mut items {
            match item {
                FieldItem::Declaration(scope, decl) if decl.using => {
                    using_order.push(FieldUsing::Declaration(*scope, decl.clone()));
                }
                FieldItem::Field(d) if d.using => {
                    let filter = match d.filter.as_ref() {
                        Some(filter) => match self.filter_using_entry(
                            d.scope,
                            scope::UsingEntry::Type(d.ty),
                            filter,
                            d.span,
                        )? {
                            scope::UsingEntry::Filtered(_, filter) => (*filter).clone(),
                            _ => filter.clone(),
                        },
                        None => ast::UsingFilter::None,
                    };

                    d.filter = Some(filter.clone());
                    using_order.push(FieldUsing::Inline(d.ty, filter));
                }
                _ => {}
            }
        }

        self.ty.field_using_order.insert(src.scope, using_order);
        let mut typed_items = Vec::with_capacity(items.len());

        for item in items {
            match item {
                FieldItem::Declaration(scope, decl) => {
                    self.resolve_decl_fields(scope, &decl, &mut typed_items)?;
                }
                other => typed_items.push(other),
            }
        }

        Ok(typed_items)
    }

    fn layout_struct_inner(&mut self, s: StructId) -> Result<()> {
        let src = self
            .ty
            .struct_asts
            .get(&s)
            .cloned()
            .expect("struct without source");

        self.check_struct_nesting(src.scope, src.lit.span)?;

        let items = self.take_field_items(s, &src)?;
        let is_union = src.lit.kind == ast::StructKind::Union && src.lit.tag.is_none();
        let no_padding = src.lit.flags.has(ast::StructBits::NO_PADDING);
        let mut fields = Vec::new();
        let mut inits = Vec::new();
        let mut overrides = Vec::new();
        let mut end = 0u64;
        let mut align = 1u64;
        let mut aliases = Vec::new();
        let mut filters = UsingFilters::default();
        let mut sizes = Vec::new();
        let mut layout = Vec::new();
        let mut names = HashMap::default();
        let mut declared_at: HashMap<Sym, Span> = HashMap::default();

        for item in items {
            match item {
                FieldItem::Default(stmt, scope) => overrides.push((stmt, scope)),
                FieldItem::Declaration(..) => unreachable!("field declarations were resolved"),
                FieldItem::Alias(alias) => aliases.push(alias),
                FieldItem::Place(path, names, span) => {
                    layout.push(LayoutItem::Place(path, names, span));
                }
                FieldItem::Overlay(path, names, span) => {
                    layout.push(LayoutItem::Overlay(path, names, span));
                }
                FieldItem::Field(d) => {
                    self.ensure_storage_type(d.ty, d.span)?;
                    let size = self.size_of(d.ty, d.span)?;
                    let a = match d.align {
                        Some(n) if n > 0 => n,
                        _ => self.align_of(d.ty, d.span)?,
                    };

                    align = align.max(a);
                    let index = fields.len();

                    // `_` is a placeholder: it can repeat and is not a name to anchor `#place` on.
                    if let Some(name) = d.name
                        && name.as_str() != "_"
                    {
                        if names.insert(name, index).is_some() {
                            return Err(Box::new(member_declared_twice(
                                name,
                                d.span,
                                declared_at.get(&name).copied(),
                            )));
                        }

                        declared_at.insert(name, d.span);
                    }

                    if d.using
                        && let Some(filter) = d.filter.clone()
                    {
                        let resolved = self.filter_using_entry(
                            d.scope,
                            scope::UsingEntry::Type(d.ty),
                            &filter,
                            d.span,
                        )?;
                        let filter = match resolved {
                            scope::UsingEntry::Filtered(_, filter) => (*filter).clone(),
                            _ => filter,
                        };

                        filters.push(index, filter);
                    }

                    fields.push(Field {
                        name: d.name,
                        ty: d.ty,
                        offset: 0,
                        align: a,
                        using: d.using,
                        as_: d.as_,
                        overlay: false,
                        placed: false,
                        notes: d.notes,
                        span: d.span,
                    });
                    self.pr.callable_fields.remove(&(s, index));

                    if matches!(self.ty.types.kind(d.ty), TypeKind::Proc(_))
                        && let Some(declaration) = d
                            .name
                            .and_then(|name| self.ty.field_declarations.get(&d.scope)?.get(&name))
                            .cloned()
                        && let Some(parameters) = self.callable_expression_parameters(
                            d.scope,
                            declaration.ty.as_ref().or(declaration.value.get()),
                        )?
                    {
                        let parameters =
                            Self::callable_declared_notes(Some(parameters), &declaration.notes)
                                .unwrap();

                        self.pr.callable_fields.insert((s, index), parameters);
                    }

                    sizes.push(size);
                    inits.push((d.init, d.scope));
                    layout.push(LayoutItem::Field(index));
                }
            }
        }

        // Node zero is the initial cursor, nodes 1..=fields.len() are field offsets.
        let zero = OffsetNode {
            dependency: None,
            addend: 0,
            align: 1,
            span: src.lit.span,
        };
        let mut nodes = vec![zero; fields.len() + 1];
        let mut cursor = 0;
        let mut overlay = None;
        let mut overlay_span = src.lit.span;
        let mut placed = false;
        let mut targets: HashMap<Vec<Sym>, (usize, u64, Vec<AnchorNote>)> = HashMap::default();

        for item in layout {
            match item {
                LayoutItem::Field(index) => {
                    let field = &mut fields[index];
                    let overlaid = overlay.take();

                    field.overlay = overlaid.is_some();
                    field.placed = std::mem::take(&mut placed);
                    nodes[index + 1] = OffsetNode {
                        dependency: Some(overlaid.unwrap_or(if is_union {
                            0
                        } else {
                            cursor
                        })),
                        addend: 0,
                        align: if field.overlay || is_union {
                            1
                        } else {
                            field.align
                        },
                        span: field.span,
                    };

                    if !field.overlay && !is_union {
                        cursor = nodes.len();
                        nodes.push(OffsetNode {
                            dependency: Some(index + 1),
                            addend: sizes[index],
                            align: 1,
                            span: field.span,
                        });
                    }
                }
                LayoutItem::Place(ref path, ref name_spans, span)
                | LayoutItem::Overlay(ref path, ref name_spans, span) => {
                    if !targets.contains_key(path) {
                        let target =
                            self.layout_anchor(s, &fields, &filters, &names, path, span)?;

                        targets.insert(path.clone(), target);
                    }

                    let (index, relative, notes) = targets[path].clone();
                    let node = if relative == 0 {
                        index + 1
                    } else {
                        let node = nodes.len();

                        nodes.push(OffsetNode {
                            dependency: Some(index + 1),
                            addend: relative,
                            align: 1,
                            span,
                        });
                        node
                    };

                    for (note, &at) in notes.into_iter().zip(name_spans) {
                        match note {
                            AnchorNote::Field {
                                name,
                                decl,
                                ty,
                            } => self.ide_note_named_field(at, name, decl, ty),
                            AnchorNote::Member {
                                owner,
                                name,
                            } => self.ide_note_member_use(at, owner, name),
                        }
                    }

                    if matches!(item, LayoutItem::Place(..)) {
                        cursor = node;
                        placed = true;
                    } else {
                        overlay = Some(node);
                        overlay_span = span;
                    }
                }
            }
        }

        if overlay.is_some() {
            return err_help(
                Code::StructOverlayNeedsFollowing,
                overlay_span,
                "`#overlay` needs a member after it to share storage with",
                "write the `#overlay(name)` directive directly before the member that overlaps `name`",
            );
        }

        let offsets = solve_offsets(&nodes)?;

        for (index, field) in fields.iter_mut().enumerate() {
            field.offset = offsets[index + 1];
            let extent = field
                .offset
                .checked_add(sizes[index])
                .filter(|&n| n <= MAX_SIZE)
                .ok_or_else(|| {
                    Box::new(Diagnostic::new(
                        Code::StructTooLargeLimit,
                        field.span,
                        format!("struct is too large (the limit is {MAX_SIZE} bytes)"),
                    ))
                })?;

            end = end.max(extent);
        }

        if let Some(a) = &src.lit.flags.align {
            align = self.struct_align(src.scope, a, align, no_padding.then_some(end))?;
        }

        let size = if no_padding {
            end
        } else {
            end.next_multiple_of(align.max(1))
        };

        if size > MAX_SIZE {
            return err(
                Code::StructTooLargeLimit,
                src.lit.span,
                format!("struct is too large (the limit is {MAX_SIZE} bytes)"),
            );
        }

        self.check_using_clashes(&fields, &filters)?;
        let under_aligned_members = self.any_under_aligned(&fields, (align, size), src.lit.span)?;
        let info = self.ty.types.struct_info_mut(s);

        info.fields = fields.into();

        if !filters.is_empty() {
            self.ty.using_filters.insert(s, filters);
        }

        if !aliases.is_empty() {
            self.ty.member_aliases.insert(s, aliases);
        }

        info.size = size;
        info.align = align;
        info.under_aligned_members = under_aligned_members;
        info.layout = LayoutState::Done;
        self.pr.layouts_done += 1;
        self.note_struct_laid_out(s);
        let source = self.ty.struct_asts.get_mut(&s).unwrap();

        source.inits = inits;
        source.overrides = overrides;

        if self.ed.is_live() {
            self.ide_note_layout(s);
        }

        Ok(())
    }

    /// Resolve a storage anchor (a field, or a member path through fields, `a.b`) against all
    /// declarations, without needing outer offsets yet.
    fn layout_anchor(
        &mut self,
        owner: StructId,
        fields: &[Field],
        filters: &UsingFilters,
        names: &HashMap<Sym, usize>,
        path: &[Sym],
        span: Span,
    ) -> Result<(usize, u64, Vec<AnchorNote>)> {
        let (head, rest) = path.split_first().expect("an anchor names a field");
        let (index, mut relative, mut ty, first) =
            self.layout_anchor_head(owner, fields, filters, names, *head, span)?;
        let mut notes = vec![first];

        for &name in rest {
            let Some((steps, member_ty, _)) =
                self.find_promoted_member(vec![(ty, 0, name)], None, span, &mut vec![owner])?
            else {
                return err_help(
                    Code::StructNoFieldNamed,
                    span,
                    format!("no member named `{name}` to anchor on"),
                    "name a member that is declared in this struct or brought in with `using`",
                );
            };

            relative = Self::anchor_offset(relative, &steps, name, span)?;
            notes.push(AnchorNote::Member {
                owner: ty,
                name,
            });
            ty = member_ty;
        }

        Ok((index, relative, notes))
    }

    /// The first field of an anchor: a field of this struct or a name promoted from a `using`
    /// field. Its field index, offset from that field, type, and the name's declaration.
    fn layout_anchor_head(
        &mut self,
        owner: StructId,
        fields: &[Field],
        filters: &UsingFilters,
        names: &HashMap<Sym, usize>,
        name: Sym,
        span: Span,
    ) -> Result<(usize, u64, TypeId, AnchorNote)> {
        if let Some(&index) = names.get(&name) {
            let note = AnchorNote::Field {
                name,
                decl: fields[index].span,
                ty: fields[index].ty,
            };
            return Ok((index, 0, fields[index].ty, note));
        }

        for (index, field) in fields.iter().enumerate().filter(|(_, f)| f.using) {
            let Some(target) = filters.target(index, name) else {
                continue;
            };

            if let Some((steps, ty, _)) = self.find_promoted_member(
                vec![(field.ty, 0, target)],
                None,
                span,
                &mut vec![owner],
            )? {
                let relative = Self::anchor_offset(0, &steps, name, span)?;
                let note = AnchorNote::Member {
                    owner: field.ty,
                    name: target,
                };

                return Ok((index, relative, ty, note));
            }
        }

        err_help(
            Code::StructNoFieldNamed,
            span,
            format!("no field named `{name}` in this struct"),
            "name a member that is declared in this struct or brought in with `using`",
        )
    }

    /// `base` plus the inline offsets of a member path; a pointer step has no inline storage.
    fn anchor_offset(base: u64, steps: &[PathStep], name: Sym, span: Span) -> Result<u64> {
        let mut relative = base;

        for step in steps {
            match *step {
                PathStep::Offset(at) => {
                    relative = relative
                        .checked_add(at)
                        .filter(|&n| n <= MAX_SIZE)
                        .ok_or_else(|| {
                            Box::new(Diagnostic::new(
                                Code::StructTooLargeLimit,
                                span,
                                format!("struct is too large (the limit is {MAX_SIZE} bytes)"),
                            ))
                        })?;
                }
                PathStep::UnderAligned => {}
                PathStep::Deref => {
                    return err_help(
                        Code::StructBehindUsingPointer,
                        span,
                        format!(
                            "`{name}` is reached through a pointer, so it has no place inside this struct"
                        ),
                        "overlay a member stored in the struct itself, not one brought in through a `using` pointer",
                    );
                }
            }
        }

        Ok(relative)
    }

    /// Two `using` members that bring in the same name are an error, as in Jai. A field of the
    /// struct itself may repeat a promoted name (it shadows it). Only field names
    /// are compared; the constants and procedures declared in the members' bodies are not.
    fn check_using_clashes(&mut self, fields: &[Field], filters: &UsingFilters) -> Result<()> {
        if !fields.iter().any(|f| f.using) {
            return Ok(());
        }

        // Where each name came from: its declaration and the `using` member that brought it in.
        // A field of the struct itself may share the name: the direct member shadows the
        // promoted ones.
        let mut seen: HashMap<Sym, (Span, Span)> = HashMap::default();

        for (i, f) in fields.iter().enumerate() {
            if !f.using {
                continue;
            }

            let filter = filters.get(i);
            let mut names = Vec::new();

            if !self.exposed_names(f.ty, filter, &mut Vec::new(), &mut names) {
                continue;
            }

            for (name, declared) in names {
                match seen.get(&name) {
                    Some(&(first, first_using)) if first_using != f.span => {
                        let mut d = Diagnostic::new(
                            Code::StructNameBroughtTwice,
                            declared,
                            format!("the name `{name}` is brought in twice"),
                        )
                        .with_label("declared again here");

                        for (at, text) in [
                            (first, format!("`{name}` is also declared here")),
                            (first_using, using_note(name)),
                            (f.span, using_note(name)),
                        ] {
                            if at != Span::NONE {
                                d = d.with_note(at, text);
                            }
                        }

                        return Err(Box::new(d.with_help(
                            "a `using,only(...)` or `using,except(...)` can leave one of them out",
                        )));
                    }
                    Some(_) => {}
                    None => {
                        seen.insert(name, (declared, f.span));
                    }
                }
            }
        }

        Ok(())
    }

    /// The field names a `using` member of type `ty` brings in (through nested `using`s too),
    /// each with where it is declared. False when they cannot be told: a filter that renames,
    /// or a type not laid out yet.
    fn exposed_names(
        &self,
        ty: TypeId,
        filter: Option<&ast::UsingFilter>,
        searched: &mut Vec<StructId>,
        out: &mut Vec<(Sym, Span)>,
    ) -> bool {
        let ty = self.ty.types.repr_struct(ty);
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);
        let Some(s) = self.ty.types.as_struct(self.ty.types.repr_struct(ty)) else {
            return true;
        };
        let info = self.ty.types.struct_info(s);

        if searched.contains(&s) || info.layout != LayoutState::Done {
            return !searched.is_empty();
        }

        searched.push(s);
        let own_filters = self.ty.using_filters.get(&s);
        let mut names = Vec::new();

        for (i, f) in info.fields.iter().enumerate() {
            names.extend(f.name.map(|name| (name, f.span)));

            if f.using {
                let inner = own_filters.and_then(|l| l.get(i));

                if !self.exposed_names(f.ty, inner, searched, &mut names) {
                    return false;
                }
            }
        }

        match filter {
            None | Some(ast::UsingFilter::None) => {}
            Some(ast::UsingFilter::Only(keep)) => {
                names.retain(|(n, _)| keep.iter().any(|k| k.name == *n));
            }
            Some(ast::UsingFilter::Except(drop)) => {
                names.retain(|(n, _)| drop.iter().all(|k| k.name != *n));
            }
            Some(_) => return false,
        }

        out.extend(names);
        true
    }

    /// The alignment `#align` gives a whole struct: a power of two that is at least `natural`,
    /// the alignment its members need. `unpadded` is the size of a `#no_padding` struct, which
    /// is not rounded up and so has to be a multiple of it already.
    fn struct_align(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        natural: u64,
        unpadded: Option<u64>,
    ) -> Result<u64> {
        let n = self.eval_align(scope, expr)?;
        let refuse = |message| err(Code::StructAlignmentOutRange, expr.span, message);

        if !n.is_power_of_two() {
            return refuse(format!(
                "a struct's alignment must be a power of two, not {n}"
            ));
        }

        if n < natural {
            return refuse(format!(
                "`#align {n}` is below the {natural} the struct's members need; `#align` only raises it"
            ));
        }

        if let Some(size) = unpadded
            && size % n != 0
        {
            return refuse(format!(
                "`#no_padding` leaves the size at {size}, which `#align {n}` would have to round up"
            ));
        }

        Ok(n)
    }

    /// An `#align N` value. Generated bindings use odd values (`#align 9`), so only the range is
    /// checked: it runs from 0 to 4096.
    pub(super) fn eval_align(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<u64> {
        const MAX_ALIGN: i128 = 4096;
        let n = self.eval_int(scope, expr)?;

        if !(0..=MAX_ALIGN).contains(&n) {
            return err(
                Code::StructAlignmentOutRange,
                expr.span,
                format!("alignment {n} is out of range (0 to {MAX_ALIGN})"),
            );
        }

        Ok(n as u64)
    }
}

/// The error for a member `name` declared again at `at`, after `first`.
fn member_declared_twice(name: Sym, at: Span, first: Option<Span>) -> Diagnostic {
    let mut e = Diagnostic::new(
        Code::StructMemberDeclared,
        at,
        format!("member `{name}` is declared more than once"),
    )
    .with_label("declared again here");

    if let Some(first) = first {
        e = e.with_note(first, format!("`{name}` is first declared here"));
    }

    e
}
