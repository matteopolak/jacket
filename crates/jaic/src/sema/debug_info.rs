//! Debug information for native builds: what the LLVM backend needs to describe
//! variables, lexical scopes and types to a debugger (`docs/targets/debug-info.md`).
//!
//! Recording is off unless `Options::debug_info` is set (by `jaic`), so the
//! interpreter-only paths pay nothing. Procedures get an `ir::FuncDebug` side table;
//! the referenced types are converted to `ir::DebugType`s once, when the program is
//! about to be written (`collect_debug_types`).
use super::lower::FnCtx;
use super::scope::{EntityKind, ScopeId, ScopeKind};
use super::{Compiler, ProcId};
use crate::ast;
use crate::intern::Sym;
use crate::ir::{self, DebugField, DebugTagValue, DebugTags, DebugType, DebugTypeKind};
use crate::lang_items::PreludeType;
use crate::sema::value::Value;
use crate::source::Span;
use crate::types::{ArrayKind, LayoutState, StructId, TypeId, TypeKind};

impl Compiler {
    /// Whether statements of `file` get positions although the procedure is in another file: a
    /// debugger steps through the text an `#insert` made, which is a source of its own.
    pub(super) fn debugs_virtual(&self, file: crate::source::FileId) -> bool {
        crate::debugger::attached().is_some() && self.src.sources.get(file).is_virtual()
    }

    /// Whether the statement being checked is in a macro's body: the body is another file's text
    /// (a library's, usually) but runs in the caller's frame, so a debugger needs its positions.
    pub(super) fn debugs_macro_body(&self, f: &FnCtx) -> bool {
        !f.macros.is_empty() && crate::debugger::attached().is_some()
    }

    /// Start the debug side table of a procedure body being lowered.
    pub(super) fn begin_func_debug(
        &mut self,
        f: &mut FnCtx,
        id: ProcId,
        span: Span,
        returns: &[TypeId],
    ) {
        if !self.options.debug_info() {
            return;
        }

        let (line, _) = self.src.sources.get(span.file).line_col(span.start);
        let name = self.proc(id).name.to_string();

        f.b.func.debug = Some(Box::new(ir::FuncDebug {
            name,
            file: span.file.0,
            line,
            result: returns.first().map(|t| t.0),
            scopes: vec![ir::DebugScope {
                parent: 0,
                line,
                col: 0,
            }],
            vars: Vec::new(),
        }));
    }

    /// Marks the code of a statement, `span` in `scope`, with its position, for a debugger to
    /// step by and show variables at.
    pub(super) fn debug_statement(&mut self, f: &mut FnCtx, scope: ScopeId, span: Span) {
        if f.b.is_terminated() {
            return;
        }

        let (line, col) = self.src.sources.get(span.file).line_col(span.start);

        if span.file == f.file || self.debugs_virtual(span.file) || self.debugs_macro_body(f) {
            let debug_scope = self.debug_scope(f, scope, line, col);

            f.b.loc(span.file.0, line, col, debug_scope);
            f.debug_opened = None;
        } else if !f.macros.is_empty()
            && let Some((file, caller_line, caller_col, _)) = f.b.last_loc()
        {
            // A macro of another file runs as part of the caller's statement, but what it
            // declares is in scope only here. A failed check's place comes from these marks
            // too, so a build without debug information makes the same ones.
            let debug_scope = self.debug_scope(f, scope, line, col);

            f.b.loc(file, caller_line, caller_col, debug_scope);
            f.debug_opened = None;
        }
    }

    /// The debug scope index of sema scope `scope` in the procedure being lowered,
    /// creating lexical scopes for it and its enclosing blocks as needed. Block and macro
    /// scopes become lexical blocks (a macro's inside its call site's block); the procedure scope and anything outside it is 0.
    pub(super) fn debug_scope(&self, f: &mut FnCtx, scope: ScopeId, line: u32, col: u32) -> u32 {
        let Some(debug) = f.b.func.debug.as_mut() else {
            return 0;
        };
        // Walk out to a scope that already has an index, collecting the new ones.
        let mut chain = Vec::new();
        let mut cur = Some(scope);
        let mut parent = 0;

        while let Some(s) = cur {
            if let Some(&i) = f.debug_scopes.get(&s) {
                parent = i;
                break;
            }

            let info = self.scope(s);

            if !matches!(info.kind, ScopeKind::Block | ScopeKind::Macro) {
                break;
            }

            chain.push(s);
            // An expansion runs in the caller's frame: its block nests in the call site's block,
            // not in the scope the macro was declared in.
            cur = f.debug_macro_callers.get(&s).copied().or(info.parent);
        }

        for s in chain.into_iter().rev() {
            debug.scopes.push(ir::DebugScope {
                parent,
                line,
                col,
            });
            parent = debug.scopes.len() as u32 - 1;
            f.debug_scopes.insert(s, parent);
        }

        parent
    }

    /// The debug scope of a local declared now in `scope`: a block nested in the current one,
    /// which the rest of `scope` then belongs to, so a debugger shows the local only from here
    /// on. Declarations with no statement between them share one.
    fn debug_local_scope(&self, f: &mut FnCtx, scope: ScopeId, line: u32, col: u32) -> u32 {
        let parent = self.debug_scope(f, scope, line, col);

        if f.debug_opened == Some((scope, parent)) {
            return parent;
        }

        let Some(debug) = f.b.func.debug.as_mut() else {
            return parent;
        };

        debug.scopes.push(ir::DebugScope {
            parent,
            line,
            col,
        });
        let opened = debug.scopes.len() as u32 - 1;

        f.debug_scopes.insert(scope, opened);
        f.debug_opened = Some((scope, opened));
        opened
    }

    /// Record a named local variable (or parameter, `arg` > 0) living at `addr`.
    pub(super) fn debug_var(
        &self,
        f: &mut FnCtx,
        scope: ScopeId,
        name: Sym,
        span: Span,
        (ty, addr): (TypeId, ir::Val),
        arg: u32,
    ) {
        if f.b.func.debug.is_none() || name.as_str().starts_with('\0') || name.as_str() == "_" {
            return;
        }

        let (line, col) = self.src.sources.get(span.file).line_col(span.start);
        let scope = if arg > 0 {
            0
        } else {
            self.debug_local_scope(f, scope, line, col)
        };

        if let Some(debug) = f.b.func.debug.as_mut() {
            debug.vars.push(ir::DebugVar {
                name: name.to_string(),
                ty: ty.0,
                addr,
                arg,
                indirect: false,
                scope,
                lends: false,
                file: span.file.0,
                line,
                col,
            });
        }
    }

    /// Notes that a `using` without a filter takes the members of the variable at `addr`.
    pub(super) fn debug_lends(&self, f: &mut FnCtx, addr: ir::Val, filter: &ast::UsingFilter) {
        if matches!(filter, ast::UsingFilter::None)
            && let Some(debug) = f.b.func.debug.as_mut()
            && let Some(var) = debug.vars.iter_mut().rev().find(|v| v.addr == addr)
        {
            var.lends = true;
        }
    }

    /// The variable `context` of a procedure that takes one. It is the running context, so a
    /// `push_context` block shows the context it pushed. Call it once the body is lowered.
    pub(super) fn debug_context(&self, f: &mut FnCtx, span: Span) {
        let Some((addr, indirect)) = f.context_home() else {
            return;
        };

        if let Some(debug) = f.b.func.debug.as_mut() {
            let (line, col) = self.src.sources.get(span.file).line_col(span.start);

            debug.vars.push(ir::DebugVar {
                name: "context".into(),
                ty: ir::DebugVar::CONTEXT_TYPE,
                addr,
                arg: 0,
                indirect,
                scope: 0,
                lends: false,
                file: span.file.0,
                line,
                col,
            });
        }
    }

    /// Gives each `context` variable the program's `Context`. A procedure is lowered before the
    /// `Context` may be complete, and asking for it then would fix its members too early.
    fn type_debug_contexts(&mut self) {
        let Some(context) = self.ty.context_type else {
            return;
        };

        for func in self.out.program.funcs.iter_mut().flatten() {
            if let Some(debug) = func.debug.as_deref_mut() {
                for var in &mut debug.vars {
                    if var.ty == ir::DebugVar::CONTEXT_TYPE {
                        var.ty = context.0;
                    }
                }
            }
        }
    }

    /// `debug_var` for a `Local` entity kind (loop variables are declared as kinds).
    pub(super) fn debug_local_kind(
        &self,
        f: &mut FnCtx,
        scope: ScopeId,
        name: Sym,
        span: Span,
        kind: &EntityKind,
    ) {
        if let EntityKind::Local {
            ty,
            addr,
            ..
        } = kind
        {
            self.debug_var(f, scope, name, span, (*ty, *addr), 0);
        }
    }

    /// Record a program global variable.
    pub(super) fn debug_global(&mut self, global: ir::GlobalId, name: Sym, ty: TypeId, span: Span) {
        if !self.options.debug_info() {
            return;
        }

        let (line, _) = self.src.sources.get(span.file).line_col(span.start);

        self.out.program.debug_globals.push(ir::DebugGlobal {
            global,
            name: name.to_string(),
            ty: ty.0,
            file: span.file.0,
            line,
        });
    }

    /// Describe every type the recorded debug information names (idempotent), and make
    /// sure `Program::file_paths` names every source file.
    pub fn collect_debug_types(&mut self) {
        self.name_source_files();
        self.collect_debug_types_of(None);
    }

    /// Puts the globals in the order they are declared in, file after file by path. They were
    /// recorded as they were made, and a body or a run taken from a cache makes them later than
    /// checking it does, or not, and reads the files in another order.
    pub(super) fn order_debug_globals(&mut self) {
        self.name_source_files();

        let program = &mut self.out.program;
        let mut places = vec![0; program.file_paths.len()];

        for (place, file) in (0..).zip(program.files_by_path(0..places.len() as u32)) {
            places[file as usize] = place;
        }

        let keys = &program.global_keys;

        // The key tells apart those of one line: the instances of a procedure's.
        program.debug_globals.sort_by(|a, b| {
            let place =
                |g: &ir::DebugGlobal| (places[g.file as usize], g.line, keys[g.global.0 as usize]);

            place(a).cmp(&place(b)).then_with(|| a.name.cmp(&b.name))
        });
    }

    /// Describe the types of the variables of the functions marked in `live` (all of them when
    /// `None`) and of every global (idempotent).
    pub(super) fn collect_debug_types_of(&mut self, live: Option<&[bool]>) {
        self.type_debug_contexts();
        let mut pending: Vec<u32> = Vec::new();

        for (i, func) in self.out.program.funcs.iter().enumerate() {
            if live.is_some_and(|live| !live[i]) {
                continue;
            }

            if let Some(debug) = func.as_ref().and_then(|f| f.debug.as_ref()) {
                pending.extend(
                    debug
                        .vars
                        .iter()
                        .map(|v| v.ty)
                        .filter(|&ty| ty != ir::DebugVar::CONTEXT_TYPE),
                );
                pending.extend(debug.result);
            }
        }

        pending.extend(self.out.program.debug_globals.iter().map(|g| g.ty));

        let mut known = std::mem::take(&mut self.out.program.debug_types);

        self.describe_closure(pending, &mut known);
        self.out.program.debug_types = known;
    }

    /// The debug types of `roots` and of every type they are made of, added to `known`.
    pub(crate) fn describe_closure(
        &mut self,
        mut pending: Vec<u32>,
        known: &mut crate::fxhash::HashMap<u32, DebugType>,
    ) {
        while let Some(key) = pending.pop() {
            if known.contains_key(&key) {
                continue;
            }

            let ty = self.describe_debug_type(key);

            if let DebugTypeKind::Struct {
                fields,
                tags,
                ..
            } = &ty.kind
            {
                pending.extend(fields.iter().map(|f| f.ty));
                pending.extend(tags.iter().flat_map(|t| &t.cases).filter_map(|(value, _)| {
                    match value {
                        DebugTagValue::Type(key) => Some(*key),
                        DebugTagValue::Int(_) => None,
                    }
                }));
            }

            pending.extend(ty.scope);

            match ty.kind {
                DebugTypeKind::Pointer(t)
                | DebugTypeKind::Array {
                    elem: t, ..
                }
                | DebugTypeKind::Enum {
                    base: t, ..
                }
                | DebugTypeKind::Typedef(t) => pending.push(t),
                _ => {}
            }

            known.insert(key, ty);
        }
    }

    /// `u8` shown as a character and a pointer to it: real types, made when the first `string`
    /// is described, so a debug consumer reads them like any other.
    fn debug_char_types(&mut self) -> (TypeId, TypeId) {
        if let Some(types) = self.meta.debug_char {
            return types;
        }

        let ch = self.ty.types.new_distinct(crate::types::DistinctInfo {
            name: Sym::intern("u8"),
            base: TypeId::U8,
            isa: false,
            from: Vec::new(),
        });
        let types = (ch, self.ty.types.pointer(ch));

        self.meta.debug_char = Some(types);
        types
    }

    fn describe_debug_type(&mut self, key: u32) -> DebugType {
        let simple = |name: &str, size: u64, kind: DebugTypeKind| DebugType {
            name: name.into(),
            size,
            align: size.max(1),
            kind,
            scope: None,
        };

        if self.meta.debug_char.is_some_and(|(ch, _)| ch.0 == key) {
            return simple("u8", 1, DebugTypeKind::Char);
        }

        let ty = TypeId(key);
        let owner = match self.ty.types.kind(ty) {
            TypeKind::Struct(s) => self.ty.types.struct_info(*s).owner,
            _ => None,
        };
        // A nested struct is named inside its owner; every other name spells nested structs
        // in full, so `[] Entry` of two tables are two names.
        let name = match owner {
            Some(_) => self.ty.types.full_name(ty),
            None => self.ty.types.debug_name(ty),
        };
        // A struct nothing laid out yet, alone or held in an array, is described by its members
        // all the same: what is described must not depend on whether a body happened to need its
        // size. A type that cannot be laid out has no size to give.
        let complete = self.ensure_complete(ty, Span::NONE).is_ok();
        let kind = match self.ty.types.kind(ty).clone() {
            _ if !complete => DebugTypeKind::Void,
            TypeKind::Bool => DebugTypeKind::Bool,
            TypeKind::Int {
                signed, ..
            }
            | TypeKind::WideInt {
                signed,
            } => DebugTypeKind::Int {
                signed,
            },
            TypeKind::Float {
                ..
            }
            | TypeKind::WideFloat(_) => DebugTypeKind::Float,
            TypeKind::Pointer(t) => DebugTypeKind::Pointer(t.0),
            // A `Type` value is the address of its `Type_Info`; without the preload there is
            // no `Type_Info` to point at.
            TypeKind::Type => match self.preload_type(PreludeType::TypeInfo, Span::NONE) {
                Ok(info) => DebugTypeKind::Typedef(self.ty.types.pointer(info).0),
                Err(_) => DebugTypeKind::Typedef(TypeId::VOID_PTR.0),
            },
            TypeKind::Proc(_) | TypeKind::Code | TypeKind::Null => {
                DebugTypeKind::Typedef(TypeId::VOID_PTR.0)
            }
            TypeKind::String => {
                // `data` points at characters, so debuggers print text.
                let (_, text) = self.debug_char_types();
                let fields = self
                    .builtin_members(ty, Span::NONE)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(n, t, offset)| {
                        let t = if n.as_str() == "data" {
                            text
                        } else {
                            t
                        };

                        field(n.as_str(), t.0, offset)
                    })
                    .collect();

                DebugTypeKind::Struct {
                    fields,
                    union: false,
                    tags: None,
                }
            }
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(count),
            } => DebugTypeKind::Array {
                elem: elem.0,
                count,
            },
            TypeKind::Array {
                ..
            }
            | TypeKind::Any => {
                let members = self.builtin_members(ty, Span::NONE).unwrap_or_default();

                DebugTypeKind::Struct {
                    fields: members
                        .into_iter()
                        .map(|(n, t, offset)| field(n.as_str(), t.0, offset))
                        .collect(),
                    union: false,
                    tags: None,
                }
            }
            TypeKind::Struct(s) => {
                let info = self.ty.types.struct_info(s);

                // Still not done: a struct inside its own layout, which only a `#modify` reaches.
                if info.layout == LayoutState::Done {
                    let mut fields = Vec::new();

                    self.debug_members(s, 0, &mut fields);

                    // A member of a struct in a union is not at the start, which only the
                    // description of a struct can say.
                    let union = info.is_union && fields.iter().all(|f| f.offset == 0);
                    let tags = self.debug_tags(s, &fields);

                    DebugTypeKind::Struct {
                        fields,
                        union,
                        tags,
                    }
                } else {
                    DebugTypeKind::Void
                }
            }
            TypeKind::Enum(e) => {
                let info = self.ty.types.enum_info(e);

                DebugTypeKind::Enum {
                    base: info.base.0,
                    members: info
                        .members
                        .iter()
                        .map(|(n, v)| (n.to_string(), *v as i64))
                        .collect(),
                    flags: info.is_flags,
                }
            }
            TypeKind::Distinct(d) => {
                DebugTypeKind::Typedef(self.ty.types.distincts[d.0 as usize].base.0)
            }
            TypeKind::Void
            | TypeKind::CompileTimeOnly
            | TypeKind::Scope
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            } => DebugTypeKind::Void,
        };
        let sized = !matches!(kind, DebugTypeKind::Void);

        DebugType {
            name,
            size: if sized {
                self.ty.types.size_of(ty)
            } else {
                0
            },
            align: if sized {
                self.ty.types.align_of(ty)
            } else {
                1
            },
            kind,
            scope: owner.map(|o| o.0),
        }
    }

    /// The tags of the tagged union `s`, whose members a debugger lists as `members`. `None`
    /// for another struct, and for tags that do not evaluate: type info reports those.
    fn debug_tags(&mut self, s: StructId, members: &[DebugField]) -> Option<Box<DebugTags>> {
        let fields = self.ty.types.struct_info(s).fields.clone();
        let (flat, bindings) = self.tagged_union_members(s, &fields, Span::NONE).ok()?;
        let place = |name: Sym| {
            let at = members.iter().position(|f| &*f.name == name.as_str())?;

            Some(at as u32)
        };
        let tag = place(flat.first()?.name?)?;
        let cases: Vec<(DebugTagValue, u32)> = bindings
            .into_iter()
            .filter_map(|(value, member)| {
                let value = match value {
                    Value::Int(v) => DebugTagValue::Int(v as i64),
                    Value::Type(t) => DebugTagValue::Type(t.0),
                    _ => return None,
                };

                Some((value, place(flat[member].name?)?))
            })
            .collect();

        (!cases.is_empty()).then(|| {
            Box::new(DebugTags {
                tag,
                cases,
            })
        })
    }

    /// The members a debugger lists for the struct at `offset` in the described type. One with
    /// no name (an anonymous struct or union, or `using Some_Type;`) is its own members.
    fn debug_members(&self, s: StructId, offset: u64, out: &mut Vec<DebugField>) {
        for member in self.ty.types.struct_info(s).fields.iter() {
            let at = offset + member.offset;

            match member.name {
                Some(name) => out.push(DebugField {
                    using: member.using,
                    ..field(name.as_str(), member.ty.0, at)
                }),
                None => {
                    if let TypeKind::Struct(inner) = self.ty.types.kind(member.ty) {
                        self.debug_members(*inner, at, out);
                    }
                }
            }
        }
    }
}

fn field(name: &str, ty: u32, offset: u64) -> DebugField {
    DebugField {
        name: name.into(),
        ty,
        offset,
        using: false,
    }
}
