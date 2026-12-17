//! Lowered library bodies kept for the compiles that follow ([module
//! cache](../../../../../docs/maintainers/compiler/module-cache.md), "Caching beyond the parse").
//!
//! A body is stored with the effects its lowering had: the procedures it needed, in the order it
//! asked for them, and the string literals it made. A compile that finds it asks for the same
//! procedures, makes the same literals and takes the function with its numbers written again,
//! instead of checking the body.
//!
//! Storing fails closed: a body whose lowering did anything that is not one of those effects
//! (it made a procedure or a type, reported something, ran compile-time code, added a global
//! that is not a string) is not stored, and is checked every time.
use std::sync::Arc;

use crate::ir;
use crate::sema::procs::ProcTarget;
use crate::sema::scope::{EntityId, EntityState, Resolved, ScopeKind};
use crate::sema::{Compiler, ModuleId, ProcId, ScopeId, Span, TypeId, Value};
use crate::sema::{FileId, SourcePath};

/// A declaration named by where it is made, not by a number of one compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameRef {
    /// The unit that declares it (`Compiler::unit_cache_key`).
    pub unit: String,
    /// Which of the unit's files declares it, or `u32::MAX` for the unit's own scope.
    pub file: u32,
    pub name: String,
    /// Which of the declarations of that name in that scope it is, in declaration order.
    pub ordinal: u32,
}

/// A type named without the numbers of one compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymType {
    /// A type with no name of its own: `s64`, `string`, `bool`.
    Kind(crate::types::TypeKind),
    Pointer(Box<SymType>),
    Array(Box<SymType>, crate::types::ArrayKind),
    /// A struct, enum or distinct type, by the declaration that names it.
    Named(NameRef),
    /// An instance of a polymorphic struct, by the declaration of the polymorphic struct and
    /// the types it was given.
    Instance(NameRef, Vec<SymType>),
}

/// A value a polymorphic procedure was instantiated with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymArg {
    Type(SymType),
    Int(i128),
    Bool(bool),
    String(Arc<[u8]>),
}

/// One binding of an instance: the name, its value and its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstArg {
    pub name: String,
    pub value: SymArg,
    pub ty: SymType,
}

/// A procedure named by where it is declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcRef {
    /// The procedure, or for an instance the polymorphic procedure it is made from.
    pub at: NameRef,
    /// For an instance: what it was made with, in order.
    pub args: Option<Vec<InstArg>>,
    /// The signature the procedure had, which a procedure found by name must still have.
    pub sig: ir::Sig,
}

/// A global a body names.
#[derive(Clone, Debug)]
pub enum GlobalRef {
    /// A string literal, by its bytes.
    Str(Arc<[u8]>),
    /// Read-only data the body made for itself: a table, an aggregate constant's image. With
    /// a type, it is the static storage of that constant's address, which every body that takes
    /// it shares (`Output::const_addr_globals`), so a replay finds it by what it holds.
    Const(ir::Global, Option<SymType>),
    /// A variable of a unit, by its name.
    Var(NameRef),
    /// The `Type_Info` descriptor of a type, which the compiler builds from the type.
    TypeInfo(SymType),
    /// The image a variable of a type is initialized from, which the compiler builds from the
    /// type's default values.
    Default(SymType),
}

/// A lowered body and what lowering it did.
#[derive(Clone, Debug)]
pub struct StoredBody {
    /// The function. Its function and foreign numbers index `needs`, its global numbers
    /// index `strings` and its file numbers index the files of the body's unit.
    pub func: ir::Func,
    /// The procedures the body asked for, in order.
    pub needs: Vec<ProcRef>,
    /// The globals it names.
    pub globals: Vec<GlobalRef>,
    /// What the compile's context looked like: bodies take its size.
    pub context: u64,
}

/// What a body does while it is lowered, kept by [`Compiler::effects_begin`].
pub(in crate::sema) struct EffectLog {
    pub needs: Vec<ProcId>,
    /// Set when something that this log does not record happened: another body was lowered
    /// inside this one with no log of its own, say.
    pub tainted: bool,
    pub counts: Counts,
    /// How many scopes and globals there were when the log began.
    pub scopes: usize,
    pub globals: usize,
    /// The functions and the compile-time runs of the `#modify` blocks that ran while the body
    /// was lowered. They are code that only ran at compile time: nothing reaches the functions,
    /// and compiled output drops them.
    pub run_funcs: Vec<std::ops::Range<usize>>,
    pub run_executions: u64,
    /// The globals made for the static storage of an aggregate constant's address while the
    /// body was lowered (`Output::const_addr_globals`), which a replay finds again by what they
    /// hold.
    pub addr_globals: Vec<ir::GlobalId>,
    /// What the bodies lowered inside this one (each with a log of its own, which ended in a
    /// stored body) asked for and made: functions and foreign symbols of theirs are not
    /// this body's to account for, and the variables they named were made by resolving a name.
    pub inner_needs: Vec<ProcId>,
    pub inner_vars: Vec<ir::GlobalId>,
}

/// The sizes of what lowering can add to, taken before and after a body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in crate::sema) struct Counts {
    procs: usize,
    types: usize,
    warnings: usize,
    executions: u64,
    foreigns: usize,
    libraries: usize,
    debug_types: usize,
    debug_globals: usize,
    module_asm: usize,
    reset_globals: usize,
    soft_float: usize,
    note_globals: usize,
    const_addrs: usize,
    packs: usize,
    funcs: usize,
}

impl Counts {
    /// Whether nothing was added to but the procedures, types, functions and runs: the rest
    /// (output, libraries, foreign symbols, the data a run registers) is what a replay cannot make.
    pub(in crate::sema) fn same_but_made(&self, other: &Counts) -> bool {
        let mut mine = self.clone();

        mine.procs = other.procs;
        mine.types = other.types;
        mine.funcs = other.funcs;
        mine.executions = other.executions;
        &mine == other
    }
}

impl Counts {
    /// [`Self::same_but_made`], and not the libraries, foreign symbols, variables and constant
    /// addresses that a body lowered meanwhile made: that body's log accounts for them.
    pub(in crate::sema) fn same_but_logged(&self, other: &Counts) -> bool {
        let mut mine = self.clone();

        mine.libraries = other.libraries;
        mine.foreigns = other.foreigns;
        mine.reset_globals = other.reset_globals;
        mine.const_addrs = other.const_addrs;
        mine.same_but_made(other)
    }
}

impl Compiler {
    pub(in crate::sema) fn effect_counts(&self) -> Counts {
        let p = &self.out.program;

        Counts {
            procs: self.pr.procs.len(),
            types: self.ty.types.type_count(),
            warnings: self.diag.warnings.len(),
            executions: self.ct.executions,
            foreigns: p.foreigns.len(),
            libraries: p.libraries.len(),
            debug_types: p.debug_types.len(),
            debug_globals: p.debug_globals.len(),
            module_asm: p.module_asm.len(),
            reset_globals: p.reset_globals.len(),
            soft_float: p.soft_float_routines.len(),
            note_globals: p.note_globals.len(),
            const_addrs: self.out.const_addr_globals.len(),
            packs: self.out.packs.len(),
            funcs: p.funcs.len(),
        }
    }

    /// Starts the log of what the body being lowered does.
    pub(in crate::sema) fn effects_begin(&mut self) {
        let counts = self.effect_counts();

        self.pr.effects.push(EffectLog {
            needs: Vec::new(),
            tainted: false,
            counts,
            scopes: self.ns.scopes.len(),
            globals: self.out.program.globals.len(),
            run_funcs: Vec::new(),
            run_executions: 0,
            addr_globals: Vec::new(),
            inner_needs: Vec::new(),
            inner_vars: Vec::new(),
        });
    }

    /// Records the compile-time code a `#modify` block or a pure `#run` made and ran, between
    /// `before` and now, in every body being lowered (see `effects_run_done`).
    pub(in crate::sema) fn effects_modify_run(&mut self, before: &Counts) {
        let after = self.effect_counts();

        for log in &mut self.pr.effects {
            log.run_funcs.push(before.funcs..after.funcs);
            log.run_executions += after.executions - before.executions;
        }
    }

    /// Records that lowering made the global `g` the static storage of an aggregate constant's
    /// address, in the body being lowered (the innermost: an outer body does not take it). This
    /// is the single point such a global is made at.
    pub(in crate::sema) fn effects_const_addr(&mut self, g: ir::GlobalId) {
        if let Some(log) = self.pr.effects.last_mut() {
            log.addr_globals.push(g);
        }
    }

    /// Records that lowering made the initializer procedure `func` of a type, in every body being
    /// lowered. Whatever asks for the type's descriptor makes it again, and a body that calls it
    /// has it as a need, so it is not a function made another way. This is the single point such
    /// a function is made at.
    pub(in crate::sema) fn effects_type_func(&mut self, func: ir::FuncId) {
        let at = func.0 as usize;

        for log in &mut self.pr.effects {
            log.run_funcs.push(at..at + 1);
        }
    }

    /// Notes that something lowered with no log of its own happened inside the bodies being
    /// lowered, which none of them can then vouch for.
    pub(in crate::sema) fn effects_taint(&mut self) {
        for log in &mut self.pr.effects {
            log.tainted = true;
        }
    }

    pub(in crate::sema) fn effect_counts_now(&self) -> Counts {
        self.effect_counts()
    }

    /// Records that lowering asked for the target of `id`.
    pub(in crate::sema) fn effects_need(&mut self, id: ProcId) {
        if let Some(log) = self.pr.effects.last_mut()
            && !log.needs.contains(&id)
        {
            log.needs.push(id);
        }
    }

    /// Ends the log; with `keep`, makes the body to store from what lowering made of `id`.
    ///
    /// A body lowered inside another has a log of its own, so what it did is accounted for
    /// there: when it is stored, the body it was lowered in takes over what it needs to count
    /// for its own; when it is not, that body is refused too.
    pub(in crate::sema) fn effects_end(&mut self, id: ProcId, keep: bool) -> Option<StoredBody> {
        let log = self.pr.effects.pop()?;
        let stored = self.effects_finish(id, keep, &log);

        if let Some(outer) = self.pr.effects.last_mut() {
            if stored.is_some() {
                let made_vars = self
                    .out
                    .program
                    .reset_globals
                    .get(log.counts.reset_globals..)
                    .unwrap_or_default();

                outer.inner_needs.extend(&log.needs);
                outer.inner_needs.extend(&log.inner_needs);
                outer.inner_vars.extend(made_vars);
                outer.inner_vars.extend(&log.inner_vars);
            } else {
                outer.tainted = true;
            }
        }

        stored
    }

    fn effects_finish(&mut self, id: ProcId, keep: bool, log: &EffectLog) -> Option<StoredBody> {
        if !keep || log.tainted {
            return None;
        }

        let after = self.effect_counts();
        let mut expected = log.counts.clone();

        // A needed procedure reserves a function; a literal is a global, which is not counted.
        expected.funcs = after.funcs;
        expected.foreigns = after.foreigns;
        // Finding a procedure by its name makes its record and the types of its signature. What
        // else the body made is looked for below.
        expected.procs = after.procs;
        // A variable of a unit is made when its name is first resolved; capture checks that each
        // one made is a variable the body names.
        expected.reset_globals = after.reset_globals;
        expected.types = after.types;
        // A library is made when the declaration of a foreign procedure is first resolved; the
        // check below holds each one to a foreign symbol the body asked for, which a replay
        // makes by finding the procedure by its name.
        expected.libraries = after.libraries;
        // The static storage of a constant's address is found again by what it holds; capture
        // checks that each one made is a global the body names.
        expected.const_addrs = after.const_addrs;

        // A `#modify` block run while the body was lowered ran compile-time code of its own.
        expected.executions += log.run_executions;

        if after != expected {
            return None;
        }

        // Every function and foreign symbol made since is the target of a procedure the body
        // asked for; one made another way (a default initializer, a wrapper) is an effect this
        // log does not hold.
        let targets: Vec<_> = log
            .needs
            .iter()
            .chain(&log.inner_needs)
            .filter_map(|&need| self.proc(need).target)
            .collect();

        let named = &self.out.program.func_names;

        for (index, name) in named
            .iter()
            .enumerate()
            .take(after.funcs)
            .skip(log.counts.funcs)
        {
            let made = ir::FuncId(index as u32);

            if name.is_empty() || log.run_funcs.iter().any(|run| run.contains(&index)) {
                continue;
            }

            if !targets
                .iter()
                .any(|t| matches!(t, ProcTarget::Func(f) if *f == made))
            {
                return None;
            }
        }

        for index in log.counts.foreigns..after.foreigns {
            let made = ir::ForeignId(index as u32);

            if !targets
                .iter()
                .any(|t| matches!(t, ProcTarget::Foreign(f) if *f == made))
            {
                return None;
            }
        }

        let foreigns = &self.out.program.foreigns;

        for index in log.counts.libraries..after.libraries {
            if !foreigns
                .iter()
                .skip(log.counts.foreigns)
                .take(after.foreigns - log.counts.foreigns)
                .any(|f| f.library == Some(index))
            {
                return None;
            }
        }

        if !self.made_only_plain_procs(log) {
            return None;
        }

        self.capture_body(id, log)
    }

    /// Whether what the body made since its log began is procedures of units found by name, and
    /// no scope of a type or a module: a struct, an instance, a lambda or a nested
    /// procedure made by the body is not something a name finds again.
    fn made_only_plain_procs(&mut self, log: &EffectLog) -> bool {
        for index in log.counts.procs..self.pr.procs.len() {
            let id = ProcId(index as u32);

            if self.pr.procs[index].placeholder {
                continue;
            }

            let p = &self.pr.procs[index];
            let template = (p.is_poly || p.is_macro) && p.generic.is_none() && p.bindings.is_none();
            let named = if template {
                self.proc_name_ref(id).is_some()
            } else {
                self.body_proc_ref(id).is_some()
            };

            if !named {
                return false;
            }
        }

        for index in log.scopes..self.ns.scopes.len() {
            match self.ns.scopes[index].kind {
                // The scope of the parameters of a polymorphic struct a body was the first to
                // instantiate goes with the instance below.
                ScopeKind::Proc | ScopeKind::Block | ScopeKind::Macro | ScopeKind::StructParams => {
                }
                // A struct the body was the first to need, declared by name in a unit or an
                // instance of one given types: a replayed body does not make it, and whatever
                // needs it makes it by its name.
                ScopeKind::Struct(t) => {
                    if self.sym_type(t).is_none() {
                        return false;
                    }
                }
                _ => return false,
            }
        }

        true
    }

    /// Where the procedure `id` is declared, for a procedure written as a declaration of a unit
    /// (a template included).
    fn proc_name_ref(&mut self, id: ProcId) -> Option<NameRef> {
        let p = self.proc(id);

        if p.generic.is_some() || p.bindings.is_some() {
            return None;
        }

        let (name, scope) = (p.name, p.scope);
        // An exported name is declared into the module's scope, the others into the file's.
        let (scope, ordinal) = [Some(scope), self.scope(scope).parent]
            .into_iter()
            .flatten()
            .find_map(|scope| {
                let names = self.scope_names(scope, name)?;
                let at = names.iter().position(|&e| {
                    matches!(&self.ns.entities[e.0 as usize].state,
                        EntityState::Done(Resolved::Proc(found)) if *found == id)
                })?;

                Some((scope, at as u32))
            })?;
        let (unit, file) = self.scope_unit(scope)?;

        Some(NameRef {
            unit,
            file,
            name: name.to_string(),
            ordinal,
        })
    }

    /// The name of `id`: a plain procedure of a unit, or an instance of a polymorphic one with
    /// what it was made with.
    fn body_proc_ref(&mut self, id: ProcId) -> Option<ProcRef> {
        let p = self.proc(id);
        let (is_poly, is_macro) = (p.is_poly, p.is_macro);

        match (p.generic, p.bindings) {
            (None, None) if is_poly || is_macro => None,
            (None, None) => {
                let at = self.proc_name_ref(id)?;
                let sig = self.proc_ir_sig(id)?;

                Some(ProcRef {
                    at,
                    args: None,
                    sig,
                })
            }
            (Some(generic), Some(bindings)) if !is_macro => {
                let at = self.proc_name_ref(generic)?;
                let mut entities: Vec<EntityId> = self
                    .scope_all_names(bindings)
                    .values()
                    .flat_map(|few| few.iter().copied())
                    .collect();

                entities.sort();

                let mut args = Vec::new();

                for e in entities {
                    let entity = &self.ns.entities[e.0 as usize];
                    let EntityState::Done(Resolved::Const {
                        value,
                        ty,
                    }) = entity.state.clone()
                    else {
                        return None;
                    };
                    let name = entity.name.to_string();
                    let value = match value {
                        Value::Type(t) => SymArg::Type(self.sym_type(t)?),
                        Value::Int(n) => SymArg::Int(n),
                        Value::Bool(b) => SymArg::Bool(b),
                        Value::String(s) => SymArg::String(s),
                        _ => return None,
                    };

                    args.push(InstArg {
                        name,
                        value,
                        ty: self.sym_type(ty)?,
                    });
                }

                let sig = self.proc_ir_sig(id)?;

                Some(ProcRef {
                    at,
                    args: Some(args),
                    sig,
                })
            }
            _ => None,
        }
    }

    /// `t` without the numbers of this compile, when it can be found again by name.
    pub(in crate::sema) fn sym_type(&mut self, t: TypeId) -> Option<SymType> {
        use crate::types::TypeKind;

        Some(match self.ty.types.kind(t).clone() {
            TypeKind::Pointer(to) => SymType::Pointer(Box::new(self.sym_type(to)?)),
            TypeKind::Array {
                elem,
                kind,
            } => SymType::Array(Box::new(self.sym_type(elem)?), kind),
            TypeKind::Struct(sid) if self.ty.types.struct_info(sid).poly_parent.is_some() => {
                self.sym_instance(t)?
            }
            TypeKind::Struct(_) | TypeKind::Enum(_) | TypeKind::Distinct(_) => {
                SymType::Named(self.type_name_ref(t)?)
            }
            TypeKind::Proc(_)
            | TypeKind::PolyStruct {
                ..
            } => return None,
            kind => SymType::Kind(kind),
        })
    }

    /// An instance of a polymorphic struct given only types, named by that struct and them.
    fn sym_instance(&mut self, t: TypeId) -> Option<SymType> {
        let ps = self.poly_parent_of(t)?;
        let crate::types::TypeKind::Struct(sid) = self.ty.types.kind(t).clone() else {
            return None;
        };
        let args = self.ty.types.struct_info(sid).poly_args.clone();

        if self.ty.poly_structs[ps.0 as usize].origin.is_some()
            || !self.ty.poly_structs[ps.0 as usize].baked.is_empty()
        {
            return None;
        }

        let mut given = Vec::new();

        for value in args.iter() {
            let Value::Type(arg) = value else {
                return None;
            };

            given.push(self.sym_type(*arg)?);
        }

        let scope = self.ty.poly_structs[ps.0 as usize].scope;
        let template = self.ty.poly_struct_type(ps);
        let at = self.name_ref_in(self.scope(scope).module, template)?;

        Some(SymType::Instance(at, given))
    }

    /// The declaration that names the nominal type `t`, found in the unit that declares it.
    fn type_name_ref(&mut self, t: TypeId) -> Option<NameRef> {
        let span = self.ty.types.declaration(t)?;
        let file_scope = *self.ns.file_scopes.get(&span.file)?;
        let module = self.scope(file_scope).module;

        self.name_ref_in(module, t)
    }

    /// The declaration in `module` (its scope or a file's) that names the type `t`.
    fn name_ref_in(&mut self, module: ModuleId, t: TypeId) -> Option<NameRef> {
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
                        EntityState::Done(Resolved::Const {
                            value: Value::Type(x),
                            ..
                        }) if *x == t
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

    /// The type a symbolic type stands for in this compile.
    pub(in crate::sema) fn find_type(&mut self, t: &SymType) -> Option<TypeId> {
        Some(match t {
            SymType::Kind(kind) => self.ty.types.intern(kind.clone()),
            SymType::Pointer(to) => {
                let to = self.find_type(to)?;

                self.ty.types.pointer(to)
            }
            SymType::Array(elem, kind) => {
                let elem = self.find_type(elem)?;

                self.ty.types.array(elem, *kind)
            }
            SymType::Named(at) => {
                let entity = self.find_entity(at)?;

                match self.resolve_entity(entity).ok()? {
                    Resolved::Const {
                        value: Value::Type(t),
                        ..
                    } => t,
                    _ => None?,
                }
            }
            SymType::Instance(at, given) => {
                let entity = self.find_entity(at)?;
                let Resolved::Const {
                    value: Value::Type(template),
                    ..
                } = self.resolve_entity(entity).ok()?
                else {
                    return None;
                };
                let crate::types::TypeKind::PolyStruct {
                    id, ..
                } = self.ty.types.kind(template).clone()
                else {
                    return None;
                };
                let mut args = Vec::new();

                for g in given {
                    let arg = self.find_type(g)?;

                    args.push((None, crate::sema::lower::Operand::Type(arg)));
                }

                self.instantiate_struct(id, args, Span::NONE).ok()?
            }
        })
    }

    /// The signature a procedure's function has, without making its target.
    fn proc_ir_sig(&mut self, id: ProcId) -> Option<ir::Sig> {
        let span = self.proc(id).span;
        let sig = self.signature(id, span).ok()?;

        self.ir_sig(sig.ty, span).ok()
    }

    /// The unit `scope` is the module scope or a file scope of, and which file.
    fn scope_unit(&mut self, scope: ScopeId) -> Option<(String, u32)> {
        let s = self.scope(scope);
        let module = &self.ns.modules[s.module.0 as usize];
        let file = match s.kind {
            ScopeKind::Module => u32::MAX,
            ScopeKind::File => module.files.iter().position(|f| Some(*f) == s.file)? as u32,
            _ => return None,
        };

        Some((self.module_unit_key(s.module)?.to_string(), file))
    }

    /// What a unit is stored under, for a module that is a unit of the library.
    pub(in crate::sema) fn module_unit_key(&mut self, module: ModuleId) -> Option<Arc<str>> {
        if let Some(known) = self.pr.unit_keys.get(&module) {
            return known.clone();
        }

        let found = self.module_unit_key_made(module);
        let own = self.ns.modules[module.0 as usize]
            .path
            .clone()
            .is_some_and(|p| self.library_platform(&p).is_none());

        // A module still loading may take its parameters later. A program's own module is asked
        // each time: its key follows the files loaded so far.
        if !self.ns.modules[module.0 as usize].loading && !own {
            self.pr.unit_keys.insert(module, found.clone());
        }

        found
    }

    fn module_unit_key_made(&mut self, module: ModuleId) -> Option<Arc<str>> {
        let Some(path) = self.ns.modules[module.0 as usize].path.clone() else {
            // The program's own module has no path of its own: its files are all in the key.
            if self.ns.main_module != Some(module) {
                return None;
            }

            let program = self.program_key()?;

            return Some(format!("program:main\0{program}").into());
        };

        let params = self.ns.modules[module.0 as usize].params.clone();
        let key = self.unit_params(&params)?;

        if self.library_platform(&path).is_none() {
            // A file of the program: it is stored under the program's whole content, so a
            // stored thing is found only by a compile of the same program.
            let program = self.program_key()?;
            let shown = path.to_string_lossy();

            return Some(
                format!("program:{}\0{program}", self.unit_cache_key(&shown, &key)).into(),
            );
        }

        Some(self.unit_cache_key(&self.unit_path(&path), &key).into())
    }

    /// What the program's own files make, as far as they are loaded and while nothing may add
    /// more code: a hash of the path and text of each of them. A file that arrives later makes
    /// another key. `None` for a program a metaprogram or an editor shapes.
    pub(in crate::sema) fn program_key(&mut self) -> Option<Arc<str>> {
        if self.epochs.code_may_arrive || self.ed.is_live() {
            return None;
        }

        let files = self.src.files.len();

        if let Some((made_from, key)) = &self.pr.program_key
            && *made_from == files
        {
            return key.clone();
        }

        let mut own: Vec<(String, FileId)> = Vec::new();
        let mut closed = true;

        let listed: Vec<(SourcePath, FileId)> = self
            .src
            .files
            .iter()
            .map(|i| (i.path.clone(), i.id))
            .collect();

        for (source, id) in &listed {
            match source {
                SourcePath::File(path) => {
                    let canonical = self.src.canon(path);

                    if self.library_platform(&canonical).is_none() {
                        own.push((canonical.to_string_lossy().into_owned(), *id));
                    }
                }
                SourcePath::Virtual(_) => closed = false,
            }
        }

        let key = closed.then(|| {
            own.sort();

            let mut h = crate::fxhash::FxHasher::default();

            for (path, id) in &own {
                std::hash::Hash::hash(path, &mut h);
                std::hash::Hash::hash(&*self.src.sources.get(*id).text, &mut h);
            }

            Arc::<str>::from(format!("{:x}", std::hash::Hasher::finish(&h)))
        });

        self.pr.program_key = Some((files, key.clone()));
        key
    }

    fn context_print(&mut self) -> Option<u64> {
        let ty = self.context_type(Span::NONE).ok()?;
        let size = self.size_of(ty, Span::NONE).ok()?;

        Some(size ^ ((self.ns.add_contexts.len() as u64) << 48))
    }

    fn capture_body(&mut self, id: ProcId, log: &EffectLog) -> Option<StoredBody> {
        let p = self.proc(id);

        if p.export.is_some() || p.is_poly || p.is_macro {
            return None;
        }

        let Some(ProcTarget::Func(func_id)) = p.target else {
            return None;
        };
        let scope = p.scope;
        let (unit, _) = self.scope_unit(scope)?;
        let module = self.scope(scope).module;
        let files = self.ns.modules[module.0 as usize].files.clone();
        let mut needs = Vec::new();
        let mut targets = Vec::new();

        for &need in &log.needs {
            let r = self.body_proc_ref(need)?;

            targets.push(self.proc(need).target?);
            needs.push(r);
        }

        let mut func = self.out.program.funcs.get(func_id.0 as usize)?.clone()?;
        let mut used: Vec<ir::GlobalId> = Vec::new();

        if !func.clone().visit_refs(|r| {
            if let ir::Ref::Global(g) = r
                && !used.contains(g)
            {
                used.push(*g);
            }

            true
        }) {
            return None;
        }

        let mut globals = Vec::new();
        let mut at = 0;

        // What a global made by the body points at is named too, so `used` grows as it is read.
        while at < used.len() {
            let g = used[at];

            at += 1;

            let global = self.out.program.globals.get(g.0 as usize)?.clone();
            let string = global
                .init
                .split_last()
                .filter(|(last, bytes)| {
                    **last == 0 && global.name == "str" && self.out.strings.get(*bytes) == Some(&g)
                })
                .map(|(_, bytes)| Arc::<[u8]>::from(bytes));

            let addr_ty = (global.name == "const" && global.export.is_none())
                .then(|| {
                    self.out
                        .const_addr_globals
                        .iter()
                        .find(|(_, v)| **v == g)
                        .map(|((ty, ..), _)| *ty)
                })
                .flatten();

            // A global the compiler builds from a type is named by the type: a replay asks for
            // it again, and gets what lowering the body would have made.
            let from_type = if global.name.starts_with("type_info.") {
                self.ty
                    .infos
                    .iter()
                    .find(|(_, v)| **v == g)
                    .map(|(t, _)| (*t, true))
            } else if global.name.starts_with("default.") {
                self.ty
                    .default_globals
                    .iter()
                    .find(|(_, v)| **v == g)
                    .map(|(t, _)| (*t, false))
            } else {
                None
            };

            globals.push(if let Some(bytes) = string {
                GlobalRef::Str(bytes)
            } else if let Some((ty, info)) = from_type {
                let ty = self.sym_type(ty)?;

                if info {
                    GlobalRef::TypeInfo(ty)
                } else {
                    GlobalRef::Default(ty)
                }
            } else if g.0 as usize >= log.globals
                && global.name == "const"
                && global.export.is_none()
                || addr_ty.is_some()
            {
                let ty = match addr_ty {
                    Some(ty) => Some(self.sym_type(ty)?),
                    None => None,
                };

                for reloc in &global.relocs {
                    if let ir::RelocTarget::Global(t) = reloc.target
                        && !used.contains(&t)
                    {
                        used.push(t);
                    }
                }

                GlobalRef::Const(global, ty)
            } else {
                GlobalRef::Var(self.global_name_ref(module, g)?)
            });
        }

        // A variable made while the body was lowered is one it names, which a replay makes again
        // by resolving the name, or one a body lowered inside it names.
        let reset = &self.out.program.reset_globals;

        if reset.get(log.counts.reset_globals..).is_some_and(|made| {
            made.iter().any(|g| {
                !log.inner_vars.contains(g)
                    && !used
                        .iter()
                        .position(|u| u == g)
                        .is_some_and(|i| matches!(globals[i], GlobalRef::Var(_)))
            })
        }) {
            return None;
        }

        // Each global made for a constant's address is one the body names.
        for made in &log.addr_globals {
            if !used
                .iter()
                .position(|u| u == made)
                .is_some_and(|i| matches!(globals[i], GlobalRef::Const(_, Some(_))))
            {
                return None;
            }
        }

        // The pointers of the globals made for the body name their targets as the body's does.
        for global in &mut globals {
            let GlobalRef::Const(global, _) = global else {
                continue;
            };

            for reloc in &mut global.relocs {
                match &mut reloc.target {
                    ir::RelocTarget::Global(t) => {
                        *t = ir::GlobalId(used.iter().position(|u| u == t)? as u32);
                    }
                    ir::RelocTarget::Func(f) => {
                        *f = ir::FuncId(
                            targets
                                .iter()
                                .position(|x| matches!(x, ProcTarget::Func(y) if y == f))?
                                as u32,
                        );
                    }
                    ir::RelocTarget::Foreign(f) => {
                        *f = ir::ForeignId(
                            targets
                                .iter()
                                .position(|x| matches!(x, ProcTarget::Foreign(y) if y == f))?
                                as u32,
                        );
                    }
                }
            }
        }

        let whole = func.visit_refs(|r| match r {
            ir::Ref::Func(f) => targets
                .iter()
                .position(|t| matches!(t, ProcTarget::Func(x) if x == f))
                .map(|i| *f = ir::FuncId(i as u32))
                .is_some(),
            ir::Ref::Foreign(f) => targets
                .iter()
                .position(|t| matches!(t, ProcTarget::Foreign(x) if x == f))
                .map(|i| *f = ir::ForeignId(i as u32))
                .is_some(),
            ir::Ref::Global(g) => used
                .iter()
                .position(|u| u == g)
                .map(|i| *g = ir::GlobalId(i as u32))
                .is_some(),
            ir::Ref::File(f) => files
                .iter()
                .position(|x| x.0 == *f)
                .map(|i| *f = i as u32)
                .is_some(),
        });

        if !whole {
            return None;
        }

        let _ = unit;

        Some(StoredBody {
            func,
            needs,
            globals,
            context: self.context_print()?,
        })
    }

    /// The key a body of `id` is kept under, for a plain procedure of a unit.
    pub(in crate::sema) fn body_key(&mut self, id: ProcId) -> Option<String> {
        let r = self.body_proc_ref(id)?;

        Some(format!(
            "{}\0{}\0{}\0{}\0{:?}",
            r.at.unit, r.at.file, r.at.name, r.at.ordinal, r.args
        ))
    }

    /// The procedure a reference names in this compile.
    fn find_entity(&mut self, r: &NameRef) -> Option<EntityId> {
        let module = (0..self.ns.modules.len())
            .map(|i| ModuleId(i as u32))
            .find(|&m| self.module_unit_key(m).as_deref() == Some(r.unit.as_str()))?;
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
    fn global_name_ref(&mut self, module: ModuleId, global: ir::GlobalId) -> Option<NameRef> {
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

        let module = self.scope(self.proc(id).scope).module;
        let files = self.ns.modules[module.0 as usize].files.clone();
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

        whole.then_some(func)
    }
}
