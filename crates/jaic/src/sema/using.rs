//! Compile-time using filters and aggregate name maps. Names refer back to the
//! original member; mapping never creates copied runtime fields.
use super::err_help;
use super::scope::{Found, UsingEntry, UsingProvider};
use super::value::Aggregate;
use super::{
    Arc, Compiler, Diagnostic, ModuleId, Result, ScopeId, SourcePath, Span, Sym, TypeId, Value,
    ast, err, ir, scope,
};
use crate::diagnostics::Code;
use crate::types::{ArrayKind, StructId, TypeKind};

/// The note at a `using` that brought `name` into scope.
pub(in crate::sema) fn using_note(name: Sym) -> String {
    format!("`{name}` comes into scope through this `using`")
}

pub(crate) fn filter_target(filter: &ast::UsingFilter, name: Sym) -> Option<Sym> {
    let public_name = public_filter_name(name);

    match filter {
        ast::UsingFilter::Only(names) => {
            names.iter().any(|n| n.name == public_name).then_some(name)
        }
        ast::UsingFilter::Except(names) => {
            names.iter().all(|n| n.name != public_name).then_some(name)
        }
        ast::UsingFilter::Map(pairs) => pairs
            .iter()
            .find(|(new, _)| new.name == name)
            .map(|(_, old)| old.name),
        ast::UsingFilter::None | ast::UsingFilter::NoParameters => Some(name),
        ast::UsingFilter::Computed {
            ..
        } => None,
    }
}

/// Filters use public operator symbols; lookup still uses the original declaration.
/// Translate only operator forms, leaving ordinary names intact.
fn public_filter_name(name: Sym) -> Sym {
    match name.as_str().strip_prefix("operator") {
        Some(
            symbol @ ("+" | "-" | "*" | "/" | "!" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "[]"
            | "[]=" | "*[]"),
        ) => Sym::intern(symbol),
        _ => name,
    }
}

#[expect(
    clippy::unnecessary_box_returns,
    reason = "the diagnostics are boxed because the error type carries them boxed; callers pass them through `Err`"
)]
impl Compiler {
    /// Resolve a computed only/except list once. Mapper calls require an aggregate.
    pub(super) fn resolve_name_filter(
        &mut self,
        scope: ScopeId,
        filter: &ast::UsingFilter,
    ) -> Result<ast::UsingFilter> {
        let ast::UsingFilter::Computed {
            kind,
            expr,
        } = filter
        else {
            return Ok(filter.clone());
        };

        if *kind == ast::UsingFilterKind::Map {
            return err_help(
                Code::EnumBodyInvalid,
                expr.span,
                "`using,map` is not supported in an enum body",
                "bring in names with `using,only(...)` or `using,except(...)`, or declare the members yourself",
            );
        }

        let (value, ty) = self.eval_const_typed(scope, expr)?;
        let names = self
            .filter_strings(&value, ty, expr.span)?
            .into_iter()
            .map(|name| ast::Ident {
                name,
                span: expr.span,
            })
            .collect();

        Ok(match kind {
            ast::UsingFilterKind::Only => ast::UsingFilter::Only(names),
            ast::UsingFilterKind::Except => ast::UsingFilter::Except(names),
            ast::UsingFilterKind::Map => unreachable!(),
        })
    }

    /// Read an independently evaluated array of strings, including frozen views.
    fn filter_strings(&mut self, value: &Value, ty: TypeId, span: Span) -> Result<Vec<Sym>> {
        let TypeKind::Array {
            elem,
            kind,
        } = *self.ty.types.kind(ty)
        else {
            return err(
                Code::UsingFilterInvalid,
                span,
                "a computed using filter must be an array of strings",
            );
        };

        if elem != TypeId::STRING {
            return err(
                Code::UsingFilterInvalid,
                span,
                "a computed using filter must contain strings",
            );
        }

        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let mut image = Aggregate::zeroed(size, span)?;

        self.write_value(&mut image, 0, value, ty, span)?;
        let g = self.out.program.add_global(ir::Global {
            name: "using.names".into(),
            size: size.max(1),
            align,
            init: image.bytes,
            relocs: image.relocs,
            read_only: false,
            export: None,
            section: None,
        });
        let addr = self
            .ct
            .interp
            .global_addr(&self.out.program, g)
            .map_err(|trap| {
                Box::new(self.trap_diagnostic(&trap, "cannot read using filter", Some(span)))
            })?;
        let (count, data) = if let ArrayKind::Fixed(n) = kind {
            (n, addr)
        } else {
            let view = self.ty.types.builtins().view;
            let Some(n) = self.ct.interp.read_u64(addr + view.count) else {
                return err(
                    Code::UsingFilterInvalid,
                    span,
                    "unreadable using filter count",
                );
            };
            let Some(data) = self.ct.interp.read_ptr(addr + view.data) else {
                return err(
                    Code::UsingFilterInvalid,
                    span,
                    "unreadable using filter data",
                );
            };

            (n, data)
        };

        if count > super::value::MAX_IMAGE / self.ty.types.builtins().view.size.max(1) {
            return err(
                Code::UsingFilterInvalid,
                span,
                "using filter array is too large",
            );
        }

        let mut names = Vec::new();

        for i in 0..count {
            let Some(at) = i
                .checked_mul(self.ty.types.builtins().view.size)
                .and_then(|offset| data.checked_add(offset))
            else {
                return err(
                    Code::UsingFilterInvalid,
                    span,
                    "using filter address overflow",
                );
            };
            let Value::String(bytes) = self.read_value(at, TypeId::STRING, span)? else {
                return err(
                    Code::UsingFilterInvalid,
                    span,
                    "using filter element is not a string",
                );
            };
            let text = std::str::from_utf8(&bytes).map_err(|_| {
                Box::new(Diagnostic::new(
                    Code::UsingFilterInvalid,
                    span,
                    "using member name is not UTF-8",
                ))
            })?;

            names.push(Sym::intern(text));
        }

        Ok(names)
    }

    /// A name `only` asks an aggregate for has to be one it has.
    pub(super) fn reject_missing_only_names(
        &mut self,
        ty: TypeId,
        filter: &ast::UsingFilter,
    ) -> Result<()> {
        let ast::UsingFilter::Only(names) = filter else {
            return Ok(());
        };
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        for name in names {
            if !self.type_has_member(ty, name.name)? {
                return err(
                    Code::NoMember,
                    name.span,
                    format!(
                        "type `{}` has no member `{}`",
                        self.ty.types.name(ty),
                        name.name
                    ),
                );
            }
        }

        Ok(())
    }

    pub(super) fn filter_using_entry(
        &mut self,
        scope: ScopeId,
        entry: UsingEntry,
        filter: &ast::UsingFilter,
        span: Span,
    ) -> Result<UsingEntry> {
        if matches!(filter, ast::UsingFilter::None) {
            return Ok(entry);
        }

        self.ide_note_filter_names(&entry, filter);

        let except_parameters;
        let filter = if matches!(filter, ast::UsingFilter::NoParameters) {
            except_parameters = self.except_parameters(&entry, span)?;
            &except_parameters
        } else {
            filter
        };

        if let UsingEntry::Module(m, _) = entry {
            let filter = self.resolve_module_filter(scope, m, filter, span)?;
            return Ok(UsingEntry::Module(m, Some(Arc::new(filter))));
        }

        let filter = if let ast::UsingFilter::Computed {
            kind: ast::UsingFilterKind::Map,
            expr,
        } = filter
        {
            let ty = match &entry {
                UsingEntry::Place {
                    ty, ..
                }
                | UsingEntry::Type(ty) => *ty,
                _ => {
                    return err(
                        Code::UsingFilterInvalid,
                        span,
                        "using mapper requires an aggregate",
                    );
                }
            };
            let ty = self.ty.types.pointee(ty).unwrap_or(ty);

            self.ensure_complete(ty, span)?;
            let names = self.aggregate_using_names(ty)?;
            let mapper = self.eval_const_value(scope, expr)?;

            if !matches!(mapper, Value::Proc(_)) {
                return err_help(
                    Code::UsingFilterInvalid,
                    expr.span,
                    "the `using,map` mapper must be one procedure known at compile time",
                    "name a procedure that takes the member names as `[] string` and renames them in place",
                );
            }

            self.map_member_names(scope, expr, mapper, &names, span)?
        } else {
            let resolved = self.resolve_name_filter(scope, filter)?;

            if let UsingEntry::Place {
                ty, ..
            }
            | UsingEntry::Type(ty) = entry
            {
                self.reject_missing_only_names(ty, &resolved)?;
            }

            resolved
        };
        Ok(UsingEntry::Filtered(Box::new(entry), Arc::new(filter)))
    }

    /// What `using,no_parameters` on `entry` filters out: the parameters of its struct.
    fn except_parameters(&mut self, entry: &UsingEntry, span: Span) -> Result<ast::UsingFilter> {
        let ty = match entry {
            UsingEntry::Place {
                ty, ..
            }
            | UsingEntry::Type(ty) => Some(self.ty.types.pointee(*ty).unwrap_or(*ty)),
            _ => None,
        };
        let Some(s) = ty.and_then(|ty| self.ty.types.as_struct(self.ty.types.repr_struct(ty)))
        else {
            return err(
                Code::UsingFilterInvalid,
                span,
                "`using,no_parameters` needs a struct",
            );
        };
        let names = self.ty.struct_asts.get(&s).map_or_else(Vec::new, |source| {
            source
                .lit
                .params
                .iter()
                .filter_map(|param| param.name)
                .collect()
        });

        Ok(ast::UsingFilter::Except(names))
    }

    /// `resolve_name_filter` for a filter on `module`, where a mapper also sees the
    /// names the module exports.
    pub(super) fn resolve_module_filter(
        &mut self,
        scope: ScopeId,
        module: ModuleId,
        filter: &ast::UsingFilter,
        span: Span,
    ) -> Result<ast::UsingFilter> {
        let ast::UsingFilter::Computed {
            kind: ast::UsingFilterKind::Map,
            expr,
        } = filter
        else {
            let resolved = self.resolve_name_filter(scope, filter)?;

            // A name `only` asks for has to be one the module gives.
            if let ast::UsingFilter::Only(names) = &resolved {
                for name in names {
                    // `"+"` asks for an operator's overloads, which are no member of the module.
                    let spelled = name.name.as_str();

                    if !spelled.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
                        continue;
                    }

                    if matches!(
                        self.module_member_lookup(module, name.name)?,
                        Found::Entities(ids) if ids.is_empty()
                    ) {
                        return Err(Box::new(
                            self.no_module_member(module, name.name, name.span),
                        ));
                    }
                }
            }

            return Ok(resolved);
        };
        // Naming the mapper must not expand the importing module's other pending items: they
        // can need the names this very mapper is about to rename.
        let saved = std::mem::replace(&mut self.epochs.lookup_without_expansion, true);
        let quick = self.eval_const_value(scope, expr);

        self.epochs.lookup_without_expansion = saved;
        let mapper = match quick {
            Ok(mapper) => mapper,
            Err(_) => self.eval_const_value(scope, expr)?,
        };

        if !matches!(mapper, Value::Proc(_)) {
            return err_help(
                Code::UsingFilterInvalid,
                expr.span,
                "the `using,map` mapper must be one procedure known at compile time",
                "name a procedure that takes the member names as `[] string` and renames them in place",
            );
        }

        let mut names = Vec::new();

        self.module_exported_names(module, &mut Vec::new(), &mut names)?;
        names.sort_by_key(|name| name.as_str());
        self.map_member_names(scope, expr, mapper, &names, span)
    }

    /// The names `module` and the modules it re-exports declare for importers.
    fn module_exported_names(
        &mut self,
        module: ModuleId,
        seen: &mut Vec<ModuleId>,
        out: &mut Vec<Sym>,
    ) -> Result<()> {
        if seen.contains(&module) {
            return Ok(());
        }

        seen.push(module);
        let scope = self.ns.modules[module.0 as usize].scope;

        self.expand_pending(scope)?;
        let mut declared: Vec<Sym> = self
            .scope_all_names(scope)
            .iter()
            .filter(|(_, ids)| {
                ids.iter().any(|&id| {
                    let e = self.entity(id);
                    e.exported && !e.file_private
                })
            })
            .map(|(name, _)| *name)
            .collect();

        out.append(&mut declared);

        for index in self.ns.modules[module.0 as usize]
            .exported_using_imports
            .clone()
        {
            if let Some(inner) = self.import_module(scope, index)? {
                self.module_exported_names(inner, seen, out)?;
            }
        }

        Ok(())
    }

    /// Run the compile-time `mapper` over the original `names` and pair each kept
    /// result with the name it replaces; an empty result drops the name.
    fn map_member_names(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        mapper: Value,
        names: &[Sym],
        span: Span,
    ) -> Result<ast::UsingFilter> {
        let module = self.scope(scope).module;
        let map_scope = self.new_scope(scope::ScopeKind::Proc, Some(scope), module, None);
        let proc_ty = if let Value::Proc(p) = mapper {
            self.proc_type(p, span)?
        } else {
            unreachable!()
        };

        self.add_entity(
            map_scope,
            Sym::intern("__using_mapper"),
            expr.span,
            scope::EntityKind::Const {
                value: mapper,
                ty: proc_ty,
            },
            false,
        );
        // A writable array of copied string views is passed to the mapper. The
        // source spelling is solely original member names, never arbitrary code.
        let list = names
            .iter()
            .map(|n| format!("{:?}", n.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        let source = format!(
            "__mapped :: #run (() -> [{}] string {{ __names: [{}] string = .[{list}]; __using_mapper(__names); return __names; }})();",
            names.len(),
            names.len()
        );
        let file = self.src.sources.add(
            SourcePath::virtual_source("using mapper"),
            source.clone().into(),
        );
        let parsed = crate::parser::parse_file(file, &source).map_err(Box::new)?;
        let ast::StmtKind::Decl(decl) = &parsed.stmts[0].kind else {
            unreachable!()
        };
        let result = decl.value.get().unwrap();
        let (value, ty) = match self.eval_const_typed(map_scope, result) {
            Ok(done) => done,
            // The call is written by the compiler, so a mismatch is the mapper's signature.
            Err(error) if error.span.file == file && error.code == Code::CallMismatch => {
                return err_help(
                    Code::UsingFilterInvalid,
                    expr.span,
                    "the `using,map` mapper cannot be called with the member names",
                    "give it one parameter of type `[] string`, as in `rename :: (names: [] string) { ... }`",
                );
            }
            Err(error) => return Err(error),
        };
        let mapped = self.filter_strings(&value, ty, expr.span)?;

        if mapped.len() != names.len() {
            return err(
                Code::UsingFilterInvalid,
                expr.span,
                "using mapper changed the number of member names",
            );
        }

        Ok(ast::UsingFilter::Map(
            mapped
                .into_iter()
                .zip(names)
                .filter(|(new, _)| !new.as_str().is_empty())
                .map(|(new, old)| {
                    (
                        ast::Ident {
                            name: new,
                            span,
                        },
                        ast::Ident {
                            name: *old,
                            span,
                        },
                    )
                })
                .collect(),
        ))
    }

    fn aggregate_using_names(&mut self, ty: TypeId) -> Result<Vec<Sym>> {
        let mut names = Vec::new();

        self.collect_using_names(ty, &mut names, &mut Vec::new())?;
        Ok(names)
    }

    /// The names `using` brings in from `ty`, through `using` members too. A member that is a
    /// pointer (`using parent: *Node`) brings in the pointee's, each type once.
    fn collect_using_names(
        &mut self,
        ty: TypeId,
        names: &mut Vec<Sym>,
        seen: &mut Vec<TypeId>,
    ) -> Result<()> {
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        if seen.contains(&ty) {
            return Ok(());
        }

        seen.push(ty);

        if let TypeKind::Enum(e) = *self.ty.types.kind(ty) {
            names.extend(self.ty.types.enum_info(e).members.iter().map(|(n, _)| *n));
        } else if let Some(s) = self.ty.types.as_struct(self.ty.types.repr_struct(ty)) {
            for field in self.ty.types.struct_info(s).fields.clone().iter() {
                names.extend(field.name);

                if field.using {
                    self.collect_using_names(field.ty, names, seen)?;
                }
            }
        }

        Ok(())
    }

    /// Resolve the exposed name back to its target, preserving storage identity.
    pub(super) fn aggregate_using_member(
        &mut self,
        entry: &UsingEntry,
        name: Sym,
    ) -> Result<Option<(UsingEntry, Sym)>> {
        match entry {
            UsingEntry::Filtered(base, filter) => match filter_target(filter, name) {
                Some(target) => self.aggregate_using_member(base, target),
                None => Ok(None),
            },
            UsingEntry::Place {
                ty, ..
            }
            | UsingEntry::Type(ty) => Ok(self
                .type_has_member(*ty, name)?
                .then(|| (entry.clone(), name))),
            UsingEntry::Module(..) => Ok(None),
        }
    }

    /// Add the `using` entry of a variable to `scope`. Constants and procedures the block
    /// already declared (they are declared before its statements run) may not share a name with
    /// a member the entry brings in.
    ///
    /// `at` is where the `using` is written. The clash is reported at the member's declaration,
    /// which comes after the block's own constant.
    pub(in crate::sema) fn push_variable_using(
        &mut self,
        scope: ScopeId,
        entry: UsingEntry,
        at: Span,
    ) -> Result<()> {
        let mut declared: Vec<(Sym, Span)> = Vec::new();

        for (id, name) in self.declared(scope) {
            if matches!(self.entity(id).kind, scope::EntityKind::Decl { .. })
                || (matches!(self.entity(id).kind, scope::EntityKind::Local { .. })
                    && entry.place_entity() != Some(id))
            {
                declared.push((name, self.entity(id).span));
            }
        }

        for (name, span) in declared {
            if name.as_str() != "_" && self.aggregate_using_member(&entry, name)?.is_some() {
                let member = self.using_member_declaration(&entry, name)?;

                return Err(match member {
                    Some(member) => {
                        self.using_member_clash(name, member, Some(span), Some(at), &entry)
                    }
                    None => self.using_member_clash(name, span, None, Some(at), &entry),
                });
            }
        }

        if let Some(entity) = entry.place_entity() {
            self.scope_mut(scope).using_sites.push((entity, at));
        }

        self.push_using(scope, entry);
        Ok(())
    }

    /// A declaration in the scope that holds a `using` of a variable may not reuse the name of
    /// one of that variable's members: `using o; x := 1;` with `x` a member of `o`. A nested
    /// scope shadows the member as it shadows any outer name.
    pub(in crate::sema) fn reject_using_redeclaration(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<()> {
        if name.as_str() == "_" {
            return Ok(());
        }

        for k in 0..self.scope(scope).usings.len() {
            let entry = self.scope(scope).usings[k].clone();

            if entry.place_entity().is_some()
                && self.aggregate_using_member(&entry, name)?.is_some()
            {
                let member = self.using_member_declaration(&entry, name)?;
                let at = entry.place_entity().and_then(|entity| {
                    let sites = &self.scope(scope).using_sites;

                    sites.iter().find(|(e, _)| *e == entity).map(|&(_, at)| at)
                });

                return Err(self.using_member_clash(name, span, member, at, &entry));
            }
        }

        Ok(())
    }

    /// Where the member `name` that `entry` brings in is declared: a field of the struct, or of
    /// a struct it `using`s in turn. `None` for a member with no field, such as a constant.
    fn using_member_declaration(&mut self, entry: &UsingEntry, name: Sym) -> Result<Option<Span>> {
        let Some((base, target)) = self.aggregate_using_member(entry, name)? else {
            return Ok(None);
        };

        Ok(base
            .member_type()
            .and_then(|ty| self.field_declaration(ty, target, &mut Vec::new())))
    }

    fn field_declaration(
        &self,
        ty: TypeId,
        name: Sym,
        searched: &mut Vec<StructId>,
    ) -> Option<Span> {
        let ty = self.ty.types.repr_struct(ty);
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);
        let s = self.ty.types.as_struct(self.ty.types.repr_struct(ty))?;

        if searched.contains(&s) {
            return None;
        }

        searched.push(s);
        let info = self.ty.types.struct_info(s);

        if let Some(field) = info.fields.iter().find(|f| f.name == Some(name)) {
            return Some(field.span).filter(|&span| span != Span::NONE);
        }

        info.fields
            .iter()
            .filter(|f| f.using)
            .find_map(|f| self.field_declaration(f.ty, name, searched))
    }

    /// The error for declaring `name` twice in a scope, where `using` brings in one of the two.
    /// It stands at `at`, the later declaration; `other` is the earlier one and `using_at` is the
    /// `using` that brought a name in.
    fn using_member_clash(
        &self,
        name: Sym,
        at: Span,
        other: Option<Span>,
        using_at: Option<Span>,
        entry: &UsingEntry,
    ) -> Box<Diagnostic> {
        let mut d = Diagnostic::new(
            Code::AlreadyDeclaredScope,
            at,
            format!("`{name}` is already declared in this scope"),
        )
        .with_label("declared again here");

        if let Some(other) = other.filter(|&span| span != Span::NONE) {
            d = d.with_note(other, format!("`{name}` is also declared here"));
        }

        if let Some(using_at) = using_at.filter(|&span| span != Span::NONE) {
            d = d.with_note(using_at, using_note(name));
        }

        let Some(owner) = entry.place_entity().map(|id| self.entity(id).name) else {
            return Box::new(d);
        };

        Box::new(d.with_help(format!(
            "use another name, or write `{owner}.{name}` for the member"
        )))
    }

    /// The error for using `name` where the `using`s `providers` all bring in that name.
    pub(in crate::sema) fn ambiguous_using_member(
        &self,
        name: Sym,
        span: Span,
        providers: &[UsingProvider],
    ) -> Box<Diagnostic> {
        let variables = providers
            .iter()
            .all(|p| matches!(p, UsingProvider::Variable(_)));
        let message = if variables {
            format!(
                "`{name}` is ambiguous: more than one `using` variable has a member of that name"
            )
        } else {
            format!("`{name}` is ambiguous: more than one `using` brings in that name")
        };
        let mut d = Diagnostic::new(Code::AmbiguousMoreOne, span, message);
        let mut spelled = Vec::new();

        for &provider in providers {
            let owner = match provider {
                UsingProvider::Variable(id) => {
                    let owner = self.entity(id);

                    if owner.span != Span::NONE {
                        d = d.with_note(
                            owner.span,
                            format!("`{}` has a member `{name}`", owner.name),
                        );
                    }

                    owner.name.to_string()
                }
                UsingProvider::Type(ty) => self.ty.types.name(ty),
            };

            spelled.push(format!("`{owner}.{name}`"));
        }

        Box::new(d.with_help(format!("say which one you mean: {}", spelled.join(" or "))))
    }
}
