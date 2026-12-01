//! Procedures and code bodies: their records, the queue of bodies waiting to be checked and
//! lowered, failures remembered per body, and per-body side tables.

use std::sync::Arc;

use super::body_probe::{Probed, W};
use super::{EntityId, ProcId, ProcTypeParams, ScopeId, Value, asm, calls, lower, procs};
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::ir;
use crate::source::Span;
use crate::types::{StructId, TypeId};

/// Procedures and code bodies, the queue of bodies waiting to be checked and lowered, and the failures remembered per body.
#[derive(Default)]
pub struct ProcState {
    /// Procedure records, indexed by `ProcId`. Under `JAIC_PROC_SCRAMBLE` some are placeholders:
    /// walk them with [`ProcState::ids`], [`ProcState::iter`] or [`ProcState::next_from`].
    pub procs: Probed<Vec<procs::ProcInfo>, { W::PrProcs as usize }>,
    /// `JAIC_PROC_SCRAMBLE`: the seed that spaces procedure ids apart with placeholders.
    pub(in crate::sema) scramble: Option<u64>,
    /// Bodies of `Code` values, indexed by `CodeId`.
    pub codes: Probed<Vec<Arc<ast::CodeBody>>, { W::PrCodes as usize }>,
    /// Runtime opt-in to compiler-host assertion faults, keyed by actual procedure identity.
    pub runtime_interpreter_assertion: Option<ProcId>,
    /// The `#entry_point` declaration whose function was made before the program had a `main`
    /// (it stops the program), and why there was none.
    pub(in crate::sema) pending_entry: Option<(ProcId, crate::ir::FuncId, Box<Diagnostic>)>,
    /// The program finished with no `main` (`Compiler::lacks_main`).
    pub(in crate::sema) lacks_main: bool,
    /// Bodies the lenient drain failed to lower, with the `lower_epoch` of the failure.
    pub(crate) lenient_failures:
        Probed<HashMap<ProcId, (u64, Box<Diagnostic>)>, { W::PrLenientFailures as usize }>,
    /// `$$x` variants: (procedure, which auto-bake params are baked) -> procedure.
    pub(in crate::sema) auto_bake_variants:
        Probed<HashMap<(ProcId, Vec<calls::AutoBake>), ProcId>, { W::PrAutoBakeVariants as usize }>,
    /// Every procedure whose body reached `Done`, in the order it did (a procedure can appear
    /// again if it is lowered again). Metaprogram exports read it from a cursor, so reporting
    /// finished bodies costs what is new, not every procedure of the program.
    pub(in crate::sema) done_log: Vec<ProcId>,
    /// Library bodies left unchecked (`BodyState::Deferred`) and how many of them something
    /// later needed (`promoted_bodies`): the cost of the fallback is visible.
    pub deferred_bodies: u64,
    /// How many of the `deferred_bodies` something later needed.
    pub promoted_bodies: u64,
    /// Procedures that need their bodies lowered.
    pub body_queue: Probed<Vec<ProcId>, { W::PrBodyQueue as usize }>,
    /// Queued bodies whose last lenient attempt failed at `parked_epoch`: skipped as a group by
    /// `drain_bodies_lenient` until the epoch moves, instead of being looked at on every call.
    pub(crate) parked_bodies: Probed<Vec<ProcId>, { W::PrParkedBodies as usize }>,
    /// Bodies being lowered right now (nested through compile-time runs).
    pub(in crate::sema) lowering_depth: u32,
    /// Values of `a, b :: expr;` declarations, by declaration and scope.
    pub(in crate::sema) multi_consts:
        Probed<HashMap<(ast::AstId, ScopeId), Vec<lower::Operand>>, { W::PrMultiConsts as usize }>,
    /// Codes made by `code_of(procedure)`: their procedure, lowered before a typed export
    /// so its locals have types.
    pub(in crate::sema) code_procs: Probed<HashMap<usize, ProcId>, { W::PrCodeProcs as usize }>,
    pub(in crate::sema) parked_epoch: u64,
    /// The procedures targeting each IR function (`procs_of_func`).
    pub(in crate::sema) func_targets:
        Probed<HashMap<ir::FuncId, Vec<ProcId>>, { W::PrFuncTargets as usize }>,
    /// Procedures `compiler_make_procedure_live` asked to keep in the program though nothing
    /// calls them.
    pub live_procs: Probed<Vec<ProcId>, { W::PrLiveProcs as usize }>,
    /// The procedures declared `#program_export`.
    pub exports: Probed<Vec<ProcId>, { W::PrExports as usize }>,
    /// Procedure literals and anonymous types, per (AST node, scope).
    pub anonymous_procs:
        Probed<HashMap<(ast::AstId, ScopeId), ProcId>, { W::PrAnonymousProcs as usize }>,
    /// User-written calls being emitted, innermost last: `#caller_code` evaluates to the
    /// innermost one. Only calls to procedures that use `#caller_code` are recorded.
    pub calls_in_flight: Probed<Vec<(Arc<ast::Expr>, ScopeId)>, { W::PrCallsInFlight as usize }>,
    /// Macro parameters whose argument was a compile-time constant: compile-time code in
    /// the macro (`#insert -> string { ... }`) reads them even though they are locals.
    pub local_consts: Probed<HashMap<EntityId, (Value, TypeId)>, { W::PrLocalConsts as usize }>,
    /// `#discard` parameters: naming one in the body is an error.
    pub discard_params: Probed<HashSet<EntityId>, { W::PrDiscardParams as usize }>,
    /// The most recently emitted call that has `#must` results: call span, procedure name, and
    /// which results are `#must`.
    pub last_call_must: Option<(Span, Sym, Vec<bool>)>,
    /// While the overloads of a call are ranked: the float type the call's context expects of
    /// its result, if it expects one. An untyped number argument takes it in place of `float64`
    /// (`x: float32 = log(2)` calls `log(float32)`).
    pub(in crate::sema) context_float: Option<TypeId>,
    /// Macro parameters bound to a constant argument the macro never writes: reading them
    /// gives the constant (`#if n <= 1` in a recursive macro; `message.count` of a constant
    /// string fits a `u64` parameter).
    pub const_macro_params:
        Probed<HashMap<EntityId, (Value, TypeId)>, { W::PrConstMacroParams as usize }>,
    /// Types of local variable declarations, by declaration (first name), once lowered.
    /// Types of local declarations, by declaration and name index (`a, b := f()`).
    pub local_decl_types:
        Probed<HashMap<(ast::AstId, usize), TypeId>, { W::PrLocalDeclTypes as usize }>,
    /// Scope each `Code` value was written in (parallel to `codes`).
    pub code_scopes: Probed<Vec<ScopeId>, { W::PrCodeScopes as usize }>,
    /// Codes `compiler_get_code` made without a scope to copy: their names resolve where
    /// they are inserted.
    pub unscoped_codes: Probed<HashMap<usize, Vec<ScopeId>>, { W::PrUnscopedCodes as usize }>,
    /// Notes after a procedure declaration's body (`f :: () { ... } @thread`).
    pub proc_decl_notes: Probed<HashMap<ProcId, Vec<ast::Note>>, { W::PrProcDeclNotes as usize }>,
    /// String literals rewritten by `@Interpolates`, by span: their value is no longer the
    /// spelling in the source.
    pub interpolated: Probed<HashSet<Span>, { W::PrInterpolated as usize }>,
    /// `ifx` expressions written as an operand of a binary operator: an `s64` one is
    /// compared with a narrower integer, so they may stay constants of that type.
    pub ifx_operands: Probed<HashSet<Span>, { W::PrIfxOperands as usize }>,
    /// Calls that received their `#caller_location` by default, by that location (file,
    /// line, column): the span of their first argument. A failed `assert` names its call's
    /// location, so the report shows this as the condition.
    pub first_arguments: Probed<HashMap<(u32, u32, u32), Span>, { W::PrFirstArguments as usize }>,
    /// Interpreted function -> source procedure (reading back procedure values).
    pub func_procs: Probed<HashMap<ir::FuncId, ProcId>, { W::PrFuncProcs as usize }>,
    /// Locals declared by `#asm` register declarations (`x: gpr`).
    pub asm_regs: Probed<HashMap<EntityId, asm::AsmReg>, { W::PrAsmRegs as usize }>,
    /// Pinned general-purpose registers of the `#asm` block being lowered: (register number in
    /// x86 encoding order, address of its slot). Later pins of a register win.
    pub asm_pins: Probed<Vec<(u8, ir::Val)>, { W::PrAsmPins as usize }>,
    /// Callable metadata belongs to declarations, never structural `TypeIds`.
    pub(in crate::sema) callable_entities:
        Probed<HashMap<EntityId, Arc<ProcTypeParams>>, { W::PrCallableEntities as usize }>,
    pub(in crate::sema) callable_fields:
        Probed<HashMap<(StructId, usize), Arc<ProcTypeParams>>, { W::PrCallableFields as usize }>,
    /// What each `#modify` block an editor compile ran returned, by the block and its inputs:
    /// once compile-time code no longer runs (`Compiler::release_lowered_code`), a body checked
    /// again (`Compiler::ide_replace_body`) is answered from it.
    pub(in crate::sema) modify_results:
        Probed<HashMap<ModifyKey, ModifyResult>, { W::PrModifyResults as usize }>,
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
            let results = std::mem::take(&mut *self.modify_results);

            for ((mut span, scope, values), result) in results {
                r.span(&mut span);
                self.modify_results.insert((span, scope, values), result);
            }
        }
    }
}

#[cfg(test)]
mod scramble_tests {
    use std::rc::Rc;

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
        let mut compiler = Compiler::new(options, Rc::new(fs));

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
