//! Exporting procedure bodies and headers, and code passed to `#code`.
use std::sync::Arc;

use super::constants::node;
use super::flags::{decl_flags, for_flags, procedure_flags as header_flags, value_flags};
use super::{Exporter, Typechecked};
use crate::builtin_keys::SyntaxKey;
use crate::records::{Field, FieldRef, Item, Record, RecordTag, Records};
use crate::sema::typed::{Place, Unit};
use crate::sema::{Compiler, ProcId, ScopeId, Span, Sym, TypeId, ast, procs};

/// The directives reported to metaprograms as text in `Code_Procedure_Header.flags`.
const REPORTED_DIRECTIVES: [ast::ProcBits; 5] = [
    ast::ProcBits::NO_ABC,
    ast::ProcBits::NO_AOC,
    ast::ProcBits::RUNTIME_SUPPORT,
    ast::ProcBits::TYPE_INFO_NONE,
    ast::ProcBits::CPP_RETURN_TYPE_IS_NON_POD,
];

impl Exporter<'_> {
    /// Whether the body of `resolved` is left out of its header (see `Contents::WithoutBodies`);
    /// if so it is remembered, to be exported if a source can read it later.
    fn omit_body(&mut self, body: &ast::Block, resolved: Option<ProcId>) -> bool {
        let Some(p) = resolved.filter(|_| !self.own) else {
            return false;
        };

        if !self.c.as_deref().is_some_and(|c| c.meta.export.omit_bodies) {
            return false;
        }

        // The structs a body declares are reported with those outside it.
        if self.lists_struct_in(body.stmts.iter().map(Into::into)) {
            return false;
        }

        let scope = self.scope;

        if let Some(c) = self.c.as_deref_mut() {
            c.meta.export.bodiless.push((p, scope));
        }

        true
    }

    /// The block a call of the macro `p` expands to: one declaration per argument of
    /// `header_id`, then the statements of the macro's body, checked in the frame `expansion`.
    pub(super) fn macro_expansion_block(
        &mut self,
        p: ProcId,
        header_id: i64,
        args: &[ast::Arg],
        values: &[i64],
        expansion: Option<Place>,
        passed: &[i64],
    ) -> i64 {
        let Some((lit, written)) = self.c.as_deref().map(|c| {
            let info = c.proc(p);

            (info.lit.clone(), info.generic.unwrap_or(p))
        }) else {
            return 0;
        };
        let Some(body) = lit.body() else {
            return 0;
        };

        // A macro that calls itself is written once: how often it expands is not in its text.
        if self
            .c
            .as_deref()
            .is_some_and(|c| c.meta.export.expanding.contains(&written))
        {
            return 0;
        }

        let mut decls = Vec::new();

        if let Some(FieldRef::List(items)) = self.r.field(header_id, "arguments") {
            for item in items.iter() {
                if let Item::Ref(d) = item {
                    decls.push(d);
                }
            }
        }

        // What a `for` loop passes has no call that spells it out, so the expansion declares
        // it: each parameter, set to what it receives.
        let declared = decls
            .iter_mut()
            .zip(passed)
            .filter_map(|(declaration, &value)| {
                let mut copy = self.r.get(*declaration)?.clone();

                copy.set("expression", Field::Item(Item::Ref(value)));
                *declaration = self.r.add(copy);
                self.r
                    .get_mut(*declaration)?
                    .set("serial", Field::Item(Item::Int(*declaration)));
                Some(*declaration)
            })
            .collect::<Vec<_>>();
        let locals = self.locals.len();
        let bound = self.code_args.len();
        let mut names = Vec::new();

        for &d in &decls {
            if let Some(FieldRef::Str(name)) = self.r.field(d, "name")
                && !name.is_empty()
            {
                let name = Sym::intern(&String::from_utf8_lossy(name));

                self.locals.push((name, d));
                names.push(Some(name));
            } else {
                names.push(None);
            }
        }

        // Each argument is the code its parameter stands for: a `#code` value's contents, or
        // what an enclosing macro's parameter stands for when that is passed on.
        let mut positional = 0;
        let mut bindings = Vec::new();

        for (arg, &value) in args.iter().zip(values) {
            let param = if let Some(n) = arg.name {
                names.iter().flatten().copied().find(|&p| p == n.name)
            } else {
                positional += 1;
                names.get(positional - 1).copied().flatten()
            };
            let code = match &arg.value.kind {
                ast::ExprKind::Ident(name) => self
                    .code_args
                    .iter()
                    .rev()
                    .find(|(bound, _)| bound == name)
                    .map_or(0, |&(_, code)| code),
                ast::ExprKind::Code(..) => match self.r.field(value, "expression") {
                    Some(FieldRef::Ref(inner)) => inner,
                    _ => 0,
                },
                _ => 0,
            };

            if let (Some(param), true) = (param, code != 0) {
                bindings.push((param, code));
            }
        }

        self.code_args.extend(bindings);

        let previous = self.procedure.replace(p);
        let at = self.at;

        // A call nothing checked has no expansion of its own to look in.
        self.at = expansion.or(at);
        let start = self.sub.len();

        if let Some(c) = self.c.as_deref_mut() {
            c.meta.export.expanding.push(written);
        }

        self.note_parameter_records(expansion, lit.header.id, &decls);

        let block = self.block_after(&decls, &body.stmts, 1, body.span);

        self.prepend_to_block(block, &declared);

        if let Some(c) = self.c.as_deref_mut() {
            c.meta.export.expanding.pop();
        }

        // The macro's statements are not checked as part of the body that calls it, so they
        // stay out of its subexpressions, whose nodes all have types.
        self.sub.truncate(start);
        self.at = at;
        self.procedure = previous;
        self.locals.truncate(locals);
        self.code_args.truncate(bound);
        block
    }

    /// Puts `declarations` before the statements and members of `block`.
    fn prepend_to_block(&mut self, block: i64, declarations: &[i64]) {
        if declarations.is_empty() {
            return;
        }

        for list in ["statements", "members"] {
            let mut items: Vec<_> = declarations.iter().map(|&id| Item::Ref(id)).collect();

            if let Some(FieldRef::List(written)) = self.r.field(block, list) {
                items.extend(written.iter());
            }

            if let Some(record) = self.r.get_mut(block) {
                record.set(list, Field::List(items));
            }
        }
    }

    /// The call of a `for_expansion` that the loop `f` runs, with its expansion: 0 for a loop
    /// over an array or a range, and for one nothing checked. `iterable` and `body` are the
    /// records of what the loop is over and of its body.
    pub(super) fn for_expansion_call(
        &mut self,
        f: &ast::For,
        iterable: i64,
        body: i64,
        span: Span,
    ) -> i64 {
        let Some((_, call)) = self.typed_call(f.id) else {
            return 0;
        };
        let header = self.resolved_header(call.callee);
        let Some(name) = self.c.as_deref().map(|c| c.proc(call.callee).name) else {
            return 0;
        };
        let mut code = self.node(
            RecordTag::CodeDirectiveCode,
            node::DIRECTIVE_CODE,
            f.body.span,
        );

        code.ptr("expression", body);
        let code = self.add(code);
        let mut flags = self.literal(span, 1);

        flags
            .int(
                "_s64",
                (i64::from(f.by_pointer) * for_flags::POINTER)
                    | (i64::from(f.reverse) * for_flags::REVERSE),
            )
            .int("value_flags", value_flags::IS_A_NUMBER);
        let flags = self.add(flags);
        let passed = [iterable, code, flags];
        let callee = self.ident(name, None, span);
        let block =
            self.macro_expansion_block(call.callee, header, &[], &[], call.expansion, &passed);
        let written = passed.map(|value| {
            let mut argument = Record::new(RecordTag::CodeArgument);

            argument.ptr("expression", value);
            self.r.add(argument)
        });
        let mut rec = self.node(RecordTag::CodeProcedureCall, node::PROCEDURE_CALL, span);

        rec.ptr("procedure_expression", callee)
            .ptr("resolved_procedure_expression", header)
            .refs("arguments_unsorted", written)
            .refs("arguments_sorted", passed)
            .ptr("macro_expansion_block", block);
        self.add(rec)
    }

    /// Notes that `records`, the declarations of a header's parameters and then of its returns,
    /// declare the variables checking made for them in the frame `place`.
    fn note_parameter_records(
        &mut self,
        place: Option<Place>,
        header: ast::AstId,
        records: &[i64],
    ) {
        let Some(place) = place else {
            return;
        };

        for (index, &record) in records.iter().enumerate() {
            let declared = self
                .c
                .as_deref()
                .and_then(|c| c.meta.typed.declared(place, header, index));

            self.note_declaration(declared, record);
        }
    }

    /// A `Code_Procedure_Body` record for `body`, belonging to header record `header_id`.
    fn body(
        &mut self,
        body: &ast::Block,
        header_id: i64,
        parameters: &[i64],
        proc: Option<ProcId>,
    ) -> i64 {
        // The header's arguments and named returns are in scope in the body.
        let locals = self.locals.len();

        for &declaration in parameters {
            if let Some(FieldRef::Str(name)) = self.r.field(declaration, "name")
                && !name.is_empty()
            {
                let name = Sym::intern(&String::from_utf8_lossy(name));

                self.locals.push((name, declaration));
            }
        }

        if let Some(proc) = proc
            && let Some(id) = self.c.as_deref().map(|c| c.proc(proc).lit.header.id)
        {
            let place = Some(Place::root(Unit::Body(proc)));

            self.note_parameter_records(place, id, parameters);
        }

        let previous = std::mem::replace(&mut self.procedure, proc);
        // A literal written in a body is part of that body's tree.
        let at = self.at;

        if let Some(p) = proc {
            self.at = Some(Place::root(Unit::Body(p)));
        }

        let block = self.block(&body.stmts, 1, body.span);

        self.at = at;
        self.procedure = previous;
        self.locals.truncate(locals);
        let mut rec = self.node(
            RecordTag::CodeProcedureBody,
            node::PROCEDURE_BODY,
            body.span,
        );

        let modified = proc
            .zip(self.c.as_deref())
            .is_some_and(|(p, c)| c.meta.export.modified.contains(&p));

        rec.ptr("block", block)
            .ptr("header", header_id)
            .int("body_flags", i64::from(modified));
        let body_id = self.add(rec);

        if let (Some(p), Some(c)) = (proc, self.c.as_deref_mut()) {
            c.meta.export.bodies.insert(body_id, p);
        }

        body_id
    }

    /// A procedure header (and its body). `decl_notes` are the notes of the
    /// declaration naming it: Jai attaches notes after a body to both.
    pub(super) fn proc(
        &mut self,
        lit: &ast::ProcLit,
        decl_notes: &[ast::Note],
        resolved: Option<(ProcId, Option<Arc<procs::Signature>>)>,
        span: Span,
    ) -> i64 {
        self.proc_flagged(lit, decl_notes, resolved, None, span, 0)
    }

    /// A procedure written as a value in the code being exported, `name :: (...) { ... }` or an
    /// anonymous one, typed as checking made it.
    pub(super) fn literal_proc(
        &mut self,
        lit: &ast::ProcLit,
        decl_notes: &[ast::Note],
        name: Option<Sym>,
        known: Option<ProcId>,
        span: Span,
    ) -> i64 {
        let id = self.proc_flagged(lit, decl_notes, None, known, span, 0);

        // A literal nothing resolved is named by its declaration; an anonymous one has no name.
        if let Some(name) = name
            && let Some(record) = self.r.get_mut(id)
            && matches!(record.field("name"), Some(FieldRef::Str(written)) if written.is_empty())
        {
            record.set(
                "name",
                Field::Item(Item::Str(name.as_str().as_bytes().into())),
            );
        }

        id
    }

    /// The header of a procedure type written in a type position (`(int) -> int`): it has no
    /// body and no name, and its `procedure_flags` carry [`header_flags::TYPE_ONLY`].
    pub(super) fn proc_type(&mut self, lit: &ast::ProcLit, span: Span) -> i64 {
        self.proc_flagged(lit, &[], None, None, span, header_flags::TYPE_ONLY)
    }

    /// The reported parameter declarations of a header, and the `Code_Using` of those written
    /// `using`.
    fn proc_parameters(
        &mut self,
        h: &ast::ProcHeader,
        procedure: Option<ProcId>,
        sig: Option<&procs::Signature>,
    ) -> (Vec<i64>, Vec<i64>) {
        let mut arguments = Vec::new();
        let mut usings = Vec::new();
        let mut runtime_index = 0;

        for param in &h.params {
            let mut ty = self.parameter_type(procedure, param, sig, &mut runtime_index);

            // A polymorphic procedure as written has no signature; a parameter whose type is
            // a plain name that the header does not bind has that type all the same.
            if ty.is_none() && sig.is_none() {
                let written = param.ty.as_ref().filter(|_| !param.variadic);

                ty = written.and_then(|written| self.unbound_type(h, written));
            }

            let decl = ast::Decl {
                id: h.id,
                names: param.name.into_iter().collect(),
                kind: ast::DeclKind::Var,
                ty: param.ty.clone(),
                value: param.default.clone().into(),
                using: param.using,
                as_: false,
                backtick: false,
                notes: ast::Notes::new(param.notes.clone()),
                span: param.span,
                rare: None,
            };
            let name = param.name.map_or(Sym::intern(""), |n| n.name);

            self.in_default = param.default.is_some();
            self.default_number = number_literal(param.default.as_ref()).zip(ty);
            let at = self.at;

            if self.in_default
                && let Some(sig) = sig
            {
                self.at = Some(Place::root(Unit::Scope(sig.scope)));
            }

            let arg = self.decl(&decl, name, ty, None, false, 0);

            self.at = at;
            self.in_default = false;
            self.default_number = None;

            if let Some(arg) = self.r.get_mut(arg) {
                let flags = (i64::from(param.baked) * decl_flags::IS_CONSTANT)
                    | (i64::from(param.auto_bake) * decl_flags::AUTO_VALUE_BAKE)
                    | (i64::from(param.discard) * decl_flags::IS_MARKED_AS_DISCARD);

                // Beside what the declaration already says, such as `#scope` modifiers.
                let written = match arg.field("flags") {
                    Some(FieldRef::Int(written)) => written,
                    _ => 0,
                };

                arg.set("flags", Field::Item(Item::Int(written | flags)));
            }

            if param.variadic {
                self.mark_varargs(arg, param);
            }

            arguments.push(arg);

            // `using p: T` parameters are listed again as `Code_Using` of the parameter.
            if param.using {
                let mut ident = self.node(RecordTag::CodeIdent, node::IDENT, param.span);

                ident
                    .str("name", name.as_str().as_bytes())
                    .ptr("resolved_declaration", arg);
                let ident = self.add(ident);
                let (filter_type, filter_expression) = param
                    .using_filter
                    .as_ref()
                    .map_or((0, 0), |filter| self.using_filter(filter));
                let mut using = self.node(RecordTag::CodeUsing, node::USING, param.span);

                using
                    .ptr("expression", ident)
                    .int("filter_type", filter_type)
                    .ptr("filter_expression", filter_expression);

                if let Some(filter) = &param.using_filter {
                    using
                        .str(SyntaxKey::Filter, Self::filter_syntax(filter).as_bytes())
                        .int(
                            SyntaxKey::StaticFilter,
                            if filter_expression == 0 {
                                filter_type
                            } else {
                                0
                            },
                        )
                        .str(
                            SyntaxKey::FilterArguments,
                            Self::filter_arguments(filter).as_bytes(),
                        );
                }

                usings.push(self.add(using));
            }
        }

        (arguments, usings)
    }

    /// The type `written` in the header `h` names, when it is a plain name the header does
    /// not bind.
    fn unbound_type(&mut self, h: &ast::ProcHeader, written: &ast::Expr) -> Option<TypeId> {
        let ast::ExprKind::Ident(name) = written.kind else {
            return None;
        };
        let mut bound = h
            .params
            .iter()
            .any(|p| p.baked && p.name.is_some_and(|n| n.name == name));

        for ty in h.params.iter().filter_map(|p| p.ty.as_ref()) {
            procs::for_poly_binders(ty, &mut |binder| bound |= binder == name);
        }

        if bound {
            None
        } else {
            self.constant_type(name)
        }
    }

    /// The reported return declarations of a header.
    fn proc_returns(&mut self, h: &ast::ProcHeader, sig: Option<&procs::Signature>) -> Vec<i64> {
        let mut returns = Vec::new();

        for (i, ret) in h.returns.iter().enumerate() {
            let ty = match sig {
                Some(sig) => sig.returns.get(i).copied(),
                None => ret
                    .ty
                    .as_ref()
                    .and_then(|written| self.unbound_type(h, written)),
            };
            let decl = ast::Decl {
                id: h.id,
                names: ret.name.into_iter().collect(),
                kind: ast::DeclKind::Var,
                ty: ret.ty.clone(),
                value: ret.default.clone().into(),
                using: false,
                as_: false,
                backtick: false,
                notes: ast::Notes::default(),
                span: ret.span,
                rare: None,
            };
            let name = ret.name.map_or(Sym::intern(""), |n| n.name);
            let declaration = self.decl(&decl, name, ty, None, false, 0);

            self.r
                .get_mut(declaration)
                .unwrap()
                .int(SyntaxKey::ReturnMust, i64::from(ret.must));
            returns.push(declaration);
        }

        returns
    }

    /// `proc`, with the `procedure_flags` bits `extra` set besides the ones the header's own
    /// flags give.
    fn proc_flagged(
        &mut self,
        lit: &ast::ProcLit,
        decl_notes: &[ast::Note],
        resolved: Option<(ProcId, Option<Arc<procs::Signature>>)>,
        // The procedure the literal is, where the caller knows it (`code_of(f)`).
        known: Option<ProcId>,
        span: Span,
        extra: i64,
    ) -> i64 {
        let start = self.sub.len();
        let h = &lit.header;
        // A literal nobody resolved for us may still be a procedure checking made.
        let literal = match &resolved {
            Some(_) => None,
            None => known.or_else(|| {
                let c = self.c.as_deref()?;

                c.literal_proc(self.place()?, h.id)
            }),
        };
        let sig = match &resolved {
            Some((_, sig)) => sig.clone(),
            None => literal.and_then(|p| {
                let c = self.c.as_deref_mut()?;

                if c.proc(p).is_poly {
                    return None;
                }

                c.signature(p, span).ok()
            }),
        };
        let procedure = resolved.as_ref().map(|(p, _)| *p).or(literal);
        // A procedure's body is reported once, by `export_ready_bodies`, when it is lowered; a
        // header that is reached first carries none.
        let deferred = match (&resolved, self.c.as_deref()) {
            (Some((p, _)), Some(c)) => {
                let info = c.proc(*p);

                lit.has_body()
                    && !info.is_poly
                    && !info.is_macro
                    && c.meta.export.exporting_body != Some(*p)
            }
            _ => false,
        };
        let exported_body = lit
            .body()
            .filter(|body| !deferred && !self.omit_body(body, procedure));
        // The names in a body refer to the parameters and returns; without one, they are only
        // for who reads them.
        let lists = |field, written: &mut dyn Iterator<Item = &ast::Expr>| {
            exported_body.is_some()
                || self.follows_or_lists(("Code_Procedure_Header", field), written.map(Into::into))
        };
        let (lists_arguments, lists_returns) = (
            lists(
                "arguments",
                &mut h.params.iter().flat_map(|p| p.ty.iter().chain(&p.default)),
            ) || lists("parameter_usings", &mut std::iter::empty()),
            lists(
                "returns",
                &mut h.returns.iter().flat_map(|r| r.ty.iter().chain(&r.default)),
            ),
        );
        let (arguments, usings) = if lists_arguments {
            self.proc_parameters(h, procedure, sig.as_deref())
        } else {
            (Vec::new(), Vec::new())
        };
        let returns = if lists_returns {
            self.proc_returns(h, sig.as_deref())
        } else {
            Vec::new()
        };

        let notes = crate::sema::decl_notes::merged(&h.notes, decl_notes);

        let notes = if self.follows("Code_Procedure_Header", "notes") {
            self.notes(&notes)
        } else {
            Vec::new()
        };
        let polymorphic = match (resolved.as_ref(), self.c.as_deref()) {
            (Some((p, _)), Some(c)) => c.proc(*p).is_poly,
            _ => h
                .params
                .iter()
                .any(|p| p.baked || p.ty.as_ref().is_some_and(procs::has_poly)),
        };
        // A `$$` parameter is baked for the calls that pass a constant, so the header is no
        // one procedure's.
        let polymorphic = polymorphic || h.params.iter().any(|p| p.auto_bake);
        let flags = procedure_flags(h, polymorphic) | extra;
        // One header record per procedure: calls that resolved to it before it was reported
        // (`resolved_header`) and later ones see the reported header, body included.
        let known = match (&resolved, self.c.as_deref()) {
            (Some((p, _)), Some(c)) => c.meta.export.resolved_headers.get(&(*p, self.own)).copied(),
            _ => None,
        };
        let header_id = known.unwrap_or_else(|| self.r.reserve(RecordTag::CodeProcedureHeader));
        let own = self.own;

        if let (Some((p, _)), Some(c)) = (&resolved, self.c.as_deref_mut()) {
            c.meta.export.resolved_headers.insert((*p, own), header_id);
        }

        let mut body_id = 0;
        let before_body = self.sub.len();

        if deferred {
            let (p, _) = resolved.as_ref().unwrap();
            let scope = self.scope;
            let c = self.c.as_deref_mut().unwrap();

            c.meta.export.schedule_body(*p, header_id, scope);

            // A body already reported stays on its header.
            if let Some(FieldRef::Ref(body)) = self.r.field(header_id, "body_or_null") {
                body_id = body;
            }
        } else if let Some(body) = exported_body {
            body_id = match self.r.field(header_id, "body_or_null") {
                Some(FieldRef::Ref(body)) if body != 0 => body,
                _ => {
                    let parameters = [arguments.as_slice(), &returns].concat();

                    self.body(body, header_id, &parameters, procedure)
                }
            };
        }

        let constants = match procedure {
            Some(p) if self.follows("Code_Procedure_Header", "constants_block") => {
                self.constants_block(p, span)
            }
            _ => 0,
        };
        let source = resolved
            .as_ref()
            .and_then(|(p, _)| self.c.as_deref()?.proc(*p).generic)
            .map(|generic| self.resolved_header(generic));
        let mut rec = self.node(RecordTag::CodeProcedureHeader, node::PROCEDURE_HEADER, span);
        let foreign_name = match h.foreign.as_ref().map(|f| &f.name) {
            Some(ast::ForeignName::Named(n)) => n.as_bytes().to_vec(),
            _ => Vec::new(),
        };
        let name = resolved
            .as_ref()
            .and_then(|(p, _)| Some(self.c.as_deref()?.proc(*p).name.as_str()))
            .unwrap_or("");
        let ty = self.node_type(sig.as_ref().map(|s| s.ty));
        let library = h
            .foreign
            .as_ref()
            .and_then(|foreign| foreign.library)
            .or(h.flags.elsewhere.flatten())
            .map_or(0, |name| self.name_ident(name.name, name.span));
        let modify = self.modify_syntax(&h.modify);
        let mut extra_flags = String::new();

        for bit in REPORTED_DIRECTIVES {
            if h.flags.has(bit) {
                extra_flags.push_str(&format!(" #{}", bit.name()));
            }
        }

        for flag in &h.flags.other {
            extra_flags.push_str(&format!(" #{}", flag.name));
        }

        rec.ptr("constants_block", constants);
        rec.refs("arguments", arguments)
            .refs("parameter_usings", usings)
            .refs("returns", returns)
            .str("name", name.as_bytes())
            .str("foreign_function_name", &foreign_name)
            .ptr("library_identifier", library)
            .refs("modify_directives", modify)
            // `ELSEWHERE` marks `#elsewhere` and `#foreign` alike; this tells them apart.
            .int(
                SyntaxKey::Foreign,
                i64::from(h.foreign.is_some() && h.flags.elsewhere.is_none()),
            )
            .int(
                SyntaxKey::ForeignNamed,
                i64::from(matches!(
                    h.foreign.as_ref().map(|f| &f.name),
                    Some(ast::ForeignName::Named(_))
                )),
            )
            .str(
                SyntaxKey::BuiltinName,
                h.flags.builtin_name.as_deref().unwrap_or("").as_bytes(),
            )
            .str(SyntaxKey::Flags, extra_flags.as_bytes())
            .int(
                SyntaxKey::ProgramExport,
                i64::from(h.flags.program_export.is_some()),
            )
            .int(
                SyntaxKey::ExportNamed,
                i64::from(matches!(h.flags.program_export, Some(Some(_)))),
            )
            .str(
                SyntaxKey::ExportName,
                h.flags
                    .program_export
                    .as_ref()
                    .and_then(|name| name.as_deref())
                    .unwrap_or(&[]),
            )
            .int(
                SyntaxKey::DeprecationNamed,
                i64::from(matches!(h.flags.deprecated, Some(Some(_)))),
            )
            .str(
                "deprecation_string",
                h.flags
                    .deprecated
                    .as_ref()
                    .and_then(|message| message.as_deref())
                    .unwrap_or(&[]),
            )
            .ptr("body_or_null", body_id)
            .ptr("type", ty)
            .int("procedure_flags", flags)
            .refs("notes", notes)
            .int("serial", header_id);

        if let Some(source) = source {
            rec.ptr("polymorph_source_header", source);
        }

        *self.r.get_mut(header_id).unwrap() = rec;
        self.sub.push(header_id);
        let sub = self.sub[start..].to_vec();
        let first_header = match (resolved.as_ref(), self.c.as_deref_mut()) {
            (Some((p, _)), Some(c)) if !own => c.meta.export.reported_headers.insert(*p),
            (None, Some(_)) if !own => false,
            _ => true,
        };

        if first_header {
            // The body is its own group; the header's holds only the header.
            let mut header_sub = sub.clone();

            if body_id != 0 && !own {
                header_sub.drain(before_body - start..header_sub.len() - 1);
            }

            self.out.headers.push((header_id, header_sub));
        }

        // A macro's body is not checked without a call, and a polymorphic procedure's is reported
        // only as its instances' bodies: both are reached through their header's `body_or_null`.
        let expanded = matches!(
            (resolved.as_ref(), self.c.as_deref()),
            (Some((p, _)), Some(c)) if c.proc(*p).is_macro
        );
        let first_body = match (resolved.as_ref(), self.c.as_deref_mut()) {
            (_, Some(_)) if !own && (polymorphic || expanded) => false,
            (Some((p, _)), Some(c)) if !own && body_id != 0 => {
                c.meta.export.scheduled_bodies.insert(*p);
                c.meta.export.reported_bodies.insert(*p)
            }
            (None, Some(_)) if !own => false,
            _ => true,
        };

        if body_id != 0 && first_body {
            self.out.bodies.push((body_id, sub));
        }

        header_id
    }
}

/// Where the literal of a default that is a number, negated or not, is written.
pub(super) fn number_literal(default: Option<&ast::Expr>) -> Option<Span> {
    let mut e = default?;

    while let ast::ExprKind::Unary(ast::UnOp::Neg, operand) = &e.kind {
        e = operand;
    }

    matches!(e.kind, ast::ExprKind::Int(..) | ast::ExprKind::Float(..)).then_some(e.span)
}

pub(super) fn procedure_flags(h: &ast::ProcHeader, polymorphic: bool) -> i64 {
    let f = &h.flags;
    let mut flags = 0;

    // A `#foreign` procedure's body is elsewhere too.
    if f.elsewhere.is_some() || h.foreign.is_some() {
        flags |= header_flags::ELSEWHERE;
    }

    if polymorphic {
        flags |= header_flags::POLYMORPHIC;
    }

    if f.c_call() {
        flags |= header_flags::C_CALL;
    }

    if f.intrinsic() {
        flags |= header_flags::INTRINSIC;
    }

    if f.deprecated.is_some() {
        flags |= header_flags::DEPRECATED;
    }

    if f.no_context() {
        flags |= header_flags::NO_CONTEXT;
    }

    if f.lambda != ast::LambdaKind::None {
        flags |= header_flags::QUICK;
    }

    if f.cpp_method() {
        flags |= header_flags::CPP_METHOD;
    }

    if f.no_call() {
        flags |= header_flags::NO_CALL;
    }

    if f.expand() {
        flags |= header_flags::EXPAND;
    }

    if f.no_debug() {
        flags |= header_flags::NO_DEBUG;
    }

    if f.symmetric() {
        flags |= header_flags::SYMMETRIC;
    }

    if f.other.iter().any(|flag| flag.name.as_str() == "dump") {
        flags |= header_flags::DUMP;
    }

    // `#compile_time` and `#compiler` both make it compile-time only; each also has a mark of its own.
    if f.other
        .iter()
        .any(|flag| flag.name.as_str() == "compile_time")
    {
        flags |= header_flags::COMPILE_TIME_ONLY | header_flags::COMPILE_TIME;
    }

    if f.compiler() {
        flags |= header_flags::COMPILE_TIME_ONLY | header_flags::COMPILER;
    }

    match f.inline {
        ast::CallHintFlag::Inline => flags |= header_flags::INLINE,
        ast::CallHintFlag::NoInline => flags |= header_flags::NO_INLINE,
        ast::CallHintFlag::None => {}
    }

    flags
}

/// Records for a `#code` value outside its compiler (`compiler_get_nodes`): the root node
/// and every node below it.
pub fn export_code(
    r: &mut Records,
    body: &ast::CodeBody,
    sources: &crate::source::SourceMap,
) -> (i64, Vec<i64>) {
    export_code_in(None, ScopeId(0), r, (body, Some(sources.share())), None)
}

/// `export_code`, with names resolved and types filled in by `c` when given: identifiers
/// get `resolved_declaration`, calls `resolved_procedure_expression`, both `type`.
pub(super) fn export_code_in(
    c: Option<&mut Compiler>,
    scope: ScopeId,
    r: &mut Records,
    (body, sources): (&ast::CodeBody, Option<crate::source::SourceMap>),
    code: Option<usize>,
) -> (i64, Vec<i64>) {
    let mut out = Typechecked::default();
    let own = c.is_some();
    let mut ex = Exporter {
        c,
        r,
        scope,
        sub: Vec::new(),
        open_blocks: Vec::new(),
        locals: Vec::new(),
        procedure: None,
        code,
        at: None,
        compound_members: Vec::new(),
        imported_members: Vec::new(),
        unbound_params: 0,
        in_default: false,
        default_number: None,
        code_args: Vec::new(),
        own,
        sources,
        out: &mut out,
    };
    // `code_of(f)`: the literal is `f`'s.
    let named = ex.c.as_deref().and_then(|c| {
        let p = c.code_procedure(code?)?;

        Some((c.proc(p).name, c.proc(p).decl_notes.clone(), p))
    });
    let root = match body {
        ast::CodeBody::Expr(e)
            if let (Some((name, ref notes, p)), ast::ExprKind::Proc(lit)) = (named, &e.kind) =>
        {
            // The body's names and declarations were checked as `f`'s, not as this code's.
            if ex
                .c
                .as_deref()
                .is_some_and(|c| c.meta.typed.has(Unit::Body(p)))
            {
                ex.at = Some(Place::root(Unit::Body(p)));
            }

            ex.literal_proc(lit, notes, Some(name), Some(p), e.span)
        }
        ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => ex.expr(e),
        ast::CodeBody::Stmt(stmt) => match ex.stmt(stmt) {
            Some(id) => id,
            None => ex.block(std::slice::from_ref(stmt), 1, stmt.span),
        },
        ast::CodeBody::Block(b) => ex.block(&b.stmts, 1, b.span),
    };
    let sub = std::mem::take(&mut ex.sub);

    (root, sub)
}
