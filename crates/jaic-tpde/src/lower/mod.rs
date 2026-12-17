//! One function of jaic IR as the flat IR of [`tpde_sys::jai`], with the semantics the Cranelift
//! lowering gives it (`jaic-cranelift/src/inst.rs`): integer widths are loose, so values are
//! extended, truncated or reinterpreted where an instruction wants another class; divisions check
//! for zero and wrap at `MIN / -1`; a shift by the width or more gives 0 (or the sign); float to
//! integer conversions saturate.
use std::collections::BTreeMap;

use jaic::ir::{
    self, Callee, CheckReason, CmpOp, Func, Inst, Intrinsic, NullChecks, Program, Sig, Term, UnOp,
    Val,
};
use jaic_dwarf::SrcLoc;
use tpde_sys::jai::{self, Module, Op, Ty};

use super::symbols::{Foreign, Symbols};
use super::{R, unsupported};

mod arith;
mod c_abi;
mod intrinsic;
mod machine;
mod wide_int;
mod x87;

/// The largest copy or zero fill written as loads and stores rather than a C library call.
const INLINE_COPY_MAX: u64 = 64;

/// The most integer and floating-point results returned in registers; more go through memory,
/// to a hidden first pointer.
const RESULT_REGISTERS: usize = 2;

/// The frame alignment: a slot aligned more strictly is a larger slot rounded up.
const FRAME_ALIGN: u64 = 16;

/// The flat class of an IR class.
fn ty(t: ir::Ty) -> R<Ty> {
    Ok(match t {
        ir::Ty::I8 => Ty::I8,
        ir::Ty::I16 => Ty::I16,
        ir::Ty::I32 => Ty::I32,
        ir::Ty::I64 | ir::Ty::Ptr => Ty::I64,
        ir::Ty::F32 => Ty::F32,
        ir::Ty::F64 => Ty::F64,
        ir::Ty::F80 | ir::Ty::F128 => return Err(unsupported("`long double` values yet")),
    })
}

fn int_of(bits: u32) -> Ty {
    match bits {
        8 => Ty::I8,
        16 => Ty::I16,
        32 => Ty::I32,
        _ => Ty::I64,
    }
}

fn mask(bits: u32) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1 << bits) - 1
    }
}

/// `value`'s low `bits` bits as a signed number.
fn sign_extend(value: u64, bits: u32) -> i64 {
    let shift = 64 - bits;
    ((value << shift) as i64) >> shift
}

/// Where the results of a call to or a return from `sig` go when they do not fit the result
/// registers: each one's offset in the memory the hidden pointer points to, and its size.
fn memory_results(sig: &Sig) -> R<Option<(Vec<u64>, u64)>> {
    let floats = sig.returns.iter().filter(|t| t.is_float()).count();

    if floats <= RESULT_REGISTERS && sig.returns.len() - floats <= RESULT_REGISTERS {
        return Ok(None);
    }

    let mut offsets = Vec::with_capacity(sig.returns.len());
    let mut end: u64 = 0;

    for &t in &sig.returns {
        let size = u64::from(ty(t)?.bits() / 8);

        end = end.next_multiple_of(size);
        offsets.push(end);
        end += size;
    }

    Ok(Some((offsets, end.next_multiple_of(8))))
}

/// The target of a call.
#[derive(Clone, Copy)]
enum Target {
    Sym(u32),
    /// A value holding the address.
    Ptr(u32),
}

/// What lowering an instruction leaves: whether control goes on after it.
#[derive(PartialEq, Eq)]
enum Flow {
    Next,
    /// It traps: the rest of the block is never reached.
    Stop,
}

/// Writing flat values and instructions into the module.
struct Flat<'a, 'n> {
    m: &'a mut Module,
    syms: &'a mut Symbols<'n>,
    program: &'a Program,
    has_calls: bool,
    /// (file, line) of the last `Inst::Loc`: where a failed check reports itself.
    loc: (u32, u32),
}

impl Flat<'_, '_> {
    fn new_val(&mut self, ty: Ty) -> u32 {
        self.push_val(ty, jai::ValKind::Value, 0, 0)
    }

    fn push_val(&mut self, ty: Ty, kind: jai::ValKind, bits: u64, align: u32) -> u32 {
        self.m.vals.push(jai::Val {
            bits,
            align,
            ty,
            kind,
            pad: [0; 2],
        });
        self.m.vals.len() as u32 - 1
    }

    fn konst(&mut self, ty: Ty, bits: u64) -> u32 {
        self.push_val(ty, jai::ValKind::Const, bits & mask(ty.bits()), 0)
    }

    fn slot(&mut self, size: u64, align: u64) -> u32 {
        self.push_val(Ty::I64, jai::ValKind::Slot, size.max(1), align as u32)
    }

    fn is_const(&self, v: u32) -> Option<u64> {
        let val = &self.m.vals[v as usize];
        (val.kind == jai::ValKind::Const).then_some(val.bits)
    }

    fn inst(&mut self, op: Op, sub: u8, ty: Ty, ops: &[u32], res: &[u32]) -> &mut jai::Inst {
        let refs = self.m.refs.len() as u32;

        self.m.refs.extend_from_slice(ops);
        self.m.refs.extend_from_slice(res);
        self.m.insts.push(jai::Inst {
            imm: 0,
            refs,
            aux: 0,
            aux2: 0,
            nops: ops.len() as u16,
            nres: res.len() as u8,
            op,
            sub,
            ty,
            flags: 0,
            pad: 0,
        });
        self.m.insts.last_mut().expect("just pushed")
    }

    fn bin(&mut self, op: jai::Bin, ty: Ty, a: u32, b: u32) -> u32 {
        let r = self.new_val(ty);

        self.inst(Op::Bin, op as u8, ty, &[a, b], &[r]);
        r
    }

    fn un(&mut self, op: jai::Un, ty: Ty, a: u32) -> u32 {
        let r = self.new_val(ty);

        self.inst(Op::Un, op as u8, ty, &[a], &[r]);
        r
    }

    /// `a op b` as an `I8` 0 or 1; `ty` is the class of the operands.
    fn cmp(&mut self, op: jai::Cmp, ty: Ty, a: u32, b: u32) -> u32 {
        let r = self.new_val(Ty::I8);

        self.inst(Op::Cmp, op as u8, ty, &[a, b], &[r]);
        r
    }

    fn select(&mut self, ty: Ty, cond: u32, a: u32, b: u32) -> u32 {
        let r = self.new_val(ty);

        self.inst(Op::Select, 0, ty, &[cond, a, b], &[r]);
        r
    }

    fn conv(&mut self, op: jai::Conv, from: Ty, to: Ty, src: u32) -> u32 {
        let r = self.new_val(to);

        self.inst(Op::Conv, op as u8, to, &[src], &[r]).flags = from as u8;
        r
    }

    fn load(&mut self, ty: Ty, addr: u32) -> u32 {
        let r = self.new_val(ty);

        self.inst(Op::Load, 0, ty, &[addr], &[r]);
        r
    }

    fn store(&mut self, ty: Ty, addr: u32, value: u32) {
        self.inst(Op::Store, 0, ty, &[addr, value], &[]);
    }

    /// `base + offset` bytes.
    fn offset(&mut self, base: u32, offset: u64) -> u32 {
        if offset == 0 {
            return base;
        }

        let k = self.konst(Ty::I64, offset);
        self.bin(jai::Bin::Add, Ty::I64, base, k)
    }

    fn sym_addr(&mut self, sym: u32) -> u32 {
        let r = self.new_val(Ty::I64);

        self.inst(Op::Sym, 0, Ty::I64, &[], &[r]).aux = sym;
        r
    }

    /// `v` of class `have` as class `want`, where the IR is loose about the width of integers
    /// and about integer/float identity of the same size.
    fn coerce(&mut self, v: u32, have: Ty, want: Ty) -> u32 {
        if have == want {
            return v;
        }

        if let Some(bits) = self.is_const(v) {
            return self.konst(want, bits);
        }

        if !have.is_float() && !want.is_float() {
            let op = if have.bits() < want.bits() {
                jai::Conv::ZExt
            } else {
                jai::Conv::Trunc
            };

            return self.conv(op, have, want, v);
        }

        if have.bits() == want.bits() {
            return self.conv(jai::Conv::Bitcast, have, want, v);
        }

        if have.is_float() {
            let int = int_of(have.bits());
            let bits = self.conv(jai::Conv::Bitcast, have, int, v);

            return self.coerce(bits, int, want);
        }

        let int = int_of(want.bits());
        let bits = self.coerce(v, have, int);

        self.conv(jai::Conv::Bitcast, int, want, bits)
    }

    /// An argument as the parameter's class: narrower integers are sign-extended and a
    /// `float32` widened, as the Cranelift lowering passes them.
    fn coerce_arg(&mut self, v: u32, have: Ty, want: Ty) -> u32 {
        if have == Ty::F32 && (want == Ty::F64 || want == Ty::I64) {
            let wide = self.conv(jai::Conv::FExt, Ty::F32, Ty::F64, v);

            return self.coerce(wide, Ty::F64, want);
        }

        if !have.is_float() && !want.is_float() && have.bits() < want.bits() {
            if let Some(bits) = self.is_const(v) {
                return self.konst(want, sign_extend(bits, have.bits()) as u64);
            }

            return self.conv(jai::Conv::SExt, have, want, v);
        }

        self.coerce(v, have, want)
    }

    /// A call of `target` with `args`, already of the classes the callee takes; `results` are
    /// the classes it returns, in registers.
    fn call(&mut self, target: Target, args: &[u32], results: &[Ty], vararg: bool) -> Vec<u32> {
        self.call_abi(target, args, &[], None, results, vararg)
    }

    /// [`Flat::call`], with how each argument travels (`attrs`, empty when all go as their
    /// values) and, with `x87`, the address the callee's x87 `long double` result is stored to.
    fn call_abi(
        &mut self,
        target: Target,
        args: &[u32],
        attrs: &[jai::ArgAttr],
        x87: Option<u32>,
        results: &[Ty],
        vararg: bool,
    ) -> Vec<u32> {
        let res: Vec<u32> = results.iter().map(|&t| self.new_val(t)).collect();
        let mut ops = args.to_vec();
        let mut flags = 0;
        let first_attr = self.attrs(attrs);

        if vararg {
            flags |= jai::CALL_VARARG;
        }

        if let Some(dst) = x87 {
            ops.push(dst);
            flags |= jai::CALL_X87;
        }

        let sym = match target {
            Target::Sym(sym) => sym,
            Target::Ptr(ptr) => {
                ops.push(ptr);
                flags |= jai::CALL_INDIRECT;
                0
            }
        };
        let inst = self.inst(Op::Call, 0, Ty::I64, &ops, &res);

        inst.aux = sym;
        inst.aux2 = first_attr;
        inst.flags = flags;
        self.has_calls = true;
        res
    }

    /// `attrs` in [`Module::arg_attrs`]: the first one's index, or [`jai::NONE`] when every
    /// one goes as its value.
    fn attrs(&mut self, attrs: &[jai::ArgAttr]) -> u32 {
        if attrs.iter().all(|a| a.size == 0) {
            return jai::NONE;
        }

        self.m.arg_attrs.extend_from_slice(attrs);
        (self.m.arg_attrs.len() - attrs.len()) as u32
    }

    /// A call of the C library function `name`.
    fn call_c(&mut self, name: &str, args: &[u32], result: Option<Ty>) -> Option<u32> {
        let sym = self.syms.helper(self.m, name);
        let results: &[Ty] = match &result {
            Some(t) => std::slice::from_ref(t),
            None => &[],
        };

        self.call(Target::Sym(sym), args, results, false)
            .first()
            .copied()
    }

    /// The name of the current source file as a C string symbol, or none.
    fn check_file(&mut self) -> u32 {
        self.syms
            .check_file(self.m, self.loc.0)
            .unwrap_or(jai::NONE)
    }

    /// A call of `Program::check_failed` with `args` as flat values and their classes,
    /// converted to the classes it takes; nothing when the program has none.
    fn call_handler(&mut self, args: [(u32, Ty); 6]) -> R<()> {
        let Some(handler) = self.syms.check_handler else {
            return Ok(());
        };
        let sig = &self
            .program
            .func(handler)
            .ok_or("the check reporter has no body")?
            .sig;

        if sig.params.len() != 6 || !sig.returns.is_empty() {
            return Err("the check reporter must take (reason: s64, a: s64, b: s64, fatal: bool, line: s64, filename: *u8)".into());
        }

        let mut argv = Vec::with_capacity(6);

        for (&(v, have), &want) in args.iter().zip(&sig.params) {
            let want = ty(want)?;

            argv.push(self.coerce(v, have, want));
        }

        let sym = self.syms.func(self.m, self.program, handler)?;

        self.call(Target::Sym(sym), &argv, &[], false);
        Ok(())
    }

    /// Report a failed check at the current source location.
    fn report(&mut self, reason: u64, a: u32, b: u32, fatal: bool) -> R<()> {
        if self.syms.check_handler.is_none() {
            return Ok(());
        }

        let reason = self.konst(Ty::I64, reason);
        let fatal = self.konst(Ty::I8, u64::from(fatal));
        let line = self.konst(Ty::I64, u64::from(self.loc.1));
        let file = match self.check_file() {
            jai::NONE => self.konst(Ty::I64, 0),
            sym => self.sym_addr(sym),
        };

        self.call_handler([
            (reason, Ty::I64),
            (a, Ty::I64),
            (b, Ty::I64),
            (fatal, Ty::I8),
            (line, Ty::I64),
            (file, Ty::I64),
        ])
    }

    /// A runtime check: `op` is one of the `Check*` instructions.
    fn check(&mut self, op: Op, ty: Ty, ops: &[u32], imm: u64) {
        let file = self.check_file();
        let inst = self.inst(op, 0, ty, ops, &[]);

        inst.imm = imm;
        inst.aux = file;
        // The failure path calls the reporter.
        self.has_calls = true;
    }

    fn start_block(&mut self, block: u32) {
        self.m.blocks[block as usize].first_inst = self.m.insts.len() as u32;
    }

    fn end_block(&mut self, block: u32, succs: &[u32]) {
        let first_succ = self.m.succs.len() as u32;

        for &s in succs {
            if !self.m.succs[first_succ as usize..].contains(&s) {
                self.m.succs.push(s);
            }
        }

        let b = &mut self.m.blocks[block as usize];

        b.ninsts = self.m.insts.len() as u32 - b.first_inst;
        b.first_succ = first_succ;
        b.nsuccs = self.m.succs.len() as u32 - first_succ;
    }

    /// Add the function; `first_param_attr` is its parameters' first [`Module::arg_attrs`].
    fn finish(self, sym: u32, first_block: u32, first_val: u32, params: (u32, u32)) {
        let m = self.m;
        let (nparams, first_param_attr) = params;

        m.funcs.push(jai::Func {
            sym,
            first_block,
            nblocks: m.blocks.len() as u32 - first_block,
            first_val,
            nvals: m.vals.len() as u32 - first_val,
            nparams,
            first_param_attr,
            has_calls: u8::from(self.has_calls),
            pad: [0; 3],
        });
    }
}

/// Lower program function `index` into `m`. With `debug_info`, returns the source positions its
/// [`Op::Loc`]s index.
pub(crate) fn function(
    m: &mut Module,
    syms: &mut Symbols<'_>,
    program: &Program,
    index: usize,
    debug_info: bool,
) -> R<Option<Vec<SrcLoc>>> {
    let func = program.funcs[index]
        .as_ref()
        .ok_or("function has no body")?;
    // Only this function's body changes: the rest of the program is read as it is.
    let func = &*jaic::ir::legalize_func(func, crate::CAPABILITIES, true, &|name| {
        program.soft_float_routines.get(name).copied()
    });
    let sym = syms.func(m, program, jaic::ir::FuncId(index as u32))?;

    let first_val = m.vals.len() as u32;
    let first_block = m.blocks.len() as u32;
    let flat = Flat {
        m,
        syms,
        program,
        has_calls: false,
        loc: (func.source_file, 0),
    };
    let mut consts = vec![None; func.vals.len()];

    for inst in func.blocks.iter().flat_map(|b| &b.insts) {
        if let Inst::IConst {
            dst,
            value,
            ..
        } = inst
        {
            consts[dst.0 as usize] = Some(*value);
        }
    }

    let mut fx = Fx {
        f: flat,
        func,
        vals: vec![None; func.vals.len()],
        consts,
        slots: Vec::with_capacity(func.slots.len()),
        blocks: vec![None; func.blocks.len()],
        checks: NullChecks::new(func),
        locs: debug_info.then(Vec::new),
        ret_mem: None,
        c_out: None,
        results_slot: None,
        helper_out: None,
    };
    let params = fx.body()?;
    let locs = fx.locs.take();

    fx.f.finish(sym, first_block, first_val, params);
    Ok(locs)
}

/// `jaic.null_fail(desc, address, file)`: reports a null pointer access through the program's
/// check reporter and traps. `desc` is the access kind in its low byte and the source line
/// above it.
pub(crate) fn null_fail(m: &mut Module, syms: &mut Symbols<'_>, program: &Program) -> R<()> {
    let sym = syms.null_fail.ok_or("no null check helper was declared")?;
    let first_val = m.vals.len() as u32;
    let first_block = m.blocks.len() as u32;
    let mut f = Flat {
        m,
        syms,
        program,
        has_calls: false,
        loc: (0, 0),
    };
    let (desc, address, file) = (f.new_val(Ty::I64), f.new_val(Ty::I64), f.new_val(Ty::I64));

    f.m.blocks.push(jai::Block::default());
    f.start_block(first_block);
    let low = f.konst(Ty::I64, 0xff);
    let kind = f.bin(jai::Bin::And, Ty::I64, desc, low);
    let eight = f.konst(Ty::I64, 8);
    let line = f.bin(jai::Bin::LShr, Ty::I64, desc, eight);
    let reason = f.konst(Ty::I64, CheckReason::NullPointer as u64);
    let fatal = f.konst(Ty::I8, 1);

    f.call_handler([
        (reason, Ty::I64),
        (kind, Ty::I64),
        (address, Ty::I64),
        (fatal, Ty::I8),
        (line, Ty::I64),
        (file, Ty::I64),
    ])?;
    f.inst(Op::Trap, 0, Ty::I64, &[], &[]);
    f.end_block(first_block, &[]);
    f.finish(sym, first_block, first_val, (3, jai::NONE));
    Ok(())
}

/// One function's lowering.
struct Fx<'a, 'n> {
    f: Flat<'a, 'n>,
    func: &'a Func,
    /// Per IR value: its flat value and that value's class.
    vals: Vec<Option<(u32, Ty)>>,
    /// Per IR value: the value of an integer constant.
    consts: Vec<Option<u64>>,
    /// Per IR slot: the flat value of its address.
    slots: Vec<u32>,
    /// Per IR block: its flat block, if reachable.
    blocks: Vec<Option<u32>>,
    checks: NullChecks,
    /// With debug information: the source positions the function's [`Op::Loc`]s index.
    locs: Option<Vec<SrcLoc>>,
    /// This function returns its results through memory: the hidden pointer and the offsets.
    ret_mem: Option<(u32, Vec<u64>)>,
    /// This function returns a C aggregate by value: where it is.
    c_out: Option<c_abi::Out>,
    /// The slot calls returning through memory use, and its size so far.
    results_slot: Option<u32>,
    /// The 16 bytes the machine-code helpers write their results to.
    helper_out: Option<u32>,
}

impl Fx<'_, '_> {
    /// The blocks, after the parameters; returns how many parameters the function takes and
    /// their first [`Module::arg_attrs`].
    fn body(&mut self) -> R<(u32, u32)> {
        let sig = &self.func.sig;
        let plan = c_abi::plan(sig)?;
        let mut arrival = None;
        let mut params = (0, jai::NONE);

        if let Some(plan) = &plan {
            let a = self.c_params(plan)?;

            params = (a.count, a.first_attr);
            arrival = Some(a);
        } else {
            if let Some((offsets, _)) = memory_results(sig)? {
                let ptr = self.f.new_val(Ty::I64);

                self.ret_mem = Some((ptr, offsets));
                params.0 += 1;
            }

            for (i, &t) in sig.params.iter().enumerate() {
                let t = ty(t)?;
                let v = self.f.new_val(t);

                self.vals[i] = Some((v, t));
                params.0 += 1;
            }
        }

        let order = self.reverse_post_order();
        // An entry block of its own: IR block 0 may be a loop header, and the slots' addresses
        // are computed there.
        let entry = self.f.m.blocks.len() as u32;

        self.f.m.blocks.push(jai::Block::default());

        for &b in &order {
            self.blocks[b] = Some(self.f.m.blocks.len() as u32);
            self.f.m.blocks.push(jai::Block::default());
        }

        self.f.start_block(entry);

        for slot in &self.func.slots {
            let align = slot.align.clamp(1, 1 << 31).next_power_of_two();
            let addr = if align <= FRAME_ALIGN {
                self.f.slot(slot.size, align)
            } else {
                let base = self.f.slot(slot.size + align - FRAME_ALIGN, FRAME_ALIGN);
                let end = self.f.offset(base, align - 1);
                let round = self.f.konst(Ty::I64, align.wrapping_neg());

                self.f.bin(jai::Bin::And, Ty::I64, end, round)
            };

            self.slots.push(addr);
        }

        if let (Some(plan), Some(arrival)) = (&plan, arrival) {
            self.c_entry(plan, arrival);
        }

        let first = self.blocks[0].ok_or("the entry block is unreachable")?;

        self.f.inst(Op::Br, 0, Ty::I64, &[], &[]).aux = first;
        self.f.end_block(entry, &[first]);

        for &b in &order {
            let flat = self.blocks[b].expect("reachable");
            let block = &self.func.blocks[b];

            self.f.start_block(flat);
            self.checks.enter_block(ir::BlockId(b as u32), false);
            let mut flow = Flow::Next;

            for inst in &block.insts {
                flow = self.inst(inst)?;

                if flow == Flow::Stop {
                    break;
                }
            }

            if flow == Flow::Stop {
                self.f.inst(Op::Trap, 0, Ty::I64, &[], &[]);
                self.f.end_block(flat, &[]);
            } else {
                self.term(flat, &block.term)?;
            }
        }

        Ok(params)
    }

    /// Whether `inst` stops: control never goes on after it.
    fn stops(&self, inst: &Inst) -> bool {
        match inst {
            Inst::Intrinsic(call) => match call.op {
                Intrinsic::Trap => true,
                Intrinsic::CheckFailed => call
                    .args
                    .get(3)
                    .and_then(|a| self.consts[a.0 as usize])
                    .is_some_and(|fatal| fatal != 0),
                _ => false,
            },
            Inst::Call(call) => match call.callee {
                Callee::Foreign(id) => {
                    self.f.syms.llvm_op(id) == Some(jaic::ir::LlvmIntrinsic::Trap)
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Reachable blocks in reverse post-order, entry first. Successors are taken last to first,
    /// so that the first one (a branch's `then`, a loop's body) follows its block. A block that
    /// traps before its end has no successors.
    fn reverse_post_order(&self) -> Vec<usize> {
        let blocks = &self.func.blocks;
        let succs = |b: usize| {
            if blocks[b].insts.iter().any(|i| self.stops(i)) {
                Vec::new()
            } else {
                blocks[b].term.successors()
            }
        };
        let mut visited = vec![false; blocks.len()];
        let mut post = Vec::with_capacity(blocks.len());
        let mut stack = vec![(0usize, succs(0), 0usize)];

        visited[0] = true;

        while let Some((block, next_succs, next)) = stack.last_mut() {
            if *next < next_succs.len() {
                let t = next_succs[next_succs.len() - 1 - *next].0 as usize;

                *next += 1;

                if !visited[t] {
                    visited[t] = true;
                    stack.push((t, succs(t), 0));
                }
            } else {
                post.push(*block);
                stack.pop();
            }
        }

        post.reverse();
        post
    }

    fn get(&self, v: Val) -> R<(u32, Ty)> {
        self.vals[v.0 as usize].ok_or_else(|| format!("use of undefined value %{}", v.0).into())
    }

    fn get_as(&mut self, v: Val, want: ir::Ty) -> R<u32> {
        let (value, have) = self.get(v)?;
        let want = ty(want)?;

        Ok(self.f.coerce(value, have, want))
    }

    fn get_i64(&mut self, v: Val) -> R<u32> {
        self.get_as(v, ir::Ty::I64)
    }

    fn set(&mut self, v: Val, value: u32, t: Ty) {
        self.vals[v.0 as usize] = Some((value, t));
    }

    fn block(&self, id: ir::BlockId) -> R<u32> {
        self.blocks[id.0 as usize].ok_or_else(|| "branch to an unreachable block".into())
    }

    /// A null pointer check of `addr` before an access of `kind`, when it may be null.
    fn null_check(&mut self, addr: Val, kind: u64) -> R<()> {
        if !self.checks.check(addr) {
            return Ok(());
        }

        let p = self.get_i64(addr)?;
        let desc = kind | (u64::from(self.f.loc.1) << 8);

        self.f.check(Op::CheckNull, Ty::I64, &[p], desc);
        Ok(())
    }

    fn zero_check(&mut self, t: Ty, y: u32) {
        let line = u64::from(self.f.loc.1);

        self.f.check(Op::CheckZero, t, &[y], line);
    }

    fn inst(&mut self, inst: &Inst) -> R<Flow> {
        match inst {
            Inst::IConst {
                dst,
                ty: t,
                value,
            } => {
                if t.is_float() {
                    return Err("integer constant of float type".into());
                }

                let t = ty(*t)?;
                let v = self.f.konst(t, *value);

                self.set(*dst, v, t);
            }
            Inst::FConst {
                dst,
                ty: t,
                value,
            } => {
                let (t, bits) = match t {
                    ir::Ty::F32 => (Ty::F32, u64::from((*value as f32).to_bits())),
                    ir::Ty::F64 => (Ty::F64, value.to_bits()),
                    _ => return Err("float constant of integer type".into()),
                };
                let v = self.f.konst(t, bits);

                self.set(*dst, v, t);
            }
            Inst::Bin {
                dst,
                op,
                ty: t,
                a,
                b,
            } => {
                let v = self.bin(*op, *t, *a, *b)?;

                self.set(*dst, v, ty(*t)?);
            }
            Inst::Un {
                dst,
                op,
                ty: t,
                a,
            } => {
                let x = self.get_as(*a, *t)?;
                let t = ty(*t)?;
                let op = match op {
                    UnOp::Neg => jai::Un::Neg,
                    UnOp::Not => jai::Un::Not,
                    UnOp::FNeg => jai::Un::FNeg,
                };
                let v = self.f.un(op, t, x);

                self.set(*dst, v, t);
            }
            Inst::Cmp {
                dst,
                op,
                ty: t,
                a,
                b,
            } => {
                let (x, y) = (self.get_as(*a, *t)?, self.get_as(*b, *t)?);
                let op = match (op, t.is_float()) {
                    (CmpOp::Eq, false) => jai::Cmp::Eq,
                    (CmpOp::Ne, false) => jai::Cmp::Ne,
                    (CmpOp::SLt, false) => jai::Cmp::SLt,
                    (CmpOp::SLe, false) => jai::Cmp::SLe,
                    (CmpOp::SGt, false) => jai::Cmp::SGt,
                    (CmpOp::SGe, false) => jai::Cmp::SGe,
                    (CmpOp::ULt, false) => jai::Cmp::ULt,
                    (CmpOp::ULe, false) => jai::Cmp::ULe,
                    (CmpOp::UGt, false) => jai::Cmp::UGt,
                    (CmpOp::UGe, false) => jai::Cmp::UGe,
                    (CmpOp::FEq, true) => jai::Cmp::FEq,
                    (CmpOp::FNe, true) => jai::Cmp::FNe,
                    (CmpOp::FLt, true) => jai::Cmp::FLt,
                    (CmpOp::FLe, true) => jai::Cmp::FLe,
                    (CmpOp::FGt, true) => jai::Cmp::FGt,
                    (CmpOp::FGe, true) => jai::Cmp::FGe,
                    _ => return Err(format!("comparison {op:?} of {t:?}").into()),
                };
                let v = self.f.cmp(op, ty(*t)?, x, y);

                self.set(*dst, v, Ty::I8);
            }
            Inst::Conv {
                dst,
                op,
                from,
                to,
                src,
            } => {
                let v = self.conv(*op, *from, *to, *src)?;

                self.set(*dst, v, ty(*to)?);
            }
            Inst::SlotAddr {
                dst,
                slot,
            } => {
                let v = self.slots[slot.0 as usize];

                self.set(*dst, v, Ty::I64);
            }
            Inst::StackAlloc {
                ..
            } => {
                return Err(unsupported(
                    "runtime-sized stack allocations (variadic arguments mixing spread arrays and values) yet",
                ));
            }
            Inst::GlobalAddr {
                dst,
                global,
            } => {
                let sym = self.f.syms.global(self.f.m, *global);
                let v = self.f.sym_addr(sym);

                self.set(*dst, v, Ty::I64);
            }
            Inst::FuncAddr {
                dst,
                func,
            } => {
                let sym = self.f.syms.func(self.f.m, self.f.program, *func)?;
                let v = self.f.sym_addr(sym);

                self.set(*dst, v, Ty::I64);
            }
            Inst::ForeignAddr {
                dst,
                foreign,
            } => {
                let sym = match self.f.syms.foreign(self.f.m, self.f.program, *foreign)? {
                    Foreign::Func(sym) | Foreign::Data(sym) => sym,
                    Foreign::Llvm {
                        name, ..
                    } => {
                        return Err(unsupported(format!(
                            "the address of the intrinsic `llvm.{name}`"
                        )));
                    }
                    Foreign::Unreferenced => {
                        return Err(format!(
                            "'{}' is referenced but was not declared",
                            self.f.program.foreigns[foreign.0 as usize].symbol
                        )
                        .into());
                    }
                };
                let v = self.f.sym_addr(sym);

                self.set(*dst, v, Ty::I64);
            }
            Inst::PtrAdd {
                dst,
                base,
                offset,
                ..
            } => {
                let p = self.get_i64(*base)?;
                let (off, have) = self.get(*offset)?;
                let off = if !have.is_float() && have.bits() < 64 {
                    self.f.coerce_arg(off, have, Ty::I64)
                } else {
                    self.f.coerce(off, have, Ty::I64)
                };
                let v = self.f.bin(jai::Bin::Add, Ty::I64, p, off);

                self.set(*dst, v, Ty::I64);
            }
            Inst::Load {
                dst,
                ty: t,
                addr,
            } => {
                self.null_check(*addr, ir::NULL_READ)?;
                let p = self.get_i64(*addr)?;
                let lt = ty(*t)?;
                let v = self.f.load(lt, p);

                self.checks.load(*dst, *t, *addr);
                self.set(*dst, v, lt);
            }
            Inst::Store {
                ty: t,
                addr,
                value,
            } => {
                self.null_check(*addr, ir::NULL_WRITE)?;
                let p = self.get_i64(*addr)?;
                let v = self.get_as(*value, *t)?;

                self.f.store(ty(*t)?, p, v);
                self.checks.store(*t, *addr, *value);
            }
            Inst::Copy {
                dst,
                src,
                size,
            } => {
                if *size > 0 {
                    self.null_check(*dst, ir::NULL_COPY)?;
                    self.null_check(*src, ir::NULL_COPY)?;
                }

                let (d, s) = (self.get_i64(*dst)?, self.get_i64(*src)?);

                self.copy(d, s, *size);
            }
            Inst::Zero {
                dst,
                size,
            } => {
                if *size > 0 {
                    self.null_check(*dst, ir::NULL_FILL)?;
                }

                let d = self.get_i64(*dst)?;

                self.zero(d, *size);
            }
            Inst::Call(call) => return self.call_inst(&call.results, &call.callee, &call.args),
            Inst::Intrinsic(call) => {
                let want: Vec<ir::Ty> = call
                    .results
                    .iter()
                    .map(|r| self.func.vals[r.0 as usize])
                    .collect();
                let (flow, out) = self.intrinsic(call.op, &call.args, &want)?;

                for (r, (v, t)) in call.results.iter().zip(out) {
                    self.set(*r, v, t);
                }

                return Ok(flow);
            }
            &Inst::Loc {
                line,
                col,
                file,
                scope,
            } => {
                self.f.loc = (file, line);

                if let Some(locs) = &mut self.locs {
                    let index = locs.len() as u64;

                    locs.push(SrcLoc {
                        file,
                        line,
                        col,
                        scope,
                    });
                    self.f.inst(Op::Loc, 0, Ty::I64, &[], &[]).imm = index;
                }
            }
        }

        Ok(Flow::Next)
    }

    /// Copy `size` bytes from `src` to `dst` (non-overlapping).
    fn copy(&mut self, dst: u32, src: u32, size: u64) {
        if size == 0 {
            return;
        }

        if size > INLINE_COPY_MAX {
            let n = self.f.konst(Ty::I64, size);

            self.f.call_c("memcpy", &[dst, src, n], Some(Ty::I64));

            return;
        }

        for (offset, t) in chunks(size) {
            let s = self.f.offset(src, offset);
            let v = self.f.load(t, s);
            let d = self.f.offset(dst, offset);

            self.f.store(t, d, v);
        }
    }

    /// Zero `size` bytes at `dst`.
    fn zero(&mut self, dst: u32, size: u64) {
        if size == 0 {
            return;
        }

        if size > INLINE_COPY_MAX {
            let zero = self.f.konst(Ty::I32, 0);
            let n = self.f.konst(Ty::I64, size);

            self.f.call_c("memset", &[dst, zero, n], Some(Ty::I64));

            return;
        }

        for (offset, t) in chunks(size) {
            let d = self.f.offset(dst, offset);
            let zero = self.f.konst(t, 0);

            self.f.store(t, d, zero);
        }
    }

    /// The slot calls that return through memory write their results to, at least `size` bytes.
    fn results_slot(&mut self, size: u64) -> u32 {
        let slot = *self
            .results_slot
            .get_or_insert_with(|| self.f.slot(size, 8));
        let val = &mut self.f.m.vals[slot as usize];

        val.bits = val.bits.max(size);
        slot
    }

    /// A call of `target` with signature `sig` and IR arguments `args`; returns the results.
    fn call(&mut self, target: Target, sig: &Sig, args: &[Val]) -> R<Vec<(u32, Ty)>> {
        if let Some(plan) = c_abi::plan(sig)? {
            return self.call_c_abi(target, sig, &plan, args);
        }

        let memory = memory_results(sig)?;
        let mut argv = Vec::with_capacity(args.len() + 1);

        if let Some((_, size)) = &memory {
            let slot = self.results_slot(*size);

            argv.push(slot);
        }

        for (i, &a) in args.iter().enumerate() {
            let (v, have) = self.get(a)?;
            // A C-variadic call's extra arguments go as the classes they are.
            let v = match sig.params.get(i) {
                Some(&want) => self.f.coerce_arg(v, have, ty(want)?),
                None => v,
            };

            argv.push(v);
        }

        let returns = sig.returns.iter().map(|&t| ty(t)).collect::<R<Vec<_>>>()?;

        Ok(match memory {
            None => {
                let res = self.f.call(target, &argv, &returns, sig.c_varargs);
                res.into_iter().zip(returns).collect()
            }
            Some((offsets, _)) => {
                let slot = argv[0];

                self.f.call(target, &argv, &[], sig.c_varargs);
                offsets
                    .iter()
                    .zip(returns)
                    .map(|(&offset, t)| {
                        let p = self.f.offset(slot, offset);
                        (self.f.load(t, p), t)
                    })
                    .collect()
            }
        })
    }

    fn call_inst(&mut self, results: &[Val], callee: &Callee, args: &[Val]) -> R<Flow> {
        let program = self.f.program;
        let out = match callee {
            Callee::Func(id) => {
                let sig = program.func_sig(*id).ok_or_else(|| {
                    format!(
                        "call to '{}' which was never lowered",
                        program.func_names[id.0 as usize]
                    )
                })?;
                let sym = self.f.syms.func(self.f.m, program, *id)?;

                self.call(Target::Sym(sym), sig, args)?
            }
            Callee::Foreign(id) => {
                let foreign = &program.foreigns[id.0 as usize];

                match self.f.syms.foreign(self.f.m, program, *id)? {
                    Foreign::Llvm {
                        name,
                        op,
                    } => {
                        return self.llvm_intrinsic(&name, op, results, args);
                    }
                    Foreign::Data(_) => {
                        return Err(format!("call to the variable '{}'", foreign.symbol).into());
                    }
                    Foreign::Unreferenced => {
                        return Err(format!(
                            "'{}' is referenced but was not declared",
                            foreign.symbol
                        )
                        .into());
                    }
                    Foreign::Func(sym) => self.call(Target::Sym(sym), &foreign.sig, args)?,
                }
            }
            Callee::Indirect(target, sig) => {
                let ptr = self.get_i64(*target)?;

                self.call(Target::Ptr(ptr), sig, args)?
            }
        };

        for (r, (v, t)) in results.iter().zip(out) {
            self.set(*r, v, t);
        }

        Ok(Flow::Next)
    }

    fn term(&mut self, flat: u32, term: &Term) -> R<()> {
        match term {
            Term::Jump(t) => {
                let t = self.block(*t)?;

                self.f.inst(Op::Br, 0, Ty::I64, &[], &[]).aux = t;
                self.f.end_block(flat, &[t]);
            }
            Term::Branch {
                cond,
                then_block,
                else_block,
            } => {
                let (c, t) = self.get(*cond)?;
                let (yes, no) = (self.block(*then_block)?, self.block(*else_block)?);
                let inst = self.f.inst(Op::CondBr, 0, t, &[c], &[]);

                inst.aux = yes;
                inst.aux2 = no;
                self.f.end_block(flat, &[yes, no]);
            }
            Term::Switch {
                value,
                ty: t,
                cases,
                default,
            } => {
                let v = self.get_as(*value, *t)?;
                let st = ty(*t)?;
                let mut table: BTreeMap<u64, u32> = BTreeMap::new();

                // A repeated case value keeps its first target.
                for &(c, target) in cases {
                    let target = self.block(target)?;

                    table.entry(c & mask(st.bits())).or_insert(target);
                }

                let default = self.block(*default)?;
                let first = self.f.m.cases.len() as u32;
                let mut succs: Vec<u32> = table.values().copied().collect();

                succs.push(default);
                self.f
                    .m
                    .cases
                    .extend(table.into_iter().map(|(value, block)| jai::Case {
                        value,
                        block,
                        pad: 0,
                    }));
                let count = self.f.m.cases.len() as u32 - first;
                let inst = self.f.inst(Op::Switch, 0, st, &[v], &[]);

                inst.aux = first;
                inst.aux2 = count;
                inst.imm = u64::from(default);
                self.f.end_block(flat, &succs);
            }
            Term::Ret(_) if self.c_out.is_some() => {
                self.c_ret();
                self.f.end_block(flat, &[]);
            }
            Term::Ret(values) => {
                let tys = self.func.sig.returns.clone();
                let mut out = Vec::with_capacity(values.len());

                for (&v, &t) in values.iter().zip(&tys) {
                    out.push((self.get_as(v, t)?, ty(t)?));
                }

                let ops: Vec<u32> = match self.ret_mem.clone() {
                    None => out.iter().map(|&(v, _)| v).collect(),
                    Some((ptr, offsets)) => {
                        for (&(v, t), &offset) in out.iter().zip(&offsets) {
                            let p = self.f.offset(ptr, offset);

                            self.f.store(t, p, v);
                        }

                        Vec::new()
                    }
                };

                self.f.inst(Op::Ret, 0, Ty::I64, &ops, &[]);
                self.f.end_block(flat, &[]);
            }
            Term::Unreachable => {
                self.f.inst(Op::Trap, 0, Ty::I64, &[], &[]);
                self.f.end_block(flat, &[]);
            }
        }

        Ok(())
    }
}

/// The loads and stores of an inline copy of `size` bytes: offsets and classes, widest first.
fn chunks(size: u64) -> impl Iterator<Item = (u64, Ty)> {
    let mut offset = 0;

    std::iter::from_fn(move || {
        let left = size - offset;
        let (n, t) = match left {
            0 => return None,
            8.. => (8, Ty::I64),
            4.. => (4, Ty::I32),
            2.. => (2, Ty::I16),
            _ => (1, Ty::I8),
        };
        let at = offset;

        offset += n;
        Some((at, t))
    })
}
