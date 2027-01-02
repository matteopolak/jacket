//! Finding in this compile what a stored body names: the units, files, procedures, types and
//! variables, and making the globals a replay needs.
use super::bodies::{FileRef, GlobalRef, NameRef, ProcRef, StoredBody, SymArg};
use super::debug::StoredDebug;
use crate::ir;
use crate::sema::procs::ProcTarget;
use crate::sema::scope::{EntityId, EntityState, Resolved};
use crate::sema::{Compiler, FileId, ModuleId, ProcId, Span, Value};

impl Compiler {
    /// The module of the unit `unit` in this compile, loaded now when an import still waits for it.
    fn find_unit_module(&mut self, unit: &str) -> Option<ModuleId> {
        // The module a unit was last found as is tried first; a unit whose key is still changing
        // (a module that is loading, the program's own) is checked against it again.
        if let Some(&module) = self.pr.unit_modules.get(unit)
            && self.module_unit_key(module).as_deref() == Some(unit)
        {
            return Some(module);
        }

        self.count_use(|u| u.unit_scans += 1);

        let module = (0..self.ns.modules.len())
            .map(|i| ModuleId(i as u32))
            .find(|&m| self.module_unit_key(m).as_deref() == Some(unit))
            .or_else(|| self.load_waiting_unit(unit))?;

        self.pr.unit_modules.insert(unit.to_string(), module);

        Some(module)
    }

    /// The name of `file`: where it is in its unit, or for text a file of a unit inserted, that
    /// file and the text.
    pub(in crate::sema) fn file_ref(&mut self, file: FileId) -> Option<FileRef> {
        if let Some(&scope) = self.ns.file_scopes.get(&file) {
            let (unit, file) = self.scope_unit(scope)?;

            return Some(FileRef::Unit {
                unit,
                file,
            });
        }

        let site = *self.src.insert_sites.get(&file)?;
        let scope = *self.ns.file_scopes.get(&site.file)?;
        let (unit, at) = self.scope_unit(scope)?;
        let text = inserted_text_hash(&self.src.sources.get(file).text);

        Some(FileRef::Inserted {
            unit,
            file: at,
            text,
        })
    }

    /// The file a name stands for in this compile.
    pub(super) fn find_file(&mut self, r: &FileRef) -> Option<FileId> {
        match r {
            FileRef::Unit {
                unit,
                file,
            } => {
                let module = self.find_unit_module(unit)?;

                self.ns.modules[module.0 as usize]
                    .files
                    .get(*file as usize)
                    .copied()
            }
            FileRef::Inserted {
                unit,
                file,
                text,
            } => {
                let module = self.find_unit_module(unit)?;
                let site = *self.ns.modules[module.0 as usize]
                    .files
                    .get(*file as usize)?;

                self.src
                    .insert_sites
                    .iter()
                    .filter(|(_, at)| at.file == site)
                    .map(|(found, _)| *found)
                    .find(|found| inserted_text_hash(&self.src.sources.get(*found).text) == *text)
            }
        }
    }

    /// The procedure a reference names in this compile.
    pub(in crate::sema) fn find_entity(&mut self, r: &NameRef) -> Option<EntityId> {
        let module = self.find_unit_module(&r.unit)?;
        let scope = if r.file == u32::MAX {
            self.ns.modules[module.0 as usize].scope
        } else {
            let file = *self.ns.modules[module.0 as usize]
                .files
                .get(r.file as usize)?;

            *self.ns.file_scopes.get(&file)?
        };

        self.scope_names(scope, crate::intern::Sym::intern(&r.name))?
            .get(r.ordinal as usize)
            .copied()
    }

    /// The procedure a reference names in this compile, made if it is an instance.
    fn find_proc(&mut self, r: &ProcRef, span: Span) -> Option<ProcId> {
        let entity = self.find_entity(&r.at)?;
        let Resolved::Proc(id) = self.resolve_entity(entity).ok()? else {
            return None;
        };
        let Some(args) = &r.args else {
            return Some(id);
        };
        let mut bindings = Vec::new();

        for arg in args {
            let value = match &arg.value {
                SymArg::Type(t) => Value::Type(self.find_type(t)?),
                SymArg::Int(n) => Value::Int(*n),
                SymArg::Bool(b) => Value::Bool(*b),
                SymArg::String(s) => Value::String(s.clone()),
            };

            bindings.push((
                crate::intern::Sym::intern(&arg.name),
                value,
                self.find_type(&arg.ty)?,
            ));
        }

        self.instantiate(id, bindings, span).ok()
    }

    /// The variable a reference names in this compile.
    fn find_var(&mut self, r: &NameRef) -> Option<ir::GlobalId> {
        let entity = self.find_entity(r)?;

        match self.resolve_entity(entity).ok()? {
            Resolved::Global {
                storage: ir::Storage::Data(g),
                ..
            } => Some(g),
            _ => None,
        }
    }

    /// The name of the variable `global` of the unit `module`, found among the names of the
    /// module and its files.
    pub(in crate::sema) fn global_name_ref(
        &mut self,
        module: ModuleId,
        global: ir::GlobalId,
    ) -> Option<NameRef> {
        let m = &self.ns.modules[module.0 as usize];
        let mut scopes = vec![m.scope];

        scopes.extend(
            m.files
                .iter()
                .filter_map(|f| self.ns.file_scopes.get(f).copied()),
        );

        for scope in scopes {
            let found = self.scope_all_names(scope).iter().find_map(|(name, ents)| {
                let at = ents.iter().position(|&e| {
                    matches!(
                        &self.ns.entities[e.0 as usize].state,
                        EntityState::Done(Resolved::Global {
                            storage: ir::Storage::Data(g),
                            ..
                        }) if *g == global
                    )
                })?;

                Some((name.to_string(), at as u32))
            });

            if let Some((name, ordinal)) = found {
                let (unit, file) = self.scope_unit(scope)?;

                return Some(NameRef {
                    unit,
                    file,
                    name,
                    ordinal,
                });
            }
        }

        None
    }

    /// The globals a stored body names, found or made in this compile, in the body's order. A
    /// table is made with its pointers set; the storage of a constant's address is the global
    /// of that constant when an earlier body took its address, and made once otherwise.
    fn replay_globals(
        &mut self,
        stored: &[GlobalRef],
        targets: &[ProcTarget],
        span: Span,
    ) -> Option<Vec<ir::GlobalId>> {
        let mut globals: Vec<Option<ir::GlobalId>> = vec![None; stored.len()];

        for (at, g) in stored.iter().enumerate() {
            globals[at] = match g {
                GlobalRef::Str(bytes) => Some(self.out.string_global(bytes)),
                GlobalRef::Var(name) => Some(self.find_var(name)?),
                GlobalRef::TypeInfo(ty) => {
                    let ty = self.find_type(ty)?;

                    Some(self.type_info_global(ty, span).ok()?)
                }
                GlobalRef::Default(ty) => {
                    let ty = self.find_type(ty)?;

                    Some(self.default_global(ty, span).ok()??)
                }
                GlobalRef::Const(..) => None,
            };
        }

        // A table points at others, which are settled first.
        loop {
            let mut progress = false;

            for (at, g) in stored.iter().enumerate() {
                let GlobalRef::Const(global, ty) = g else {
                    continue;
                };

                if globals[at].is_some() {
                    continue;
                }

                let mut made = global.clone();
                let mut ready = true;

                for reloc in &mut made.relocs {
                    reloc.target = match reloc.target {
                        ir::RelocTarget::Global(t) => {
                            let Some(found) = globals.get(t.0 as usize)? else {
                                ready = false;

                                break;
                            };

                            ir::RelocTarget::Global(*found)
                        }
                        ir::RelocTarget::Func(f) => match targets.get(f.0 as usize)? {
                            ProcTarget::Func(x) => ir::RelocTarget::Func(*x),
                            ProcTarget::Foreign(_) => return None,
                        },
                        ir::RelocTarget::Foreign(f) => match targets.get(f.0 as usize)? {
                            ProcTarget::Foreign(x) => ir::RelocTarget::Foreign(*x),
                            ProcTarget::Func(_) => return None,
                        },
                    };
                }

                if !ready {
                    continue;
                }

                globals[at] = Some(match ty {
                    Some(ty) => {
                        let key = (self.find_type(ty)?, made.init.clone(), made.relocs.clone());

                        if let Some(found) = self.out.const_addr_globals.get(&key).copied() {
                            found
                        } else {
                            let id = self.out.program.add_global(made);

                            self.out.const_addr_globals.insert(key, id);
                            self.effects_const_addr(id);
                            id
                        }
                    }
                    None => self.out.program.add_global(made),
                });
                progress = true;
            }

            if !progress {
                break;
            }
        }

        globals.into_iter().collect()
    }

    /// The function `body` stands for, with the effects of lowering it made again; `None`
    /// when it does not fit this compile, before anything is changed.
    pub(in crate::sema) fn replay_body(
        &mut self,
        id: ProcId,
        body: &StoredBody,
    ) -> Option<ir::Func> {
        if self.context_print()? != body.context {
            return None;
        }

        let mut files = Vec::new();

        for r in &body.files {
            files.push(self.find_file(r)?);
        }

        let mut procs = Vec::new();

        for need in &body.needs {
            let found = self.find_proc(need, self.proc(id).span)?;

            if self.proc_ir_sig(found)? != need.sig {
                return None;
            }

            procs.push(found);
        }

        let mut targets = Vec::new();

        for &found in &procs {
            let span = self.proc(id).span;

            targets.push(self.proc_func(found, span).ok()?);
        }

        let globals = self.replay_globals(&body.globals, &targets, self.proc(id).span)?;

        let mut func = body.func.clone();
        let whole = func.visit_refs(|r| match r {
            ir::Ref::Func(f) => match targets.get(f.0 as usize) {
                Some(ProcTarget::Func(x)) => {
                    *f = *x;
                    true
                }
                _ => false,
            },
            ir::Ref::Foreign(f) => match targets.get(f.0 as usize) {
                Some(ProcTarget::Foreign(x)) => {
                    *f = *x;
                    true
                }
                _ => false,
            },
            ir::Ref::Global(g) => globals.get(g.0 as usize).map(|x| *g = *x).is_some(),
            ir::Ref::File(f) => files.get(*f as usize).map(|x| *f = x.0).is_some(),
        });

        if !whole {
            return None;
        }

        // The name of an instance holds where its types are written, which an edit elsewhere in
        // their file moves.
        func.name = self.proc_display_name(id);

        if let Some(stored) = &body.debug {
            func.debug = Some(Box::new(self.replay_debug(stored, &files)?));
        }

        Some(func)
    }

    /// The debug information `stored` was made from, in this compile.
    fn replay_debug(&mut self, stored: &StoredDebug, files: &[FileId]) -> Option<ir::FuncDebug> {
        let mut types = Vec::new();

        for t in &stored.types {
            types.push(self.find_type(t)?.0);
        }

        Some(ir::FuncDebug {
            name: stored.name.clone(),
            file: files.get(stored.file as usize)?.0,
            line: stored.line,
            result: match stored.result {
                Some(at) => Some(*types.get(at as usize)?),
                None => None,
            },
            scopes: stored
                .scopes
                .iter()
                .map(|&(parent, line, col)| ir::DebugScope {
                    parent,
                    line,
                    col,
                })
                .collect(),
            vars: stored
                .vars
                .iter()
                .map(|v| {
                    Some(ir::DebugVar {
                        name: v.name.clone(),
                        ty: if v.ty == ir::DebugVar::CONTEXT_TYPE {
                            v.ty
                        } else {
                            *types.get(v.ty as usize)?
                        },
                        addr: v.addr,
                        arg: v.arg,
                        indirect: v.indirect,
                        scope: v.scope,
                        lends: v.lends,
                        file: files.get(v.file as usize)?.0,
                        line: v.line,
                        col: v.col,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// A hash of the text an `#insert` made.
fn inserted_text_hash(text: &str) -> u64 {
    std::hash::Hasher::finish(&{
        let mut h = std::hash::DefaultHasher::new();

        std::hash::Hash::hash(text, &mut h);
        h
    })
}
