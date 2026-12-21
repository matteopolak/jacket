//! Recording member uses, labels, named fields, polymorphic headers and inferred members.
use super::facts::{IdeKind, IdeName, IdeReceiver, IdeRef, IdeWhat};
use super::owned::Owner;
use crate::ast;
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::sema::Compiler;
use crate::sema::lower::Operand;
use crate::sema::scope::{EntityId, EntityKind, ScopeId};
use crate::sema::value::ProcId;
use crate::sema::value::Value;
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;
use crate::types::{StructId, TypeKind};

impl Compiler {
    /// The members of what is left of the member name that starts at `offset`, by the types
    /// the check recorded for it: those of every instance together.
    pub fn ide_recorded_members(&mut self, file: FileId, offset: u32) -> Option<Vec<IdeName>> {
        let all = self.ed.facts()?.receiver_set_at(file, offset)?;

        Some(self.ide_merged_members(&all))
    }

    /// The members of several receivers of one member name (one per instance of a polymorphic
    /// body, one per call site of a macro). Values, types and modules offer the union.
    /// `Scope` values offer what resolves in every scope, as the name must; a name found in only
    /// some says how many, and follows the rest. Linear in the names of all the receivers.
    pub fn ide_merged_members(&mut self, receivers: &[IdeReceiver]) -> Vec<IdeName> {
        let mut out: Vec<IdeName> = Vec::new();
        let mut seen: HashSet<String> = HashSet::default();
        let mut scopes: HashSet<(ScopeId, u32)> = HashSet::default();
        let mut sites: Vec<(ScopeId, u32)> = Vec::new();

        for &receiver in receivers {
            match receiver {
                IdeReceiver::Scope(scope, horizon) => {
                    if scopes.insert((scope, horizon)) {
                        sites.push((scope, horizon));
                    }
                }
                other => {
                    for name in self.ide_members(other) {
                        if seen.insert(name.name.clone()) {
                            out.push(name);
                        }
                    }
                }
            }
        }

        let total = sites.len();
        // Each name once, with the number of call sites that have it.
        let mut index: HashMap<String, usize> = HashMap::default();
        let mut found: Vec<(IdeName, usize)> = Vec::new();

        for (scope, horizon) in sites {
            for name in self.ide_members(IdeReceiver::Scope(scope, horizon)) {
                if let Some(&at) = index.get(&name.name) {
                    // A name ranks by the innermost scope that declares it at any call site.
                    let kept = &mut found[at].0;

                    if name.near != 0 && (kept.near == 0 || name.near < kept.near) {
                        kept.near = name.near;
                    }

                    found[at].1 += 1;
                } else {
                    index.insert(name.name.clone(), found.len());
                    found.push((name, 1));
                }
            }
        }

        let mut some: Vec<(IdeName, usize)> = Vec::new();

        for (name, count) in found {
            if count == total {
                if seen.insert(name.name.clone()) {
                    out.push(name);
                }
            } else {
                some.push((name, count));
            }
        }

        for (mut name, count) in some {
            if !seen.insert(name.name.clone()) {
                continue;
            }

            let sites = format!("at {count} of {total} call sites");

            name.partial = true;
            name.detail = if name.detail.is_empty() {
                sites
            } else {
                format!("{} ({sites})", name.detail)
            };
            out.push(name);
        }

        out
    }

    /// The type a body written against a constraint sees for a value of type `ty`: the
    /// restriction of the `$T/interface I` or `$T/I` parameter of the polymorphic instance being
    /// checked that `ty` (through pointers) is bound to, and `ty` itself otherwise. Several
    /// instances bind `T` to different types, but the body is written against `I` alone.
    pub(crate) fn ide_constrained_view(&mut self, ty: TypeId) -> TypeId {
        let Some(Owner::Body(inst)) = self.ed.facts().map(|f| f.owner) else {
            return ty;
        };

        self.ide_constrained_view_in(inst, ty)
    }

    /// [`Compiler::ide_constrained_view`] for the polymorphic instance `inst`.
    pub(crate) fn ide_constrained_view_in(&mut self, inst: ProcId, ty: TypeId) -> TypeId {
        let (Some(scope), Some(_)) = (self.proc(inst).bindings, self.proc(inst).generic) else {
            return ty;
        };
        let mut bare = ty;

        while let Some(p) = self.ty.types.pointee(bare) {
            bare = p;
        }

        let header = self.proc(inst).lit.header.clone();
        let mut restrictions: Vec<(Sym, ast::Expr)> = Vec::new();

        for_header_types(&header, &mut |e| {
            if let ast::ExprKind::PolyRestricted {
                name,
                restriction,
                ..
            } = &e.kind
            {
                restrictions.push((*name, (**restriction).clone()));
            }
        });

        for (name, restriction) in restrictions {
            let bound = self.scope_names(scope, name).and_then(|ids| {
                match ids.first().map(|&id| &self.entity(id).kind) {
                    Some(EntityKind::Const {
                        value: Value::Type(t),
                        ..
                    }) => Some(*t),
                    _ => None,
                }
            });

            if bound != Some(bare) {
                continue;
            }

            // A restriction by a polymorphic struct has no single type to write against.
            if matches!(self.ident_poly_struct_expr(scope, &restriction), Ok(None))
                && let Ok(want) = self.eval_type(scope, &restriction)
                && self.ty.types.as_struct(want).is_some()
            {
                return want;
            }
        }

        ty
    }

    /// The polymorphic instance whose parameters and body `scope` is within.
    pub(crate) fn ide_instance_of_scope(&self, scope: ScopeId) -> Option<ProcId> {
        let mut current = Some(scope);

        while let Some(sid) = current {
            let found = (0..self.pr.procs.len() as u32).map(ProcId).find(|&p| {
                let info = self.proc(p);

                info.bindings == Some(sid) && info.generic.is_some()
            });

            if found.is_some() {
                return found;
            }

            current = self.scope(sid).parent;
        }

        None
    }

    /// `b` of `a.b` was checked with `a` being `base`.
    pub(crate) fn ide_note_receiver(&mut self, span: Span, base: &Operand) {
        if matches!(base, Operand::Procs(_)) || !self.ide_wants(span.file) {
            return;
        }

        let mut receivers: Vec<IdeReceiver> = Vec::new();

        match base {
            Operand::Module(m) => receivers.push(IdeReceiver::Module(*m)),
            Operand::Type(t) => receivers.push(IdeReceiver::Type(*t)),
            Operand::Const {
                value: Value::Scope(scope),
                ..
            } => receivers.push(IdeReceiver::Scope(*scope, self.ns.entities.len() as u32)),
            other => {
                let actual = other.ty();
                let viewed = self.ide_constrained_view(actual);

                // The body is written against the constraint, but it may use members that only
                // the instance has (a marker interface declares none of the fields it needs):
                // the constraint's members lead, the instance's follow.
                for ty in [viewed, actual] {
                    let receiver = IdeReceiver::Value(ty);

                    if ty != TypeId::VOID && !receivers.contains(&receiver) {
                        receivers.push(receiver);
                    }
                }
            }
        }

        if let Some(ide) = self.ed.facts_mut() {
            for receiver in receivers {
                ide.note_receiver_set(span, receiver);
            }
        }

        if matches!(base, Operand::Module(_) | Operand::Type(_)) {
            return;
        }

        let ty = base.ty();
        let ty = self.ide_constrained_view(ty);

        if let Some(ide) = self.ed.facts_mut() {
            ide.note_receiver(span, ty);
        }
    }

    /// The name of `name` within declaration `span` (a field's span can cover its type and
    /// initializer).
    pub(super) fn ide_name_span(&self, span: Span, name: Sym) -> Span {
        let text = self.src.sources.snippet(span);
        let word = name.as_str();
        let boundary = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let mut from = 0;

        while let Some(at) = text[from..].find(word) {
            let start = from + at;
            let end = start + word.len();

            if boundary(text[..start].chars().next_back()) && boundary(text[end..].chars().next()) {
                return Span {
                    file: span.file,
                    start: span.start + start as u32,
                    end: span.start + end as u32,
                };
            }

            from = start + 1;
        }

        span
    }

    /// The declaration of the field or enum member `name` of `ty`'s struct or enum, through
    /// pointers and `using` members.
    pub(super) fn ide_member_decl(&self, ty: TypeId, name: Sym) -> Option<Span> {
        let mut ty = ty;

        while let Some(p) = self.ty.types.pointee(ty) {
            ty = p;
        }

        let ty = self.ty.types.repr_struct(ty);

        match self.ty.types.kind(ty) {
            TypeKind::Struct(s) => {
                let (s, field) = self.ide_find_field_decl(*s, name, &mut Vec::new())?;
                let span = self.ty.types.struct_info(s).fields[field].span;

                (span.end > span.start).then(|| self.ide_name_span(span, name))
            }
            TypeKind::Enum(e) => {
                let e = self.ty.types.enum_info(*e).loose_of.map_or(*e, |t| {
                    match self.ty.types.kind(t) {
                        TypeKind::Enum(strict) => *strict,
                        _ => *e,
                    }
                });

                // Recorded as the enum was declared, unless it was made while the editor's
                // facts were set aside (a probe of a call's types): its member entities then.
                self.ed
                    .facts()?
                    .enum_decls
                    .get(&(e, name))
                    .copied()
                    .or_else(|| {
                        let entities = self.ty.enum_member_entities.get(&e)?;

                        let (_, id) = entities.iter().find(|(n, _)| *n == name)?;

                        Some(self.entity(*id).span)
                    })
            }
            _ => None,
        }
    }

    fn ide_find_field_decl(
        &self,
        s: StructId,
        name: Sym,
        searched: &mut Vec<StructId>,
    ) -> Option<(StructId, usize)> {
        if searched.contains(&s) {
            return None;
        }

        searched.push(s);
        let fields = &self.ty.types.struct_info(s).fields;

        if let Some(at) = fields.iter().position(|f| f.name == Some(name)) {
            return Some((s, at));
        }

        let through_using = fields.iter().filter(|f| f.using).find_map(|f| {
            let inner = self.ide_struct_of(f.ty)?;
            self.ide_find_field_decl(inner, name, searched)
        });

        through_using.or_else(|| {
            // `using,only(a, b) field.inner;` names members of a nested field.
            let aliases = self.ty.member_aliases.get(&s)?;

            aliases.iter().find_map(|alias| {
                let old = alias.target_name(name)?;
                let mut inner = s;

                for step in &alias.path {
                    let (owner, at) = self.ide_find_field_decl(inner, *step, &mut Vec::new())?;
                    let ty = self.ty.types.struct_info(owner).fields[at].ty;

                    inner = self.ide_struct_of(ty)?;
                }

                self.ide_find_field_decl(inner, old, searched)
            })
        })
    }

    /// The struct a field of type `ty` holds, through pointers.
    fn ide_struct_of(&self, mut ty: TypeId) -> Option<StructId> {
        while let Some(p) = self.ty.types.pointee(ty) {
            ty = p;
        }

        match *self.ty.types.kind(self.ty.types.repr_struct(ty)) {
            TypeKind::Struct(inner) => Some(inner),
            _ => None,
        }
    }

    /// `name` at `span` named a member of `ty` (a field through `a.name`, `T.{ name = v }`, an
    /// enum member through `Enum.NAME` or `.NAME`).
    pub(crate) fn ide_note_member_use(&mut self, span: Span, ty: TypeId, name: Sym) {
        if !self.ed.is_live() || !self.ide_wants(span.file) {
            return;
        }

        let viewed = self.ide_constrained_view(ty);
        let Some(decl) = self
            .ide_member_decl(viewed, name)
            .or_else(|| self.ide_member_decl(ty, name))
        else {
            return;
        };

        if let Some(ide) = self.ed.facts_mut() {
            ide.member_uses.insert(ide.owner, (span, decl));
        }
    }

    /// The label of `break label` / `continue label`: the loop's name, an entity in `scope`.
    pub(crate) fn ide_note_label(&mut self, scope: ScopeId, label: ast::Ident) {
        if !self.ide_wants(label.span.file) {
            return;
        }

        let Ok(ids) = self.lookup(scope, label.name) else {
            return;
        };
        let &[id] = ids.as_slice() else {
            return;
        };
        let ty = match &self.entity(id).kind {
            EntityKind::Local {
                ty, ..
            }
            | EntityKind::Const {
                ty, ..
            } => *ty,
            _ => return,
        };

        if let Some(ide) = self.ed.facts_mut() {
            ide.push_ref(IdeRef {
                span: label.span,
                what: IdeWhat::Entity(id),
                ty,
                decl: false,
                alias: None,
            });
        }
    }

    /// `name` at `span` names an authored member/parameter declaration at `decl`.
    pub(crate) fn ide_note_named_field(&mut self, span: Span, name: Sym, decl: Span, ty: TypeId) {
        if !self.ide_wants(span.file) {
            return;
        }

        let decl = self.ide_name_span(decl, name);

        if let Some(ide) = self.ed.facts_mut() {
            ide.member_uses.insert(ide.owner, (span, decl));
        }

        self.ide_note_member_ref(span, name, ty);
    }

    /// The name of a procedure type's parameter (`#type (a: int)`), once for each owner
    /// however often it evaluates the type. Each keeps its own note: one that goes (an
    /// instance an edit drops) leaves the others'.
    pub(crate) fn ide_note_param_name(&mut self, span: Span, name: Sym, ty: TypeId) {
        if self.ide_wants(span.file)
            && self.ed.facts_mut().is_some_and(|i| {
                let new = !i.param_names.noted_by(i.owner, &span);

                i.param_names.insert(i.owner, span);
                new
            })
        {
            self.ide_note_named_field(span, name, span, ty);
        }
    }

    /// Named arguments of a successfully selected struct instance. Its bound constants
    /// supply the actual parameter types, including dependent and baked parameters.
    pub(crate) fn ide_note_struct_arguments(&mut self, ty: TypeId, args: &[ast::Arg]) {
        if !self.ed.is_live() {
            return;
        }

        let Some(s) = self.ty.types.as_struct(ty) else {
            return;
        };
        let Some(source) = self.ty.struct_asts.get(&s) else {
            return;
        };
        let (lit, scope) = (source.lit.clone(), source.scope);

        for name in args.iter().filter_map(|a| a.name) {
            let Some(param) = lit
                .params
                .iter()
                .filter_map(|p| p.name)
                .find(|p| p.name == name.name)
            else {
                continue;
            };
            let Some(ids) = self.scope_names(scope, name.name) else {
                continue;
            };
            let [id] = ids.as_slice() else {
                continue;
            };
            let EntityKind::Const {
                ty, ..
            } = self.entity(*id).kind
            else {
                continue;
            };

            self.ide_note_named_field(name.span, name.name, param.span, ty);
        }
    }

    /// `name` at `span` names a member of type `ty` where nothing else records it for hover
    /// (a field of a struct literal).
    pub(crate) fn ide_note_member_ref(&mut self, span: Span, name: Sym, ty: TypeId) {
        if !self.ed.is_live() || !self.ide_wants(span.file) {
            return;
        }

        if let Some(ide) = self.ed.facts_mut() {
            ide.push_ref(IdeRef {
                span,
                what: IdeWhat::Member(name),
                ty,
                decl: false,
                alias: None,
            });
        }
    }

    /// The `$T` binders of a procedure header: each name with the span of the name after the
    /// `$` (its first binder when there are several).
    pub(crate) fn poly_binders(&self, header: &ast::ProcHeader) -> Vec<(Sym, Span)> {
        let mut out: Vec<(Sym, Span)> = Vec::new();

        for_header_types(header, &mut |e| {
            if let ast::ExprKind::PolyVar {
                name, ..
            }
            | ast::ExprKind::PolyRestricted {
                name, ..
            } = &e.kind
                && !out.iter().any(|(n, _)| n == name)
            {
                out.push((*name, self.poly_name_span(e, *name)));
            }
        });
        out
    }

    /// The name of `$T`, `$$T` or `$T/R` at `e`, after its `$`s.
    fn poly_name_span(&self, e: &ast::Expr, name: Sym) -> Span {
        let text = self.ide_snippet(e.span);
        let skip = text.len() - text.trim_start_matches('$').len();
        let start = e.span.start + skip as u32;

        Span {
            file: e.span.file,
            start,
            end: (start + name.as_str().len() as u32).min(e.span.end.max(start)),
        }
    }

    /// The header of a polymorphic procedure was instantiated with `bound` (each `$T` and the
    /// constant it became): its `$T`s and `T`s name those constants, and the name of a
    /// restriction (`$T/Ring`) is looked up in `scope`.
    pub(crate) fn ide_note_poly_header(
        &mut self,
        header: &ast::ProcHeader,
        bound: &[(Sym, EntityId)],
        scope: ScopeId,
    ) {
        if !self.ide_wants(header.span.file) {
            return;
        }

        let mut found: Vec<(Span, Sym, bool)> = Vec::new();

        for_header_types(header, &mut |e| match &e.kind {
            ast::ExprKind::Ident(name) => found.push((e.span, *name, false)),
            ast::ExprKind::PolyVar {
                name, ..
            }
            | ast::ExprKind::PolyRestricted {
                name, ..
            } => found.push((self.poly_name_span(e, *name), *name, true)),
            _ => {}
        });
        let binders = self.poly_binders(header);
        // A name a runtime parameter's bare polymorphic struct type binds to the instance it was
        // given is still the struct where the header writes it.
        let names_binding = |name: Sym| {
            binders.iter().any(|(n, _)| *n == name)
                || header
                    .params
                    .iter()
                    .any(|p| (p.baked || p.auto_bake) && p.name.is_some_and(|n| n.name == name))
        };

        for (span, name, binder) in found {
            let bound_here = bound
                .iter()
                .find(|(n, _)| *n == name)
                .filter(|_| binder || names_binding(name));
            let what = match bound_here {
                Some(&(_, id)) => IdeWhat::Entity(id),
                // Only restrictions and other named types: types the header names elsewhere
                // are recorded when the instance's signature is checked.
                None if !binder => match self.lookup(scope, name) {
                    Ok(ids) if ids.len() == 1 => IdeWhat::Entity(ids[0]),
                    _ => continue,
                },
                None => continue,
            };
            let ty = match &what {
                IdeWhat::Entity(e) => match &self.entity(*e).kind {
                    EntityKind::Const {
                        ty, ..
                    } => *ty,
                    _ => TypeId::TYPE,
                },
                _ => TypeId::TYPE,
            };

            if let Some(ide) = self.ed.facts_mut() {
                ide.push_ref(IdeRef {
                    span,
                    what,
                    ty,
                    decl: false,
                    alias: None,
                });
            }
        }
    }

    /// A polymorphic procedure or macro nothing used is not checked: still name the types
    /// its header mentions.
    pub(crate) fn ide_note_unchecked_header(&mut self, id: ProcId) {
        let p = self.proc(id);

        if p.instances.is_empty() {
            let (header, scope) = (p.lit.header.clone(), p.scope);

            self.ide_note_poly_header(&header, &[], scope);
        }
    }

    /// The enum members an inferred `.NAME` at `offset` can stand for, from the type its
    /// context expected (a variable's declared type, a parameter, the other side of `==`).
    pub fn ide_inferred_members(&mut self, file: FileId, offset: u32) -> Vec<IdeName> {
        let Some(types) = self.ed.facts().and_then(|ide| {
            ide.inferred_expected
                .iter()
                .find(|(s, _)| s.file == file && s.start == offset)
                .map(|(_, t)| t.clone())
        }) else {
            return Vec::new();
        };
        let mut out: Vec<IdeName> = Vec::new();

        for t in types {
            let t = self.ty.types.repr_struct(t);

            if matches!(self.ty.types.kind(t), TypeKind::Enum(_)) {
                for n in self.ide_members(IdeReceiver::Type(t)) {
                    // `.loose` is spelled on the enum's name, never inferred.
                    if n.kind != IdeKind::Field && !out.iter().any(|o| o.name == n.name) {
                        out.push(n);
                    }
                }
            }
        }

        out
    }

    /// The fields of the struct a field name at `offset` in a struct literal belongs to (see
    /// `ide_inferred_members`), `using` fields included.
    pub fn ide_literal_fields(&mut self, file: FileId, offset: u32) -> Vec<IdeName> {
        let Some(types) = self.ed.facts().and_then(|ide| {
            ide.inferred_expected
                .iter()
                .find(|(s, _)| s.file == file && s.start == offset)
                .map(|(_, t)| t.clone())
        }) else {
            return Vec::new();
        };
        let mut out: Vec<IdeName> = Vec::new();

        for t in types {
            let t = self.ty.types.repr_struct(t);

            if !matches!(self.ty.types.kind(t), TypeKind::Struct(_)) {
                continue;
            }

            for n in self.ide_members(IdeReceiver::Value(t)) {
                if n.kind == IdeKind::Field && !out.iter().any(|o| o.name == n.name) {
                    out.push(n);
                }
            }
        }

        out
    }

    /// Of the first `cap` names visible at `offset` of `file` from `scope` that `keep` accepts
    /// (see `ide_visible_matching`), those whose value converts implicitly to a type the
    /// placeholder `.NAME` at `offset + 1` was expected to have (see `ide_inferred_members`);
    /// `None` when no expected type was recorded there, and then no name is looked at.
    pub fn ide_fitting_names(
        &mut self,
        scope: ScopeId,
        file: FileId,
        offset: u32,
        keep: &dyn Fn(&str) -> bool,
        cap: usize,
    ) -> Option<Vec<String>> {
        let expected = self.ed.facts().and_then(|ide| {
            ide.inferred_expected
                .iter()
                .find(|(s, _)| s.file == file && s.start == offset + 1)
                .map(|(_, t)| t.clone())
        })?;
        let names = self.ide_visible_matching(scope, file, offset, keep, cap);

        Some(
            names
                .into_iter()
                .filter(|n| {
                    n.ty.is_some_and(|ty| {
                        expected
                            .iter()
                            .any(|&to| self.implicit_cost(ty, false, to).is_some())
                    })
                })
                .map(|n| n.name)
                .collect(),
        )
    }

    /// A call nothing accepts (typically one being typed, with arguments missing): record the
    /// types its candidates take where an argument is an inferred `.NAME`, so completion can
    /// still list the enum's members.
    pub(crate) fn ide_note_unmatched_inferred(
        &mut self,
        procs: &[ProcId],
        args: &[crate::sema::calls::CallArg],
        span: Span,
    ) {
        if !self.ide_wants(span.file) {
            return;
        }

        for (i, a) in args.iter().enumerate() {
            // The names to record the expected type of: `.NAME`, or the field names of `.{...}`.
            let names: Vec<Span> = match a.expr.as_ref().map(|e| &e.kind) {
                Some(ast::ExprKind::InferredMember(name)) => vec![name.span],
                Some(ast::ExprKind::StructLit {
                    ty: None,
                    fields,
                }) => fields
                    .iter()
                    .filter_map(|f| f.name.map(|n| n.span))
                    .collect(),
                _ => continue,
            };
            let types = self.inferred_argument_types(procs, args, i, span);

            if !types.is_empty() {
                if let Some(ide) = self.ed.facts_mut() {
                    for &name in &names {
                        let seen = ide.inferred_expected.entry(name).or_default();
                        let additions: Vec<_> = types
                            .iter()
                            .copied()
                            .filter(|ty| !seen.contains(ty))
                            .collect();

                        seen.extend(additions);
                    }
                }

                continue;
            }

            for &p in procs {
                if self.proc(p).is_poly {
                    continue;
                }

                let header = self.proc(p).lit.header.clone();
                let at = match a.name {
                    Some(n) => header
                        .params
                        .iter()
                        .position(|q| q.name.map(|x| x.name) == Some(n.name)),
                    None => Some(i),
                };
                let Some(at) = at.filter(|&k| k < header.params.len() && !header.params[k].baked)
                else {
                    continue;
                };
                // Index among the runtime parameters.
                let k = header.params[..at].iter().filter(|q| !q.baked).count();
                let Ok(sig) = self.signature(p, span) else {
                    continue;
                };
                let Some(param) = sig.params.get(k) else {
                    continue;
                };
                let ty = param.ty;

                if let Some(ide) = self.ed.facts_mut() {
                    for &name in &names {
                        let seen = ide.inferred_expected.entry(name).or_default();

                        if !seen.contains(&ty) {
                            seen.push(ty);
                        }
                    }
                }
            }
        }
    }

    /// An enum member's declaration.
    pub(crate) fn ide_note_enum_member(&mut self, e: crate::types::EnumId, name: Sym, span: Span) {
        if !self.ed.is_live() {
            return;
        }

        // Every file's: a use in a recorded file can name a member declared in a module.
        let wanted = self.ide_wants(span.file);

        if let Some(ide) = self.ed.facts_mut() {
            ide.enum_decls.insert((e, name), span);

            if wanted {
                ide.member_uses.insert(ide.owner, (span, span));
            }
        }
    }

    /// A name in the `only` or `except` list of an enum body's `using` at `span` names the member
    /// declared at `declared`: rename and references reach it.
    pub(crate) fn ide_note_enum_filter_name(&mut self, span: Span, declared: Span) {
        if !self.ed.is_live() {
            return;
        }

        let wanted = self.ide_wants(span.file);

        if wanted && let Some(ide) = self.ed.facts_mut() {
            ide.member_uses.insert(ide.owner, (span, declared));
        }
    }

    /// `Poly(args)` with `Poly` at `span` gave the struct `t`.
    pub(super) fn ide_note_instance(&mut self, span: Span, t: TypeId) {
        if let Some(ide) = self.ed.facts_mut() {
            ide.note_instance(span, t);
        }
    }
}

/// Every expression of the parameter and return types of `header`, outermost first.
pub(crate) fn for_header_types(header: &ast::ProcHeader, f: &mut dyn FnMut(&ast::Expr)) {
    fn walk(e: &ast::Expr, f: &mut dyn FnMut(&ast::Expr)) {
        use crate::ast::ExprKind as E;
        f(e);

        match &e.kind {
            E::Unary(_, x) => walk(x, f),
            E::PolyRestricted {
                restriction, ..
            } => walk(restriction, f),
            E::ArrayType {
                size,
                elem,
            } => {
                if let ast::ArraySize::Fixed(n) = size {
                    walk(n, f);
                }

                walk(elem, f);
            }
            E::Call {
                callee,
                args,
                ..
            } => {
                walk(callee, f);

                for a in args {
                    walk(&a.value, f);
                }
            }
            E::ProcType(h) => for_header_types(h, f),
            _ => {}
        }
    }

    for t in header
        .params
        .iter()
        .filter_map(|p| p.ty.as_ref())
        .chain(header.returns.iter().filter_map(|r| r.ty.as_ref()))
    {
        walk(t, f);
    }
}

/// Does a condition mention `OS` or `CPU`?
pub(super) fn names_target(expr: &ast::Expr) -> bool {
    use crate::ast::ExprKind as E;

    match &expr.kind {
        E::Ident(name) => matches!(name.as_str(), "OS" | "CPU"),
        E::Binary(_, a, b) => names_target(a) || names_target(b),
        E::Unary(_, e) => names_target(e),
        _ => false,
    }
}
