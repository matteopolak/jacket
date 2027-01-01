//! Procedures and code bodies: their records, the queue of bodies waiting to be checked and
//! lowered, failures remembered per body, and per-body side tables.

use std::sync::Arc;

use super::lower::Operand;
use super::{EntityId, ProcId, ProcTypeParams, ScopeId, Value, asm, calls, lower, procs};
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::ir;
use crate::source::Span;
use crate::types::{StructId, TypeId};

/// Where a `Code` value comes from.
#[derive(Clone, Copy, Debug)]
pub enum CodeHome {
    /// Written in this scope.
    Scope(ScopeId),
    /// `code_of(f)`: the header and body of this procedure.
    Procedure(ProcId),
}

/// The result of each nested call that was typed without being lowered, by what was written, where,
/// and what was expected of it. A call inside an argument is typed once to rank the overloads that
/// could take the argument and again once one is picked, so without this each level of nesting
/// doubles the work. What is kept lasts while the outermost call is resolved, and no longer than the
/// statement it was asked in (`check_stmt`): declarations between statements can change it.
pub(super) type NestedCalls =
    HashMap<(ast::AstId, ScopeId, Option<TypeId>), super::Result<Operand>>;

/// Procedures and code bodies, the queue of bodies waiting to be checked and lowered, and the failures remembered per body.
#[derive(Default)]
pub struct ProcState {
    /// How deep in polymorphic instances the checking is.
    pub(in crate::sema) depth: super::instance_depth::InstanceDepth,
    /// Procedure records, indexed by `ProcId`. Under `JAIC_PROC_SCRAMBLE` some are placeholders:
    /// walk them with [`ProcState::ids`], [`ProcState::iter`] or [`ProcState::next_from`].
    pub procs: Vec<procs::ProcInfo>,
    /// The function context of the last constant that folded without running, kept for the next
    /// one (`Compiler::thunk_ctx_reusing`).
    pub(in crate::sema) spare_thunk: Option<lower::FnCtx>,
    /// `JAIC_PROC_SCRAMBLE`: the seed that spaces procedure ids apart with placeholders.
    pub(in crate::sema) scramble: Option<u64>,
    /// Bodies of `Code` values, indexed by `CodeId`.
    pub codes: Vec<Arc<ast::CodeBody>>,
    /// Runtime opt-in to compiler-host assertion faults, keyed by actual procedure identity.
    pub runtime_interpreter_assertion: Option<ProcId>,
    /// The `#entry_point` declaration whose function was made before the program had a `main`
    /// (it stops the program).
    pub(in crate::sema) pending_entry: Option<(ProcId, crate::ir::FuncId)>,
    /// The program finished with no `main` (`Compiler::lacks_main`).
    pub(in crate::sema) lacks_main: bool,
    /// How many entities `queue_source_bodies` has looked at.
    pub(in crate::sema) source_bodies_scanned: usize,
    /// Bodies the lenient drain failed to lower, with the `lower_epoch` of the failure.
    pub(crate) lenient_failures: HashMap<ProcId, (u64, Box<Diagnostic>)>,
    /// `$$x` variants: (procedure, which auto-bake params are baked) -> procedure.
    pub(in crate::sema) auto_bake_variants: HashMap<(ProcId, Vec<calls::AutoBake>), ProcId>,
    /// Every procedure whose body reached `Done`, in the order it did (a procedure can appear
    /// again if it is lowered again). Metaprogram exports read it from a cursor, so reporting
    /// finished bodies costs what is new, not every procedure of the program.
    pub(in crate::sema) done_log: Vec<ProcId>,
    /// Library bodies left unchecked (`BodyState::Deferred`) and how many of them something
    /// later needed (`promoted_bodies`): the cost of the fallback is visible.
    pub deferred_bodies: u64,
    /// How many of the `deferred_bodies` something later needed.
    pub promoted_bodies: u64,
    /// How many times a body was lowered, a body that failed and was tried again counted again.
    pub body_attempts: u64,
    /// While a drain waits for failed bodies (`Waiters`): how many drains are open, the names
    /// declared where a lookup can find them (`None`: something else a lookup sees changed, an
    /// import or a `using`), and the names lookups missed.
    pub(in crate::sema) waiting_depth: u32,
    pub(in crate::sema) declared_log: Vec<(Option<Sym>, ScopeId)>,
    pub(in crate::sema) missed_names: Vec<Sym>,
    /// The block statement being checked, for the note at an earlier use of a name.
    pub(in crate::sema) stmt_span: Option<Span>,
    /// How many structs have been laid out: what a body that failed for want of a struct's
    /// member waits for.
    pub(in crate::sema) layouts_done: u64,
    /// Procedures that need their bodies lowered.
    pub body_queue: Vec<ProcId>,
    /// What the bodies being lowered do, innermost last (`unit_cache::EffectLog`).
    pub(in crate::sema) effects: Vec<super::unit_cache::EffectLog>,
    /// Modules of the library that import one from outside it, directly or through others: nothing
    /// a library state says tells what they are made of.
    pub(in crate::sema) beyond_library: crate::fxhash::HashSet<super::ModuleId>,
    /// What each unit of the library is stored under, once its module has loaded.
    pub(in crate::sema) unit_keys: HashMap<super::ModuleId, Option<std::sync::Arc<str>>>,
    /// What `Compiler::sym_type` made of each type it could name, by type.
    pub(in crate::sema) sym_types: HashMap<TypeId, super::unit_cache::SymType>,
    /// What `Compiler::body_proc_ref` made of each procedure it could name, by procedure.
    pub(in crate::sema) proc_refs: HashMap<ProcId, Arc<super::unit_cache::ProcRef>>,
    /// The declaration that names a type in a module, by module and type.
    pub(in crate::sema) type_names: HashMap<(super::ModuleId, TypeId), super::unit_cache::NameRef>,
    /// The path of each file that holds a `#modify` block of the library, `None` for a file of the
    /// program.
    pub(in crate::sema) library_block_paths: HashMap<crate::source::FileId, Option<Arc<str>>>,
    /// The module of each unit of the library that a stored body asked for by its key.
    pub(in crate::sema) unit_modules: HashMap<String, super::ModuleId>,
    /// The files the program key was made from, and the key.
    pub(in crate::sema) program_key: Option<(usize, Option<std::sync::Arc<str>>)>,
    /// Whether that key has the text of every file, not only the interfaces.
    pub(in crate::sema) program_text_is_key: bool,
    /// What runs gave that the program key does not have (`Compiler::effects_run_done`).
    pub(in crate::sema) outside: super::unit_cache::Outside,
    /// The declarations of the program's files a stored body names (`unit_cache::marks`).
    pub(in crate::sema) mark_index: super::unit_cache::MarkIndex,
    /// What each file of the program shows the others (`unit_cache::program_files`).
    pub(in crate::sema) program_files:
        HashMap<super::FileId, Option<std::sync::Arc<super::unit_cache::ProgramFileKeys>>>,
    /// Queued bodies whose last lenient attempt failed at `parked_epoch`: skipped as a group by
    /// `drain_bodies_lenient` until the epoch moves, instead of being looked at on every call.
    pub(crate) parked_bodies: Vec<ProcId>,
    /// Bodies being lowered right now (nested through compile-time runs).
    pub(in crate::sema) lowering_depth: u32,
    /// Values of `a, b :: expr;` declarations, by declaration and scope.
    pub(in crate::sema) multi_consts: HashMap<(ast::AstId, ScopeId), Vec<lower::Operand>>,
    /// Codes made by `code_of(procedure)`: their procedure, lowered before a typed export
    /// so its locals have types.
    pub(in crate::sema) parked_epoch: u64,
    /// The procedures targeting each IR function (`procs_of_func`).
    pub(in crate::sema) func_targets: HashMap<ir::FuncId, Vec<ProcId>>,
    /// Procedures `compiler_make_procedure_live` asked to keep in the program though nothing
    /// calls them.
    pub live_procs: Vec<ProcId>,
    /// Macro scopes an abandoned contextual type probe expanded in: what they declare is not the
    /// program's, so the editor's audit leaves it alone.
    pub probed_scopes: HashSet<ScopeId>,
    /// The procedures declared `#program_export`.
    pub exports: Vec<ProcId>,
    /// Procedure literals and anonymous types, per (AST node, scope).
    pub anonymous_procs: HashMap<(ast::AstId, ScopeId), ProcId>,
    /// The scopes an expression lambda's body is checked in (to learn its type, then to lower
    /// it), with the instance's signature scope they stand for.
    pub lambda_bodies: HashMap<ScopeId, ScopeId>,
    /// User-written calls being emitted, innermost last: `#caller_code` evaluates to the
    /// innermost one. Only calls to procedures that use `#caller_code` are recorded.
    pub calls_in_flight: Vec<(Arc<ast::Expr>, ScopeId)>,
    /// How many calls were checked, each time one was.
    pub calls_checked: u64,
    /// How many calls are being checked, one inside another.
    pub call_depth: u32,
    /// What the calls nested in the call being checked turned out to be.
    pub nested_calls: NestedCalls,
    /// Macro parameters whose argument was a compile-time constant: compile-time code in
    /// the macro (`#insert -> string { ... }`) reads them even though they are locals.
    pub local_consts: HashMap<EntityId, (Value, TypeId)>,
    /// `#discard` parameters: naming one in the body is an error.
    pub discard_params: HashSet<EntityId>,
    /// The most recently emitted call that has `#must` results: call span, procedure name, and
    /// which results are `#must`.
    pub last_call_must: Option<(Span, Sym, Vec<bool>)>,
    /// `ifx` expressions whose branches give different numbers of values, by their span: the
    /// branch to report and the two counts. Such an `ifx` is one value, so only a place that
    /// wants several reports it.
    pub ifx_mismatches: HashMap<Span, (Span, usize, usize)>,
    /// The base of the member access being checked, where `Struct.field` names a type.
    pub member_base: Option<Span>,
    /// Macro parameters bound to a constant argument the macro never writes: reading them
    /// gives the constant (`#if n <= 1` in a recursive macro; `message.count` of a constant
    /// string fits a `u64` parameter).
    pub const_macro_params: HashMap<EntityId, (Value, TypeId)>,
    /// Types of local variable declarations, by declaration (first name), once lowered.
    /// Types of local declarations, by declaration and name index (`a, b := f()`).
    /// Where each `Code` value comes from (parallel to `codes`).
    pub code_homes: Vec<CodeHome>,
    /// Codes `compiler_get_code` made without a scope to copy: their names resolve where
    /// they are inserted.
    pub unscoped_codes: HashMap<usize, Vec<ScopeId>>,
    /// String literals rewritten by `@Interpolates`, by span: their value is no longer the
    /// spelling in the source.
    pub interpolated: HashSet<Span>,
    /// `ifx` expressions written as an operand of a binary operator: an `s64` one is
    /// compared with a narrower integer, so they may stay constants of that type.
    pub ifx_operands: HashSet<Span>,
    /// Calls that received their `#caller_location` by default, by that location (file,
    /// line, column): the span of their first argument. A failed `assert` names its call's
    /// location, so the report shows this as the condition.
    pub first_arguments: HashMap<(u32, u32, u32), Span>,
    /// Interpreted function -> source procedure (reading back procedure values).
    pub func_procs: HashMap<ir::FuncId, ProcId>,
    /// Procedures that may be vector operations (`procs/lanes.rs`), until the interpreter next
    /// runs and their bodies are read.
    pub lane_candidates: Vec<(ProcId, ir::FuncId)>,
    /// The candidates whose bodies are vector operations.
    pub lane_procs: Vec<ir::LaneProc>,
    /// Locals declared by `#asm` register declarations (`x: gpr`).
    pub asm_regs: HashMap<EntityId, asm::AsmReg>,
    /// Pinned general-purpose registers of the `#asm` block being lowered: (register number in
    /// x86 encoding order, address of its slot). Later pins of a register win.
    pub asm_pins: Vec<(u8, ir::Val)>,
    /// Where each lowered `#asm` block is, by the address of its shared form.
    pub asm_spans: crate::fxhash::HashMap<usize, crate::source::Span>,
    /// Callable metadata belongs to declarations, never structural `TypeIds`.
    pub(in crate::sema) callable_entities: HashMap<EntityId, Arc<ProcTypeParams>>,
    pub(in crate::sema) callable_fields: HashMap<(StructId, usize), Arc<ProcTypeParams>>,
    /// What each `#modify` block an editor compile ran returned, by the block and its inputs:
    /// once compile-time code no longer runs (`Compiler::release_lowered_code`), a body checked
    /// again (`Compiler::ide_replace_body`) is answered from it.
    pub(in crate::sema) modify_results: HashMap<ModifyKey, ModifyResult>,
    /// What each `#modify` block that only computed returned in a compile with no unit cache, and
    /// the count of declarations (`Compiler::modify_generation`) it holds for.
    pub(in crate::sema) modify_answers: HashMap<ModifyKey, (u64, ModifyResult)>,
}

/// A `#modify` block (where it is written and the scope it runs in) and the values of its
/// variables and constants.
pub(in crate::sema) type ModifyKey = (Span, ScopeId, Vec<(Sym, super::InstanceKeyValue)>);

/// What a `#modify` block returned: the values it set, or its error.
pub(in crate::sema) type ModifyResult = Result<Vec<(Sym, Value, TypeId)>, Box<Diagnostic>>;

impl ProcState {
    /// An empty table whose procedure ids are spread out by `seed` (`JAIC_PROC_SCRAMBLE`).
    pub fn scrambled(seed: Option<u64>) -> Self {
        Self {
            scramble: seed,
            ..Self::default()
        }
    }

    /// The id the next procedure record gets; [`ProcState::add`] stores it. Under a scramble
    /// seed it first adds placeholder records (copies of `lit` nothing refers to), so the order
    /// of procedure ids is all that changes.
    pub(in crate::sema) fn next_id(&mut self, lit: &Arc<ast::ProcLit>) -> ProcId {
        if let Some(seed) = self.scramble {
            let at = self.procs.len();
            let limit = if at == 0 {
                256
            } else {
                4
            };

            for _ in 0..crate::knobs::scramble_gap(seed, at as u64, limit) {
                let mut placeholder =
                    procs::ProcInfo::new(Sym::intern(""), lit.clone(), ScopeId(0), Span::NONE);

                placeholder.placeholder = true;
                self.procs.push(placeholder);
            }
        }

        ProcId(self.procs.len() as u32)
    }

    /// Stores the record of `id`, which [`ProcState::next_id`] just handed out.
    pub(in crate::sema) fn add(&mut self, id: ProcId, info: procs::ProcInfo) {
        debug_assert_eq!(
            id.0 as usize,
            self.procs.len(),
            "a procedure made between next_id and add"
        );
        self.procs.push(info);
    }

    /// The first procedure at or after `*at`, skipping placeholders, and moves `*at` past it.
    /// For passes that go on while they make procedures.
    pub fn next_from(&self, at: &mut usize) -> Option<ProcId> {
        while let Some(info) = self.procs.get(*at) {
            let id = ProcId(*at as u32);

            *at += 1;

            if !info.placeholder {
                return Some(id);
            }
        }

        None
    }

    /// The procedures from `start` on, in the order they were made, without placeholders.
    pub fn ids_from(&self, start: usize) -> impl Iterator<Item = ProcId> + '_ {
        let mut at = start;

        std::iter::from_fn(move || self.next_from(&mut at))
    }

    /// Every procedure, in the order they were made, without placeholders.
    pub fn ids(&self) -> impl Iterator<Item = ProcId> + '_ {
        self.ids_from(0)
    }

    /// Every procedure with its record, in the order they were made, without placeholders.
    pub fn iter(&self) -> impl Iterator<Item = (ProcId, &procs::ProcInfo)> + '_ {
        self.ids().map(|id| (id, &self.procs[id.0 as usize]))
    }

    /// The syntax of the file an editor rebases kept in the tables only sema reads (see
    /// `Compiler::ide_rebase_file`); `ours` says whether a span is of that file.
    pub(crate) fn rebase_private(
        &mut self,
        r: &mut crate::ast::relocate::Relocator,
        ours: &dyn Fn(Span) -> bool,
    ) {
        for params in self.callable_entities.values_mut() {
            crate::ide::rebase::callable_params(params, r, ours);
        }

        for params in self.callable_fields.values_mut() {
            crate::ide::rebase::callable_params(params, r, ours);
        }

        if self.modify_results.keys().any(|(span, ..)| ours(*span)) {
            let results = std::mem::take(&mut self.modify_results);

            for ((mut span, scope, values), result) in results {
                r.span(&mut span);
                self.modify_results.insert((span, scope, values), result);
            }
        }
    }
}

#[cfg(test)]
mod scramble_tests {
    use std::sync::Arc;

    use crate::sema::{Compiler, Options, VirtualFs};

    const PROGRAM: &str = "\
        pick :: (a: $T, b: T) -> T { if a < b return a; return b; }\n\
        twice :: (f: (int) -> int, x: int) -> int { return f(f(x)); }\n\
        inc :: (x: int) -> int { return x + 1; }\n\
        main :: () { a := pick(1, 2); b := pick(1.5, 2.5); c := twice(inc, a); }\n";

    /// Compiles [`PROGRAM`] with procedure ids spread out by `seed`: the names of the real
    /// procedures in the order they were made, how many functions the program has, and how many
    /// placeholders there are.
    fn compile(seed: Option<u64>) -> (Vec<String>, usize, usize) {
        let mut fs = VirtualFs::default();

        fs.insert("/scramble/main.jai", PROGRAM.as_bytes());
        let mut options = Options::host();

        options.runtime_support = false;
        options.stack_trace = false;
        let mut compiler = Compiler::new(options, Arc::new(fs));

        compiler.pr.scramble = seed;
        compiler
            .compile_program(std::path::Path::new("/scramble/main.jai"))
            .unwrap();
        let names = compiler
            .pr
            .iter()
            .map(|(_, p)| p.name.to_string())
            .collect();
        let placeholders = compiler.pr.procs.iter().filter(|p| p.placeholder).count();

        (names, compiler.out.program.funcs.len(), placeholders)
    }

    #[test]
    fn placeholders_exist_only_under_a_seed_and_passes_never_see_them() {
        let (names, funcs, placeholders) = compile(None);

        assert_eq!(placeholders, 0);

        for seed in [1, 2] {
            let (scrambled, scrambled_funcs, placeholders) = compile(Some(seed));

            assert!(placeholders > 0, "seed {seed} made no placeholders");
            assert_eq!(scrambled, names);
            assert_eq!(scrambled_funcs, funcs);
        }
    }
}
