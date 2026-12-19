//! One IR function to a wasm function body.
//!
//! Values: an IR value is a wasm local, except that
//!
//! - constants, slot addresses and symbol addresses are written again at each use;
//! - a pure value used once, later in its own block, is written where it is used, so it stays on
//!   the operand stack (a load only when nothing that writes memory lies in between and loads
//!   are not null-checked). Its operands are then read at that use, which is what the last-use
//!   positions measure;
//! - a local whose value is used only in its own block is free again after its last use, for the
//!   next value of its type.
//!
//! `I8` and `I16` values are `i32`s whose bits above the type's width may be anything; whatever
//! reads those bits (compares, divisions, right shifts, widening) extends first. Slots live in a
//! frame on the shadow stack (`__stack_pointer`), addressed from a local holding its base.
//! Control flow is the structured code of [`super::cfg`].
use jaic::abi::{Arch, ParamPlan, Passing, RetPlan, SigPlan};
use jaic::ir::{
    BinOp, BlockId, ConvOp, Func, Inst, NullChecks, Program, Sig, Term, Ty, UnOp, Val, inst_vals,
    term_uses,
};
use jaic::layout::DataLayout;
use jaic_object::{SymId, WasmTy};

use super::LlvmCall;
use super::cfg::{self, Ctl, Exit};
use super::emit::{Emit, FuncType, Mem, Op};
use crate::Error;
use crate::symbols::Symbols;

mod arith;
mod calls;
mod debug;
mod intrinsics;
mod memory;
mod strcmp;
mod wide;

use arith::int_ops;
pub use calls::call_site_sig;
use calls::{piece_store, piece_ty, vararg_cell};
pub use debug::Debug;
pub use wide::wide_int_inline;

const NONE: u32 = u32::MAX;

/// How deep a tree of values written at their use may get before one is kept in a local.
const MAX_TREE: u32 = 32;

/// A `Copy` or `Zero` of at most this many bytes is written as loads and stores.
const INLINE_COPY: u64 = 64;

/// Symbols the wasm code needs besides the program's.
pub struct Extra {
    /// `__stack_pointer`, the global holding the shadow stack's top.
    pub stack_pointer: SymId,
    /// `__indirect_function_table`, the table `call_indirect` goes through.
    pub table: SymId,
    /// `sin`, `cos`, `fma` of `f64`, then the same of `f32`.
    pub libm: [SymId; 6],
    /// `Runtime_Support`'s `wasm_write_string(count, data, to_stderr)`.
    pub write_string: SymId,
    /// The file paths failed checks report, one after another with a zero after each, and the
    /// offset of each `Program::file_paths` entry.
    pub check_files: Option<(SymId, Vec<u32>)>,
    /// The names of all of these, for the text emitter.
    pub names: Vec<(SymId, String)>,
}

/// What every function of the program shares.
pub struct Shared<'p> {
    pub program: &'p Program,
    pub symbols: &'p Symbols<'p>,
    pub layout: DataLayout,
    pub wasm64: bool,
    pub extra: Extra,
    /// A symbol with each signature an indirect call has, for `call_indirect`'s type index.
    pub types: Vec<(FuncType, SymId)>,
    /// Per foreign symbol, the program's own function of that name, which it is (on wasm the C
    /// library is Jai code in the same module), and whether their wasm signatures agree.
    pub defined_foreigns: Vec<Option<(SymId, bool)>>,
}

impl Shared<'_> {
    /// Writes the name of `sym` as the text emitter spells it.
    pub fn name(&self, sym: SymId, out: &mut String) {
        match self.extra.names.iter().find(|(s, _)| *s == sym) {
            Some((_, name)) => out.push_str(name),
            None => self.symbols.write_name(sym, out),
        }
    }

    /// The symbol a foreign procedure or variable is reached through.
    pub fn foreign(&self, id: jaic::ir::ForeignId) -> SymId {
        self.defined_foreigns
            .get(id.0 as usize)
            .copied()
            .flatten()
            .map_or_else(|| self.symbols.foreign(id).0, |(sym, _)| sym)
    }

    /// Whether foreign `id` is a function of the program with another wasm signature: a call to
    /// it traps, as the stub `wasm-ld` puts in such a call does.
    pub fn foreign_mismatch(&self, id: jaic::ir::ForeignId) -> bool {
        matches!(
            self.defined_foreigns.get(id.0 as usize),
            Some(Some((_, false)))
        )
    }

    /// The symbol whose signature is `ty`, declared for an indirect call.
    ///
    /// # Panics
    /// When no indirect call of the program has that signature.
    pub fn type_sym(&self, ty: &FuncType) -> SymId {
        self.types
            .iter()
            .find(|(t, _)| t == ty)
            .map(|(_, s)| *s)
            .expect("every indirect call's signature has a type symbol")
    }

    /// The value type of a pointer.
    pub fn ptr(&self) -> WasmTy {
        if self.wasm64 {
            WasmTy::I64
        } else {
            WasmTy::I32
        }
    }

    /// The value type an IR value of `ty` is.
    pub fn wty(&self, ty: Ty) -> WasmTy {
        match ty {
            Ty::I8 | Ty::I16 | Ty::I32 => WasmTy::I32,
            Ty::I64 => WasmTy::I64,
            Ty::F32 => WasmTy::F32,
            Ty::F64 => WasmTy::F64,
            Ty::Ptr => self.ptr(),
            Ty::F80 | Ty::F128 => unreachable!("no value is a wide float"),
        }
    }

    /// The plan of `sig` on wasm.
    pub fn plan(&self, sig: &Sig) -> SigPlan {
        SigPlan::new(sig, Arch::Wasm, &self.layout)
    }

    /// The wasm signature of `sig`, as a call and as the callee see it. A C aggregate travels as
    /// its one scalar or by pointer; a result past one goes through the hidden pointer; the
    /// variadic arguments of a C-variadic call are in a buffer whose address is the last
    /// parameter.
    pub fn signature(&self, sig: &Sig, plan: &SigPlan) -> FuncType {
        let ptr = self.ptr();
        let mut params = Vec::with_capacity(sig.params.len() + 1);
        let sret = matches!(plan.ret, RetPlan::Sret);

        if sret && !plan.ret_after_this {
            params.push(ptr);
        }

        for (i, p) in plan.params.iter().take(plan.fixed).enumerate() {
            match p {
                ParamPlan::Scalar(ty) => params.push(self.wty(*ty)),
                ParamPlan::Agg(_, Passing::Registers(pieces)) => {
                    params.extend(pieces.iter().map(|p| piece_ty(p.ty)));
                }
                ParamPlan::Agg(..) => params.push(ptr),
                ParamPlan::Dropped => {}
            }

            if sret && plan.ret_after_this && i == 0 {
                params.push(ptr);
            }
        }

        if plan.variadic {
            params.push(ptr);
        }

        let results = match &plan.ret {
            RetPlan::Scalars(tys) => tys.iter().map(|&t| self.wty(t)).collect(),
            RetPlan::Registers(_, pieces) => pieces.iter().map(|p| piece_ty(p.ty)).collect(),
            RetPlan::Sret => Vec::new(),
        };

        FuncType {
            params,
            results,
        }
    }
}

fn narrow(ty: Ty) -> bool {
    matches!(ty, Ty::I8 | Ty::I16)
}

fn width_mask(ty: Ty) -> i32 {
    if ty == Ty::I8 {
        0xff
    } else {
        0xffff
    }
}


/// How a value is had.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Kept in its local.
    Local,
    /// Written again at each use (a constant or an address).
    Remat,
    /// Written once, at its only use.
    Deferred,
}

#[derive(Clone, Copy)]
struct Info {
    kind: Kind,
    uses: u32,
    /// The position its last use is written at.
    last_use: u32,
    /// Used outside the block that defines it (parameters always are).
    crosses: bool,
    local: u32,
    /// (block, index) of the defining instruction; `NONE` for a parameter.
    def: (u32, u32),
}

/// Reusable memory for [`compile`].
#[derive(Default)]
pub struct Scratch {
    info: Vec<Info>,
    use_pos: Vec<u32>,
    emit_at: Vec<u32>,
    effects: Vec<u32>,
    depth: Vec<u32>,
    exits: Vec<Exit>,
    ctl: Vec<Ctl>,
    cfg: cfg::Scratch,
    locals: Vec<WasmTy>,
    free: [Vec<u32>; 4],
    dying: Vec<u32>,
    temps: Vec<u32>,
    slot_off: Vec<u64>,
}

fn ty_index(t: WasmTy) -> usize {
    match t {
        WasmTy::I32 => 0,
        WasmTy::I64 => 1,
        WasmTy::F32 => 2,
        WasmTy::F64 => 3,
    }
}

/// Whether `inst` reads or writes memory or has another effect a load must not move across.
fn writes(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::Store { .. }
            | Inst::Copy { .. }
            | Inst::Zero { .. }
            | Inst::Call(_)
            | Inst::Intrinsic(_)
    )
}

/// Whether the value `inst` defines may be written at its use instead.
fn deferrable(inst: &Inst) -> bool {
    match inst {
        Inst::Bin {
            op, ..
        } => !matches!(op, BinOp::SDiv | BinOp::UDiv | BinOp::SRem | BinOp::URem),
        Inst::Un {
            ..
        }
        | Inst::Cmp {
            ..
        }
        | Inst::Conv {
            ..
        }
        | Inst::PtrAdd {
            ..
        } => true,
        Inst::Load {
            ..
        } => true,
        _ => false,
    }
}

fn remat(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::IConst { .. }
            | Inst::FConst { .. }
            | Inst::SlotAddr { .. }
            | Inst::GlobalAddr { .. }
            | Inst::FuncAddr { .. }
            | Inst::ForeignAddr { .. }
    )
}

fn single_def(inst: &Inst) -> Option<Val> {
    let mut out = None;
    let mut n = 0;

    inst_vals(
        inst,
        &mut |v| {
            out = Some(v);
            n += 1;
        },
        &mut |_| {},
    );

    if n == 1 {
        out
    } else {
        None
    }
}

/// Lowers `func`, whose symbol is `sym`, into `e`. `e` is cleared first and finished at the end.
///
/// # Errors
/// An irreducible block graph.
pub fn compile<E: Emit>(
    func: &Func,
    sym: SymId,
    sh: &Shared<'_>,
    scratch: &mut Scratch,
    e: &mut E,
) -> Result<(), Error> {
    compile_debug(func, sym, sh, scratch, e, None).map(|_| ())
}

/// [`compile`], and with `original` (the function as the front end made it, whose `debug`
/// names the variables) what the debug information needs.
///
/// # Errors
/// An irreducible block graph.
pub fn compile_debug<E: Emit>(
    func: &Func,
    sym: SymId,
    sh: &Shared<'_>,
    scratch: &mut Scratch,
    e: &mut E,
    original: Option<&Func>,
) -> Result<Option<Debug>, Error> {
    e.clear();
    scratch.locals.clear();
    scratch.free.iter_mut().for_each(Vec::clear);
    scratch.dying.clear();
    scratch.temps.clear();

    let mut l = Lower {
        f: func,
        sh,
        e,
        s: scratch,
        ptr: sh.ptr(),
        np: 0,
        fp: NONE,
        sp0: NONE,
        frame: 0,
        align: 16,
        param_cells: 0,
        call_area: 0,
        ret_area: 0,
        loc: (func.source_file, 0),
        checks: NullChecks::new(func),
        pos: 0,
        block_start: Vec::new(),
        plan: sh.plan(&func.sig),
        sig: FuncType {
            params: Vec::new(),
            results: Vec::new(),
        },
        debug: original.map(|o| debug::State::new(o, func.sig.params.len() as u32)),
    };

    l.sig = sh.signature(&func.sig, &l.plan);
    l.np = l.sig.params.len() as u32;
    l.e.start(sym, &l.sig.params, &l.sig.results);
    l.analyse();
    l.structure()?;
    l.layout_frame();
    l.prologue();
    l.walk();

    let locals = std::mem::take(&mut l.s.locals);

    l.e.finish(&locals);
    l.s.locals = locals;
    Ok(l.debug_finish())
}

struct Lower<'a, 'p, E: Emit> {
    f: &'a Func,
    sh: &'a Shared<'p>,
    e: &'a mut E,
    s: &'a mut Scratch,
    ptr: WasmTy,
    /// Wasm parameters.
    np: u32,
    /// The local holding the frame's base, and the one holding the stack pointer on entry.
    fp: u32,
    sp0: u32,
    frame: u64,
    /// The frame's alignment; above 16 the base is rounded down at entry.
    align: u64,
    /// Offset in the frame of one 8-byte cell per incoming aggregate passed as scalars.
    param_cells: u64,
    /// Offsets in the frame of the call area and of the C result.
    call_area: u64,
    ret_area: u64,
    loc: (u32, u32),
    checks: NullChecks,
    /// The position of the instruction being written.
    pos: u32,
    block_start: Vec<u32>,
    plan: SigPlan,
    sig: FuncType,
    /// What the debug information needs, when the build has it.
    debug: Option<debug::State>,
}

impl<E: Emit> Lower<'_, '_, E> {
    fn ty(&self, v: Val) -> Ty {
        self.f.vals[v.0 as usize]
    }

    fn wty(&self, v: Val) -> WasmTy {
        self.sh.wty(self.ty(v))
    }

    fn inst_at(&self, (b, i): (u32, u32)) -> &Inst {
        &self.f.blocks[b as usize].insts[i as usize]
    }

    fn def_inst(&self, v: Val) -> Option<&Inst> {
        let d = self.s.info[v.0 as usize].def;

        (d.0 != NONE).then(|| self.inst_at(d))
    }

    // ---- analysis -------------------------------------------------------------------------

    fn analyse(&mut self) {
        let f = self.f;
        let n = f.vals.len();
        let s = &mut *self.s;

        s.info.clear();
        s.info.resize(
            n,
            Info {
                kind: Kind::Local,
                uses: 0,
                last_use: 0,
                crosses: false,
                local: NONE,
                def: (NONE, NONE),
            },
        );
        s.use_pos.clear();
        s.use_pos.resize(n, 0);

        let mut def_block = vec![NONE; n];
        let (mut defs, mut uses) = (Vec::new(), Vec::new());

        for p in 0..f.sig.params.len().min(n) {
            s.info[p].crosses = true;
            def_block[p] = 0;
        }

        self.block_start.clear();

        let mut pos = 0u32;

        for (b, block) in f.blocks.iter().enumerate() {
            self.block_start.push(pos);

            for (i, inst) in block.insts.iter().enumerate() {
                defs.clear();
                uses.clear();
                inst_vals(inst, &mut |v| defs.push(v), &mut |v| uses.push(v));

                for &v in &uses {
                    let info = &mut s.info[v.0 as usize];

                    info.uses += 1;
                    info.crosses |= def_block[v.0 as usize] != b as u32;
                    s.use_pos[v.0 as usize] = pos;
                }

                for &v in &defs {
                    def_block[v.0 as usize] = b as u32;
                    s.info[v.0 as usize].def = (b as u32, i as u32);

                    if remat(inst) {
                        s.info[v.0 as usize].kind = Kind::Remat;
                    }
                }

                pos += 1;
            }

            term_uses(&block.term, &mut |v| {
                let info = &mut s.info[v.0 as usize];

                info.uses += 1;
                info.crosses |= def_block[v.0 as usize] != b as u32;
                s.use_pos[v.0 as usize] = pos;
            });
            pos += 1;
        }

        self.block_start.push(pos);
        s.emit_at.clear();
        s.emit_at.extend(0..pos);
        s.effects.clear();
        s.effects.resize(pos as usize + 1, 0);

        // effects[p]: how many instructions before position p (in its block) write memory.
        for (b, block) in f.blocks.iter().enumerate() {
            let start = self.block_start[b] as usize;

            for (i, inst) in block.insts.iter().enumerate() {
                s.effects[start + i + 1] = s.effects[start + i] + u32::from(writes(inst));
            }
        }

        let checked = f.null_checks;

        // Which single-use values are written at their use, last instruction first, so a use's
        // own position is known when its operands are decided.
        for (b, block) in f.blocks.iter().enumerate() {
            let start = self.block_start[b];

            for (i, inst) in block.insts.iter().enumerate().rev() {
                let p = start + i as u32;
                let Some(v) = single_def(inst) else {
                    continue;
                };
                let info = s.info[v.0 as usize];

                if info.kind != Kind::Local || info.uses != 1 || info.crosses || !deferrable(inst) {
                    continue;
                }

                let at = s.emit_at[s.use_pos[v.0 as usize] as usize];

                if matches!(inst, Inst::Load { .. })
                    && (checked || s.effects[at as usize] != s.effects[p as usize + 1])
                {
                    continue;
                }

                s.info[v.0 as usize].kind = Kind::Deferred;
                s.emit_at[p as usize] = at;
            }
        }

        // Bound the depth of the trees: a deferred value too deep is kept in a local.
        s.depth.clear();
        s.depth.resize(n, 0);

        for block in &f.blocks {
            for inst in &block.insts {
                let Some(v) = single_def(inst) else {
                    continue;
                };

                if s.info[v.0 as usize].kind != Kind::Deferred {
                    continue;
                }

                let mut d = 0;

                inst_vals(inst, &mut |_| {}, &mut |u| {
                    if s.info[u.0 as usize].kind == Kind::Deferred {
                        d = d.max(s.depth[u.0 as usize]);
                    }
                });
                s.depth[v.0 as usize] = d + 1;

                if d + 1 > MAX_TREE {
                    s.info[v.0 as usize].kind = Kind::Local;
                    s.depth[v.0 as usize] = 0;
                }
            }
        }

        // Where each instruction is written, now that the deferred ones are settled.
        for (b, block) in f.blocks.iter().enumerate() {
            let start = self.block_start[b];

            for (i, inst) in block.insts.iter().enumerate().rev() {
                let p = start + i as u32;

                s.emit_at[p as usize] = p;

                if let Some(v) = single_def(inst)
                    && s.info[v.0 as usize].kind == Kind::Deferred
                {
                    s.emit_at[p as usize] = s.emit_at[s.use_pos[v.0 as usize] as usize];
                }
            }
        }

        // The last uses, at the positions they are written.
        let mut pos = 0u32;

        for block in &f.blocks {
            for inst in &block.insts {
                let at = s.emit_at[pos as usize];

                inst_vals(inst, &mut |_| {}, &mut |u| {
                    let info = &mut s.info[u.0 as usize];

                    info.last_use = info.last_use.max(at);
                });
                pos += 1;
            }

            term_uses(&block.term, &mut |u| {
                let info = &mut s.info[u.0 as usize];

                info.last_use = info.last_use.max(pos);
            });
            pos += 1;
        }
    }

    fn structure(&mut self) -> Result<(), Error> {
        let s = &mut *self.s;

        s.exits.clear();

        for block in &self.f.blocks {
            s.exits.push(match &block.term {
                Term::Jump(t) => Exit::Jump(t.0),
                Term::Branch {
                    then_block,
                    else_block,
                    ..
                } => Exit::Branch(then_block.0, else_block.0),
                Term::Switch {
                    cases,
                    default,
                    ..
                } => Exit::Switch(cases.iter().map(|c| c.1.0).chain([default.0]).collect()),
                Term::Ret(_) => Exit::Return,
                Term::Unreachable => Exit::Unreachable,
            });
        }

        cfg::structure(&s.exits, &mut s.cfg, &mut s.ctl)
            .map_err(|e| Error::Failed(format!("in '{}': {e}", self.f.display_name())))
    }

    // ---- locals -----------------------------------------------------------------------------

    fn new_local(&mut self, ty: WasmTy) -> u32 {
        if let Some(i) = self.s.free[ty_index(ty)].pop() {
            return i;
        }

        self.s.locals.push(ty);
        self.np + self.s.locals.len() as u32 - 1
    }

    fn local_ty(&self, i: u32) -> WasmTy {
        if i < self.np {
            self.sig.params[i as usize]
        } else {
            self.s.locals[(i - self.np) as usize]
        }
    }

    /// A local free until the end of the instruction.
    fn temp(&mut self, ty: WasmTy) -> u32 {
        let i = self.new_local(ty);

        self.s.temps.push(i);
        i
    }

    /// The end of an instruction: its temporaries and the values it used last are free.
    fn end_inst(&mut self) {
        while let Some(t) = self.s.temps.pop() {
            let ty = self.local_ty(t);

            self.s.free[ty_index(ty)].push(t);
        }

        while let Some(v) = self.s.dying.pop() {
            let info = &mut self.s.info[v as usize];

            if info.local != NONE {
                let (local, ty) = (info.local, self.sh.wty(self.f.vals[v as usize]));

                info.local = NONE;
                self.s.free[ty_index(ty)].push(local);
            }
        }
    }

    /// Stores the value on the stack as `v`'s.
    fn define(&mut self, v: Val) {
        let info = self.s.info[v.0 as usize];

        if info.uses == 0 {
            self.e.op(Op::Drop);
            return;
        }

        let local = self.new_local(self.wty(v));

        self.s.info[v.0 as usize].local = local;
        self.e.local_set(local);
    }

    // ---- frame ------------------------------------------------------------------------------

    fn layout_frame(&mut self) {
        let mut off = 0u64;
        let mut align = 16u64;

        self.s.slot_off.clear();

        for slot in &self.f.slots {
            let a = slot.align.max(1);

            off = off.next_multiple_of(a);
            self.s.slot_off.push(off);
            off += slot.size;
            align = align.max(a);
        }

        // Parameter pieces of a C function.
        let pieces = self
            .plan
            .params
            .iter()
            .filter(|p| matches!(p, ParamPlan::Agg(_, Passing::Registers(_))))
            .count() as u64;

        off = off.next_multiple_of(8);
        self.param_cells = off;
        off += pieces * 8;

        if let RetPlan::Registers(layout, _) = &self.plan.ret {
            off = off.next_multiple_of(layout.align.max(8));
            self.ret_area = off;
            off += layout.size.max(8);
        }

        let calls = self.call_area_size();

        off = self.debug_cells(off);
        off = off.next_multiple_of(16);
        self.call_area = off;
        off += calls;
        self.frame = off.next_multiple_of(16);

        if self.frame > 0 {
            self.fp = self.new_local(self.ptr);
            self.sp0 = self.new_local(self.ptr);
        }

        self.align = align;
    }

    /// The largest call area any call of the function needs.
    fn call_area_size(&self) -> u64 {
        let mut most = 0;

        for block in &self.f.blocks {
            for inst in &block.insts {
                if let Inst::Call(call) = inst {
                    let (sig, _) = self.callee_sig(call);
                    let plan = self.sh.plan(&sig);

                    most = most.max(self.call_area_of(&plan));
                }
            }
        }

        most
    }

    fn call_area_of(&self, plan: &SigPlan) -> u64 {
        let mut off = 0u64;

        for (i, p) in plan.params.iter().enumerate() {
            let (size, align) = match p {
                ParamPlan::Agg(layout, Passing::ByVal | Passing::Indirect) => {
                    (layout.size, layout.align.max(1))
                }
                ParamPlan::Agg(layout, _) if plan.is_variadic_arg(i) => {
                    (layout.size, layout.align.max(1))
                }
                ParamPlan::Scalar(ty) if plan.is_variadic_arg(i) => {
                    vararg_cell(*ty, &self.sh.layout)
                }
                _ => continue,
            };

            off = off.next_multiple_of(align) + size;
        }

        if plan.variadic {
            // The variadic buffer starts 16-aligned after the copies.
            off = off.next_multiple_of(16) + 16;
        }

        off.next_multiple_of(16)
    }

    fn prologue(&mut self) {
        let ptr = self.ptr;
        let sp = self.sh.extra.stack_pointer;

        if self.frame > 0 {
            self.e.global_get(sp);
            self.e.local_tee(self.sp0);
            self.ptr_const(self.frame as i64);
            self.e.op(int_ops(ptr).sub);

            if self.align > 16 {
                self.ptr_const(-(self.align as i64));
                self.e.op(int_ops(ptr).and);
            }

            self.e.local_tee(self.fp);
            self.e.global_set(sp);
        }

        // The IR's parameters from the wasm ones.
        let sret = matches!(self.plan.ret, RetPlan::Sret);
        let mut w = 0u32;
        let mut cell = 0u64;

        if sret && !self.plan.ret_after_this {
            w += 1;
        }

        let hidden = u32::from(!sret || self.plan.ret_after_this);
        let plan = self.plan.params.clone();

        for (i, p) in plan.iter().enumerate() {
            let v = i;

            match p {
                ParamPlan::Scalar(_) | ParamPlan::Agg(_, Passing::ByVal | Passing::Indirect) => {
                    self.s.info[v].local = w;
                    w += 1;
                }
                ParamPlan::Agg(_, Passing::Registers(pieces)) => {
                    // Stored to a cell; the IR parameter is its address.
                    let at = self.param_cells + cell * 8;

                    for piece in pieces {
                        self.e.local_get(self.fp);
                        self.e.local_get(w);
                        self.e.mem(piece_store(piece.ty), at + piece.offset);
                        w += 1;
                    }

                    cell += 1;
                    self.frame_addr(at);
                    self.define_param(v);
                }
                ParamPlan::Dropped => {
                    if sret {
                        self.s.info[v].local = hidden;
                    } else {
                        self.frame_addr(self.ret_area);
                        self.define_param(v);
                    }
                }
            }

            if sret && self.plan.ret_after_this && i == 0 {
                w += 1;
            }
        }

        debug_assert!(w <= self.np);
        self.debug_store_cells();
    }

    fn define_param(&mut self, v: usize) {
        let local = self.new_local(self.ptr);

        self.s.info[v].local = local;
        self.e.local_set(local);
    }

    fn frame_addr(&mut self, off: u64) {
        self.e.local_get(self.fp);

        if off != 0 {
            self.ptr_const(off as i64);
            self.e.op(int_ops(self.ptr).add);
        }
    }

    fn ptr_const(&mut self, v: i64) {
        if self.ptr == WasmTy::I64 {
            self.e.i64_const(v);
        } else {
            self.e.i32_const(v as i32);
        }
    }

    fn int_const(&mut self, w: WasmTy, v: i64) {
        if w == WasmTy::I64 {
            self.e.i64_const(v);
        } else {
            self.e.i32_const(v as i32);
        }
    }

    // ---- the walk ---------------------------------------------------------------------------

    fn walk(&mut self) {
        let ctl = std::mem::take(&mut self.s.ctl);
        let mut last_transfers = false;

        for c in &ctl {
            last_transfers = false;

            match c {
                Ctl::Block => self.e.block(None),
                Ctl::Loop => self.e.loop_(),
                Ctl::End => self.e.end(),
                Ctl::Else => self.e.else_(),
                Ctl::Br(d) => {
                    self.e.br(*d);
                    last_transfers = true;
                }
                Ctl::Body(b) => self.body(*b),
                Ctl::If(b) => {
                    let Term::Branch {
                        cond, ..
                    } = &self.f.blocks[*b as usize].term
                    else {
                        unreachable!("an `If` is a branch");
                    };

                    self.pos = self.block_start[*b as usize + 1] - 1;
                    self.push_bool(*cond);
                    self.end_inst();
                    self.e.if_(None);
                }
                Ctl::Switch(b, depths) => {
                    self.pos = self.block_start[*b as usize + 1] - 1;
                    self.switch(*b, depths);
                    self.end_inst();
                    last_transfers = true;
                }
                Ctl::Return(b) => {
                    self.pos = self.block_start[*b as usize + 1] - 1;
                    self.ret(*b);
                    self.end_inst();
                    last_transfers = true;
                }
                Ctl::Unreachable(_) => {
                    self.e.op(Op::Unreachable);
                    last_transfers = true;
                }
            }
        }

        if !last_transfers {
            self.e.op(Op::Unreachable);
        }

        self.s.ctl = ctl;
    }

    fn body(&mut self, b: u32) {
        let f = self.f;

        self.checks.enter_block(BlockId(b), false);

        for (i, inst) in f.blocks[b as usize].insts.iter().enumerate() {
            self.pos = self.block_start[b as usize] + i as u32;

            if let Inst::Loc {
                line,
                file,
                ..
            } = inst
            {
                self.loc = (*file, *line);
                self.debug_line(inst);

                continue;
            }

            if let Some(v) = single_def(inst)
                && self.s.info[v.0 as usize].kind != Kind::Local
            {
                // Written at its uses; the null checks still see a load.
                if let Inst::Load {
                    dst,
                    ty,
                    addr,
                } = inst
                {
                    self.checks.load(*dst, *ty, *addr);
                }

                continue;
            }

            self.inst(inst);
            self.end_inst();
        }
    }

    // ---- values -----------------------------------------------------------------------------

    /// Pushes the value of `v`.
    fn push(&mut self, v: Val) {
        let info = self.s.info[v.0 as usize];

        match info.kind {
            Kind::Local => {
                debug_assert_ne!(info.local, NONE, "value {v:?} has a local where it is used");
                self.e.local_get(info.local);

                if info.last_use <= self.pos && !info.crosses {
                    self.s.dying.push(v.0);
                }
            }
            Kind::Remat | Kind::Deferred => {
                let f = self.f;
                let inst = &f.blocks[info.def.0 as usize].insts[info.def.1 as usize];

                self.value(inst);
            }
        }
    }

    /// Whether the bits of `v` above its type's width are known to be zero.
    fn clean(&self, v: Val) -> bool {
        if !narrow(self.ty(v)) {
            return true;
        }

        matches!(
            self.def_inst(v),
            Some(
                Inst::Load { .. }
                    | Inst::Cmp { .. }
                    | Inst::IConst { .. }
                    | Inst::Conv {
                        op: ConvOp::ZExt,
                        ..
                    }
            )
        )
    }

    /// Pushes `v` zero-extended from its width.
    fn push_zext(&mut self, v: Val) {
        let ty = self.ty(v);

        self.push(v);

        if narrow(ty) && !self.clean(v) {
            self.e.i32_const(width_mask(ty));
            self.e.op(Op::I32And);
        }
    }

    /// Pushes `v` sign-extended from its width.
    fn push_sext(&mut self, v: Val) {
        self.push(v);

        match self.ty(v) {
            Ty::I8 => self.e.op(Op::I32Extend8S),
            Ty::I16 => self.e.op(Op::I32Extend16S),
            _ => {}
        }
    }

    /// Pushes a condition (`I8` 0 or 1 in its low bits) as an `i32` that is 0 or not.
    fn push_bool(&mut self, v: Val) {
        if self.ty(v) == Ty::I8 {
            self.push_zext(v);
        } else {
            self.push(v);

            if self.wty(v) == WasmTy::I64 {
                self.e.i64_const(0);
                self.e.op(Op::I64Ne);
            }
        }
    }

    /// A local holding `v`: its own, or a temporary.
    fn in_local(&mut self, v: Val) -> u32 {
        let info = self.s.info[v.0 as usize];

        if info.kind == Kind::Local {
            if info.last_use <= self.pos && !info.crosses {
                self.s.dying.push(v.0);
            }

            return info.local;
        }

        let t = self.temp(self.wty(v));

        self.push(v);
        self.e.local_set(t);
        t
    }

    /// Pushes `v` converted to the pointer type (an offset or size of another width).
    fn push_as_ptr(&mut self, v: Val) {
        let (from, ty) = (self.wty(v), self.ty(v));

        if narrow(ty) {
            self.push_zext(v);
        } else {
            self.push(v);
        }

        match (from, self.ptr) {
            (WasmTy::I64, WasmTy::I32) => self.e.op(Op::I32WrapI64),
            (WasmTy::I32, WasmTy::I64) => self.e.op(Op::I64ExtendI32U),
            _ => {}
        }
    }

    /// Pushes the address `v` holds as a base, and returns the offset to add in the access.
    fn addr(&mut self, v: Val) -> u64 {
        let limit = if self.sh.wasm64 {
            u64::MAX >> 1
        } else {
            u64::from(u32::MAX)
        };

        match self.s.info[v.0 as usize].kind {
            Kind::Remat => {
                if let Some(&Inst::SlotAddr {
                    slot, ..
                }) = self.def_inst(v)
                {
                    self.e.local_get(self.fp);

                    return self.s.slot_off[slot.0 as usize];
                }
            }
            Kind::Deferred => {
                if let Some(&Inst::PtrAdd {
                    base,
                    offset,
                    ..
                }) = self.def_inst(v)
                    && let Some(&Inst::IConst {
                        value, ..
                    }) = self.def_inst(offset)
                    && self.s.info[offset.0 as usize].kind == Kind::Remat
                    && (value as i64) >= 0
                    && value <= limit
                {
                    let inner = self.addr(base);

                    if let Some(sum) = inner.checked_add(value).filter(|&s| s <= limit) {
                        return sum;
                    }

                    self.ptr_const(value as i64);
                    self.e.op(int_ops(self.ptr).add);

                    return inner;
                }
            }
            Kind::Local => {}
        }

        self.push(v);
        0
    }

    /// Writes `inst`, which defines nothing or a value kept in a local.
    fn inst(&mut self, inst: &Inst) {
        match inst {
            Inst::Store {
                ty,
                addr,
                value,
            } => {
                let off = self.checked_addr(*addr, jaic::ir::NULL_WRITE);

                self.checks.store(*ty, *addr, *value);
                self.push(*value);
                self.e.mem(self.store_kind(*ty), off);
            }
            Inst::Load {
                dst,
                ty,
                addr,
            } => {
                let off = self.checked_addr(*addr, jaic::ir::NULL_READ);

                self.checks.load(*dst, *ty, *addr);
                self.e.mem(self.load_kind(*ty), off);
                self.define(*dst);
            }
            Inst::Copy {
                dst,
                src,
                size,
            } => self.copy(*dst, Some(*src), *size),
            Inst::Zero {
                dst,
                size,
            } => self.copy(*dst, None, *size),
            Inst::Call(call) => self.call(call),
            Inst::Intrinsic(call) => self.intrinsic(call),
            Inst::Loc {
                ..
            } => {}
            other => {
                let v = single_def(other).expect("an instruction with one result");

                self.value(other);
                self.define(v);
            }
        }
    }

    fn load_kind(&self, ty: Ty) -> Mem {
        match ty {
            Ty::I8 => Mem::I32Load8U,
            Ty::I16 => Mem::I32Load16U,
            Ty::I32 => Mem::I32Load,
            Ty::I64 => Mem::I64Load,
            Ty::F32 => Mem::F32Load,
            Ty::F64 => Mem::F64Load,
            Ty::Ptr if self.sh.wasm64 => Mem::I64Load,
            _ => Mem::I32Load,
        }
    }

    fn store_kind(&self, ty: Ty) -> Mem {
        match ty {
            Ty::I8 => Mem::I32Store8,
            Ty::I16 => Mem::I32Store16,
            Ty::I32 => Mem::I32Store,
            Ty::I64 => Mem::I64Store,
            Ty::F32 => Mem::F32Store,
            Ty::F64 => Mem::F64Store,
            Ty::Ptr if self.sh.wasm64 => Mem::I64Store,
            _ => Mem::I32Store,
        }
    }

    /// Pushes the value `inst` defines.
    fn value(&mut self, inst: &Inst) {
        match inst {
            Inst::IConst {
                ty,
                value,
                ..
            } => match ty {
                Ty::I8 => self.e.i32_const((*value & 0xff) as i32),
                Ty::I16 => self.e.i32_const((*value & 0xffff) as i32),
                Ty::I32 => self.e.i32_const(*value as i32),
                Ty::Ptr => self.ptr_const(*value as i64),
                _ => self.e.i64_const(*value as i64),
            },
            Inst::FConst {
                ty,
                value,
                ..
            } => {
                if *ty == Ty::F32 {
                    self.e.f32_const((value.0 as f32).to_bits());
                } else {
                    self.e.f64_const(value.0.to_bits());
                }
            }
            Inst::SlotAddr {
                slot, ..
            } => {
                let off = self.s.slot_off[slot.0 as usize];

                self.frame_addr(off);
            }
            Inst::GlobalAddr {
                global, ..
            } => {
                let sym = self.sh.symbols.global(*global);

                self.e.mem_addr(sym, 0);
            }
            Inst::FuncAddr {
                func, ..
            } => {
                let sym = self.sh.symbols.func(*func);

                self.e.func_addr(sym);
            }
            Inst::ForeignAddr {
                foreign, ..
            } => {
                let sym = self.sh.foreign(*foreign);

                if self.sh.program.foreigns[foreign.0 as usize].is_data {
                    self.e.mem_addr(sym, 0);
                } else {
                    self.e.func_addr(sym);
                }
            }
            Inst::Load {
                ty,
                addr,
                ..
            } => {
                let off = self.addr(*addr);

                self.e.mem(self.load_kind(*ty), off);
            }
            Inst::PtrAdd {
                base,
                offset,
                ..
            } => {
                self.push(*base);
                self.push_as_ptr(*offset);
                self.e.op(int_ops(self.ptr).add);
            }
            Inst::Bin {
                op,
                ty,
                a,
                b,
                ..
            } => self.bin(*op, *ty, *a, *b),
            Inst::Un {
                op,
                ty,
                a,
                ..
            } => match op {
                UnOp::Neg => {
                    let ops = int_ops(self.sh.wty(*ty));

                    self.int_const(ops.ty, 0);
                    self.push(*a);
                    self.e.op(ops.sub);
                }
                UnOp::Not => {
                    let ops = int_ops(self.sh.wty(*ty));

                    self.push(*a);
                    self.int_const(ops.ty, -1);
                    self.e.op(ops.xor);
                }
                UnOp::FNeg => {
                    self.push(*a);
                    self.e.op(if *ty == Ty::F32 {
                        Op::F32Neg
                    } else {
                        Op::F64Neg
                    });
                }
            },
            Inst::Cmp {
                op,
                ty,
                a,
                b,
                ..
            } => self.cmp(*op, *ty, *a, *b),
            Inst::Conv {
                op,
                from,
                to,
                src,
                ..
            } => self.conv(*op, *from, *to, *src),
            other => unreachable!("{} defines no plain value", crate::check::inst_name(other)),
        }
    }
}
