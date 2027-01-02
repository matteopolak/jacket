//! The loop over one function: block labels, the prologue, each instruction, `end_inst`, and the
//! target's end of function.
use jaic::abi::{Arch, SigPlan};
use jaic::ir::{
    BlockId, CallInst, Func, Inst, IntrinsicInst, LlvmIntrinsic, Program, Sig, Term, Ty,
};
use jaic::target::Target;
use jaic_asm::Code;
use jaic_object::{FrameDesc, SymId};

use super::analysis::Analysis;
use super::calls::{CallTarget, bind_params, lower_call};
use super::cx::{Addr, FuncCx, Moves};
use super::frame::FrameLayout;
use crate::Error;
use crate::abi::{CallConv, CallPlan, PieceTy};
use crate::check::Refusal;
use crate::reg::{PReg, RegInfo};
use crate::symbols::Symbols;

/// What every function of a program shares.
pub struct Env<'p> {
    pub program: &'p Program,
    pub symbols: &'p Symbols<'p>,
    pub conv: &'static dyn CallConv,
    pub arch: Arch,
    pub target: Target,
    /// The register allocator to run on.
    pub allocator: super::alloc::Choice,
    /// The plans made so far, by signature.
    pub plans: PlanCache,
    /// Whether to keep what the debug information needs ([`Debug`]).
    pub debug: bool,
    /// The functions of earlier builds, when the build keeps them.
    pub(crate) cache: Option<&'p crate::cache::CodeCache>,
}

/// What lowering one function learned for its debug information; the caller adds the function's
/// index, name and sizes (see `units`).
pub struct Debug {
    /// One entry per `Inst::Loc`, in the order the markers were lowered.
    pub locs: Vec<jaic_dwarf::SrcLoc>,
    /// Code ranges `[start, end)` and the `locs` entry each is at, in address order. The last ends
    /// where the body ends, before any out-of-line stubs.
    pub ranges: Vec<(u32, u32, u32)>,
    /// Per `FuncDebug::vars` entry of the function: its offset from the frame pointer and whether
    /// that holds its address, or `None` when it has no home yet.
    pub vars: Vec<Option<(i64, bool)>>,
}

/// Call plans by signature, shared by the threads that lower a program's functions: a program
/// has few signatures, and each is planned once. A call of a function or foreign symbol finds
/// its plan by the callee's index, without hashing the signature.
#[derive(Default)]
pub struct PlanCache {
    by_sig: std::sync::Mutex<jaic::fxhash::HashMap<Sig, std::sync::Arc<CallPlan>>>,
    /// Per function, made on first use.
    funcs: PlanTable,
    /// Per foreign symbol, made on first use.
    foreigns: PlanTable,
}

/// Plans by callee index, the table made on first use.
type PlanTable = std::sync::OnceLock<Vec<std::sync::OnceLock<std::sync::Arc<CallPlan>>>>;

impl Env<'_> {
    /// The locations for `sig`, planned on first use.
    pub fn plan(&self, sig: &Sig) -> std::sync::Arc<CallPlan> {
        let cache = || {
            self.plans
                .by_sig
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };

        if let Some(plan) = cache().get(sig) {
            return plan.clone();
        }

        let layout = self.target.data_layout();
        let plan = std::sync::Arc::new(self.conv.plan(sig, &SigPlan::new(sig, self.arch, &layout)));

        cache().insert(sig.clone(), plan.clone());
        plan
    }

    /// The plan of a call of `callee` with its own signature `sig` (not a variadic call's), by
    /// the callee's index; `None` for an indirect call.
    pub fn callee_plan(&self, callee: &jaic::ir::Callee, sig: &Sig) -> Option<&CallPlan> {
        let program = self.program;
        let (table, len, index) = match callee {
            // A function may be only reserved: its id can pass the lowered ones.
            jaic::ir::Callee::Func(id) => (
                &self.plans.funcs,
                program.funcs.len().max(program.reserved_sigs.len()),
                id.0 as usize,
            ),
            jaic::ir::Callee::Foreign(id) => {
                (&self.plans.foreigns, program.foreigns.len(), id.0 as usize)
            }
            jaic::ir::Callee::Indirect(..) => return None,
        };
        let table = table.get_or_init(|| (0..len).map(|_| std::sync::OnceLock::new()).collect());

        Some(table.get(index)?.get_or_init(|| self.plan(sig)))
    }
}

/// A machine target of the lowering. Everything a part of `func/` needs from an ISA.
pub trait TargetLower: Moves {
    fn reg_info(&self) -> &'static RegInfo;

    /// Why this target cannot compile `inst`, if it cannot. `check::scan` asks for every instruction.
    fn refuses(func: &Func, inst: &Inst, target: Target) -> Option<Refusal>
    where
        Self: Sized;

    /// The same for how a block ends.
    fn refuses_term(func: &Func, term: &Term, target: Target) -> Option<Refusal>
    where
        Self: Sized;

    /// The same for the function as a whole (its signature, its slots).
    fn refuses_func(func: &Func, target: Target) -> Option<Refusal>
    where
        Self: Sized;

    /// The emitter, for labels, positions and the finished code.
    fn code(&mut self) -> &mut dyn Code;

    /// The prologue with a patchable frame size.
    fn begin(&mut self, cx: &mut FuncCx<'_>);

    /// `block` starts here (its label is bound): state that follows blocks (null checks) resets.
    fn enter_block(&mut self, cx: &mut FuncCx<'_>, block: BlockId) {
        let _ = (cx, block);
    }

    /// An `Inst::Loc`, after its line row is marked: where failed checks say they are.
    fn loc(&mut self, inst: &Inst) {
        let _ = inst;
    }

    /// A call of a foreign `#intrinsic "llvm.*"` procedure, which the target lowers itself.
    fn llvm_intrinsic(&mut self, cx: &mut FuncCx<'_>, op: LlvmIntrinsic, call: &CallInst) {
        let _ = (cx, op, call);

        unreachable!("`check::scan` refuses `llvm.*` procedures on this target");
    }

    /// Everything but `Call`, `Intrinsic` and `Loc`.
    fn inst(&mut self, cx: &mut FuncCx<'_>, inst: &Inst);

    /// An `#asm` block; a target that refuses it never gets here.
    fn asm(&mut self, cx: &mut FuncCx<'_>, asm: &jaic::ir::asm::AsmInst) {
        let _ = (cx, asm);

        unreachable!("`refuses` turns `#asm` blocks away on this target");
    }

    fn intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst);

    /// The code the body reaches out of line, after it: each piece marked with the line it is
    /// for, so that a debugger stopped under it is at that line.
    fn out_of_line(&mut self, cx: &mut FuncCx<'_>) {
        let _ = cx;
    }

    /// `next` is the block emitted after this one, for fall-through.
    fn term(&mut self, cx: &mut FuncCx<'_>, term: &Term, next: Option<BlockId>);

    fn call(&mut self, target: CallTarget, plan: &CallPlan);

    /// Stores the outgoing argument in `src` at `sp_offset` from the stack pointer.
    fn store_stack_arg(&mut self, ty: Ty, sp_offset: u32, src: PReg) {
        let _ = (ty, sp_offset, src);

        unreachable!("`check::scan` refuses stack arguments on this target");
    }

    /// Zero-extends the narrow integer `ty` in `r`: C leaves the bits above it undefined, and
    /// the lowering reads whole registers.
    fn zero_extend(&mut self, ty: Ty, r: PReg);

    /// Widens the narrow integer `ty` in `r` for a C callee or caller that reads more of the
    /// register: by its sign when `signed`, else with zeros.
    fn extend_c(&mut self, ty: Ty, signed: bool, r: PReg);

    /// Loads the incoming parameter at `offset` in the caller's outgoing area into `dst`.
    fn load_param(&mut self, ty: Ty, dst: PReg, offset: u32) {
        let _ = (ty, dst, offset);

        unreachable!("`check::scan` refuses stack parameters on this target");
    }

    /// Copies `size` bytes from `src` to `dst` (a by-value aggregate's copy).
    fn copy_bytes(&mut self, cx: &mut FuncCx<'_>, dst: &Addr, src: &Addr, size: u64) {
        let _ = (cx, dst, src, size);

        unreachable!("`check::scan` refuses by-value aggregates on this target");
    }

    /// A register `copy_bytes` takes as the base of its source without allocating one, so a
    /// call with many by-value copies needs no allocatable register per copy. `None`: the
    /// source is an allocated register.
    fn copy_source(&self) -> Option<PReg> {
        None
    }

    /// A register `load_piece`, `load_bytes` and `copy_bytes` take as the base of an aggregate
    /// argument passed in pieces, without allocating one; with it, a piece on the stack is
    /// copied by `copy_bytes`, which must then hold no allocated register. `None`: an allocated
    /// register.
    fn piece_source(&self) -> Option<PReg> {
        None
    }

    /// Loads the piece of an aggregate at `addr` into `dst`.
    fn load_piece(&mut self, piece: PieceTy, dst: PReg, addr: &Addr) {
        let _ = (piece, dst, addr);

        unreachable!("`check::scan` refuses by-value aggregates on this target");
    }

    /// Stores the piece in `src` at `addr`.
    fn store_piece(&mut self, piece: PieceTy, addr: &Addr, src: PReg) {
        let _ = (piece, addr, src);

        unreachable!("`check::scan` refuses by-value aggregates on this target");
    }

    /// Loads the first `bytes` bytes (1 to 7) of an integer piece at `addr` into `dst`, reading
    /// nothing past them: the last piece of an aggregate whose size is not a multiple of 8.
    /// `addr` may be based on `dst`. The default reads the whole eightbyte.
    fn load_bytes(&mut self, dst: PReg, addr: &Addr, bytes: u32) {
        let _ = bytes;

        self.load_piece(PieceTy::I64, dst, addr);
    }

    /// Stores the low `bytes` bytes (1 to 7) of the integer register `src` at `addr`: the last
    /// piece of an aggregate whose size is not a multiple of 8.
    fn store_bytes(&mut self, addr: &Addr, src: PReg, bytes: u32) {
        let _ = (addr, src, bytes);

        unreachable!("`check::scan` refuses by-value aggregates on this target");
    }

    /// Moves the bits of a float of type `ty` between a float and an integer register, the way
    /// the registers' classes say: a variadic float passed in an integer register, or such a
    /// parameter received.
    fn move_bits(&mut self, ty: Ty, dst: PReg, src: PReg) {
        let _ = (ty, dst, src);

        unreachable!("`check::scan` refuses floats in integer registers on this target");
    }

    /// Loads a result the callee left at `sp_offset` from the stack pointer into `dst`.
    fn load_stack_result(&mut self, ty: Ty, dst: PReg, sp_offset: u32) {
        let _ = (ty, dst, sp_offset);

        unreachable!("`check::scan` refuses results past the return registers on this target");
    }

    /// Pushes the 80-bit x87 `long double` at `addr` onto the x87 stack: an x87 result into
    /// `st(0)` before the return.
    fn load_x87(&mut self, addr: &Addr) {
        let _ = addr;

        unreachable!("`check::scan` refuses x87 results on this target");
    }

    /// Stores `st(0)` as an 80-bit `long double` at `addr` and pops it: a call's x87 result.
    fn store_x87(&mut self, addr: &Addr) {
        let _ = addr;

        unreachable!("`check::scan` refuses x87 results on this target");
    }

    /// Out-of-line code, then the frame-size patch. Returns what the unwind tables need.
    fn end(&mut self, cx: &mut FuncCx<'_>, frame: &FrameLayout) -> FrameDesc;
}

/// Lowers `func` (whose symbol is `sym`) into `t`'s emitter, which is cleared first. Afterwards
/// `t.code().product()` is the function.
///
/// # Errors
/// A label that could not be resolved.
pub fn lower_func<T: TargetLower>(
    t: &mut T,
    env: &Env<'_>,
    analysis: &mut Analysis,
    func: &Func,
    sym: SymId,
) -> Result<FrameDesc, Error> {
    lower_func_debug(t, env, analysis, func, sym, None).map(|(desc, _)| desc)
}

/// [`lower_func`], and with `original` (the function as the front end made it, whose
/// `debug` names the variables) what the debug information needs.
///
/// # Errors
/// A label that could not be resolved.
pub fn lower_func_debug<T: TargetLower>(
    t: &mut T,
    env: &Env<'_>,
    analysis: &mut Analysis,
    func: &Func,
    sym: SymId,
    original: Option<&Func>,
) -> Result<(FrameDesc, Option<Debug>), Error> {
    let mut locs = Vec::new();

    analysis.run_with(func, &|inst| env.symbols.direct_address(inst));
    t.code().clear();

    let order = std::mem::take(&mut analysis.layout.order);
    let mut labels = analysis.take_labels();

    labels.extend((0..func.blocks.len()).map(|_| t.code().label()));

    let mut cx: FuncCx<'_> = FuncCx::new(func, analysis, t.reg_info(), sym, labels);
    let plan = cx.plan(env, &func.sig);

    t.begin(&mut cx);
    bind_params(t, &mut cx, &plan);

    for (at, &b) in order.iter().enumerate() {
        let block = &func.blocks[b as usize];

        t.code().bind(cx.block_label(BlockId(b)));
        t.enter_block(&mut cx, BlockId(b));

        for inst in &block.insts {
            match inst {
                Inst::Call(call) => lower_call(t, &mut cx, env, call),
                Inst::Intrinsic(call) => t.intrinsic(&mut cx, call),
                Inst::Asm(asm) => t.asm(&mut cx, asm),
                Inst::Loc {
                    ..
                } => {
                    let at = t.code().pos();

                    if let (
                        true,
                        Inst::Loc {
                            line,
                            col,
                            file,
                            scope,
                        },
                    ) = (original.is_some(), inst)
                    {
                        locs.push(jaic_dwarf::SrcLoc {
                            file: *file,
                            line: *line,
                            col: *col,
                            scope: *scope,
                        });
                    }

                    cx.mark_line(at);
                    t.loc(inst);
                }
                _ if absorbed(&cx, inst) => {}
                _ => t.inst(&mut cx, inst),
            }

            cx.end_inst(t);
        }

        let next = order.get(at + 1).map(|&b| BlockId(b));

        t.term(&mut cx, &block.term, next);
        cx.end_inst(t);
    }

    t.out_of_line(&mut cx);

    let body_end = t.code().pos();
    let debug = original.map(|original| Debug {
        ranges: line_ranges(cx.lines(), body_end),
        vars: var_homes(original, &mut cx),
        locs,
    });
    let layout = cx.frame.layout();
    let desc = t.end(&mut cx, &layout);

    t.code()
        .resolve()
        .map_err(|e| Error::Failed(format!("in '{}': {e}", func.display_name())))?;
    drop(cx);
    analysis.layout.order = order;

    Ok((desc, debug))
}

/// Whether `inst` defines a lazy constant or address, which its uses absorb or make where they
/// need it, so nothing is emitted for it. A lazy `Cmp` still goes to the target, which emits it
/// unless its `Branch` absorbs it (`FuncCx::lazy_def`).
fn absorbed(cx: &FuncCx<'_>, inst: &Inst) -> bool {
    match inst {
        Inst::IConst {
            dst, ..
        }
        | Inst::SlotAddr {
            dst, ..
        }
        | Inst::GlobalAddr {
            dst, ..
        }
        | Inst::FuncAddr {
            dst, ..
        }
        | Inst::PtrAdd {
            dst, ..
        } => cx.is_lazy(*dst),
        _ => false,
    }
}

/// The code ranges of the `Inst::Loc` markers `lines` (code position, marker number), the last
/// ending at `end`. A marker with no code before the next one has no range.
fn line_ranges(lines: &[(u32, u32)], end: u32) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::with_capacity(lines.len());

    for (i, &(start, n)) in lines.iter().enumerate() {
        let stop = lines.get(i + 1).map_or(end, |&(next, _)| next);

        if start < stop {
            out.push((start, stop, n));
        }
    }

    out
}

/// The frame-pointer offset of each named variable of `original`: its stack slot, or for one
/// whose address is another value (an aggregate parameter arrives by pointer) the home that value
/// is stored in at its definition, which holds its address. A repeat of a variable (the same
/// name, scope and place) is left out.
fn var_homes(original: &Func, cx: &mut FuncCx<'_>) -> Vec<Option<(i64, bool)>> {
    let Some(debug) = original.debug.as_deref() else {
        return Vec::new();
    };
    // Per value: 1 + the slot it is the address of.
    let mut slot_of = vec![0u32; original.vals.len()];

    for block in &original.blocks {
        for inst in &block.insts {
            if let Inst::SlotAddr {
                dst,
                slot,
            } = inst
            {
                slot_of[dst.0 as usize] = slot.0 + 1;
            }
        }
    }

    fn key(var: &jaic::ir::DebugVar) -> (&str, u32, u32, u32, u32) {
        (var.name.as_str(), var.scope, var.line, var.col, var.arg)
    }

    // A few variables are compared with those before them; many go through a set.
    let mut seen = jaic::fxhash::HashSet::default();
    let few = debug.vars.len() <= 16;
    let mut homes = Vec::with_capacity(debug.vars.len());

    for (i, var) in debug.vars.iter().enumerate() {
        let repeat = if few {
            debug.vars[..i]
                .iter()
                .any(|earlier| key(earlier) == key(var))
        } else {
            !seen.insert(key(var))
        };

        if repeat {
            homes.push(None);
        } else if let Some(slot) = slot_of
            .get(var.addr.0 as usize)
            .and_then(|s| s.checked_sub(1))
        {
            homes.push(Some((
                i64::from(cx.frame_offset(jaic::ir::SlotId(slot))),
                var.indirect,
            )));
        } else {
            homes.push(Some((i64::from(cx.home(var.addr)), true)));
        }
    }

    homes
}
