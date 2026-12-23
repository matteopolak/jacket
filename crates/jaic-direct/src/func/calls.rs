//! Calls, incoming parameters and aggregate results, built from a [`CallPlan`]: the target
//! supplies only the pieces (`call`, `store_stack_arg`, `load_param`, `load_stack_result`,
//! `copy_bytes`, `load_piece`, `store_piece`, `store_bytes`, `move_bits`), so a convention and a
//! target never know about each other.
//!
//! A by-value C aggregate is an address in the IR. As an argument it is loaded into its register
//! pieces, copied into the outgoing area (`StackCopy`), or copied into the caller's frame and
//! passed by address (`Indirect`). As a result it comes back in register pieces, which are
//! stored through the IR out-pointer, or through the hidden result pointer, which is the IR
//! out-pointer itself. A callee does the mirror image: pieces are stored into a frame area whose
//! address is the parameter.
use jaic::ir::{CallInst, Callee, Conv, Extend, LlvmIntrinsic, Sig, Ty, Val};
use jaic_object::SymId;

use super::cx::{Addr, AddrBase, FuncCx};
use super::lower::{Env, TargetLower};
use crate::abi::{ArgLoc, ArgPlan, CallPlan, Piece, PieceTy, RetPlan};
use crate::reg::{PReg, RegClass, RegSet};
use crate::symbols::SymAccess;

/// What a call jumps to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallTarget {
    Sym(SymId, SymAccess),
    Reg(crate::reg::PReg),
}

/// The IR type a piece is loaded as.
pub fn piece_ty(piece: PieceTy) -> Ty {
    match piece {
        PieceTy::I8 => Ty::I8,
        PieceTy::I16 => Ty::I16,
        PieceTy::I32 => Ty::I32,
        PieceTy::I64 => Ty::I64,
        PieceTy::F32 => Ty::F32,
        PieceTy::F64 => Ty::F64,
        PieceTy::F128 => Ty::F128,
    }
}

/// The bytes of a piece.
pub fn piece_bytes(piece: PieceTy) -> u32 {
    match piece {
        PieceTy::I8 => 1,
        PieceTy::I16 => 2,
        PieceTy::I32 | PieceTy::F32 => 4,
        PieceTy::I64 | PieceTy::F64 => 8,
        PieceTy::F128 => 16,
    }
}

fn offset(addr: Addr, by: u32) -> Addr {
    Addr {
        disp: addr.disp + by as i32,
        ..addr
    }
}

fn at_reg(r: PReg, disp: u32) -> Addr {
    Addr {
        base: AddrBase::Reg(r),
        index: None,
        disp: disp as i32,
    }
}

/// How C has IR parameter `i` of `sig` widened in its register.
fn c_extension(sig: &Sig, i: usize) -> Option<Extend> {
    sig.c_abi
        .as_ref()
        .filter(|_| sig.conv == Conv::C)
        .and_then(|abi| abi.extend.get(i).copied().flatten())
}

/// How C has the result of a procedure with `sig` widened by its callee.
pub fn c_result_extension(sig: &Sig) -> Option<Extend> {
    sig.c_abi
        .as_ref()
        .filter(|_| sig.conv == Conv::C)
        .and_then(|abi| abi.ret_extend)
}

/// The size and alignment of IR parameter `i`'s aggregate, and of the aggregate result.
fn agg_param(sig: &Sig, i: usize) -> (u32, u32) {
    sig.c_abi
        .as_ref()
        .and_then(|abi| abi.params.get(i).cloned().flatten())
        .map_or((16, 8), |l| (l.size as u32, l.align as u32))
}

fn agg_ret(sig: &Sig) -> (u32, u32) {
    sig.c_abi
        .as_ref()
        .and_then(|abi| abi.ret.as_ref())
        .map_or((16, 8), |l| (l.size as u32, l.align as u32))
}

/// Stores `piece`, held in `r`, at `addr`, writing no byte at or past `size` from the start of the
/// aggregate (a 12-byte aggregate's second integer piece is 4 bytes).
fn store_piece_within<T: TargetLower>(t: &mut T, piece: Piece, base: Addr, r: PReg, size: u32) {
    let at = offset(base, piece.offset);
    let left = size.saturating_sub(piece.offset);

    if left >= piece_bytes(piece.ty) || piece_class(piece.ty) == RegClass::Float {
        t.store_piece(piece.ty, &at, r);
    } else if left > 0 {
        t.store_bytes(&at, r, left);
    }
}

/// The register class a piece travels in.
fn piece_class(piece: PieceTy) -> RegClass {
    if matches!(piece, PieceTy::F32 | PieceTy::F64 | PieceTy::F128) {
        RegClass::Float
    } else {
        RegClass::Int
    }
}

/// The address `arg` holds, as the source of a copy: in the target's copy source register when
/// it has one, else in an allocated register.
fn source<T: TargetLower>(t: &mut T, cx: &mut FuncCx<'_>, arg: Val) -> PReg {
    match t.copy_source() {
        Some(r) => {
            cx.copy_to(t, arg, r);
            r
        }
        None => cx.use_reg(t, arg),
    }
}

/// The scratch register of `ty`'s class.
fn scratch<T: TargetLower>(t: &T, ty: Ty) -> PReg {
    t.reg_info().scratch[RegClass::of(ty).index()]
}

/// The signature a call passes: a C-variadic call's extra arguments added as the scalars they
/// are.
fn call_site_sig<'s>(sig: &'s Sig, cx: &FuncCx<'_>, args: &[Val]) -> std::borrow::Cow<'s, Sig> {
    if !sig.c_varargs || args.len() <= sig.params.len() {
        return std::borrow::Cow::Borrowed(sig);
    }

    let mut full = sig.clone();

    for &a in &args[sig.params.len()..] {
        full.params.push(cx.ty(a));
    }

    std::borrow::Cow::Owned(full)
}

/// Loads `piece` from `addr` into `r`, reading no byte at or past `size` from the start of the
/// aggregate.
fn load_piece_within<T: TargetLower>(t: &mut T, piece: Piece, base: Addr, r: PReg, size: u32) {
    let at = offset(base, piece.offset);
    let left = size.saturating_sub(piece.offset);

    if left >= piece_bytes(piece.ty) || piece_class(piece.ty) == RegClass::Float {
        t.load_piece(piece.ty, r, &at);
    } else if left > 0 {
        t.load_bytes(r, &at, left);
    }
}

/// Binds the incoming parameters to their values: register scalars are defined in their
/// registers, stack scalars loaded from the caller's outgoing area, and aggregates given the
/// address of their memory.
pub fn bind_params<T: TargetLower>(t: &mut T, cx: &mut FuncCx<'_>, plan: &CallPlan) {
    let sig = &cx.func().sig;
    let incoming = |off: u32| Addr {
        base: AddrBase::Frame,
        index: None,
        disp: 16 + off as i32,
    };

    // Registers first, so nothing below hands out a register that still holds a parameter.
    for (i, arg) in plan.args.iter().enumerate() {
        match arg {
            // A float in an integer register (a Windows arm64 variadic procedure's fixed
            // parameter): its bits move into a float register.
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Reg(r),
            } if RegClass::of(*ty) != r.class() => {
                cx.take_reg(t, *r);

                let f = cx.def_reg(t, Val(i as u32));

                t.move_bits(*ty, f, *r);
            }
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Reg(r),
            } => {
                // Before the definition, which may store the register to the value's home.
                if sig.conv != Conv::Jai && RegClass::of(*ty) == RegClass::Int {
                    t.zero_extend(*ty, *r);
                }

                cx.def_in(t, Val(i as u32), *r);
            }
            ArgPlan::Indirect {
                loc: ArgLoc::Reg(r),
                ..
            } => cx.def_in(t, Val(i as u32), *r),
            ArgPlan::Pieces(pieces) => {
                for (_, loc) in pieces {
                    if let ArgLoc::Reg(r) = loc {
                        cx.take_reg(t, *r);
                    }
                }
            }
            _ => {}
        }
    }

    if let RetPlan::Sret {
        loc: ArgLoc::Reg(r),
        ..
    } = plan.ret
    {
        cx.def_in(t, Val(sig.out_index() as u32), r);
    }

    for (i, arg) in plan.args.iter().enumerate() {
        let v = Val(i as u32);

        match arg {
            // What arrives in memory goes to the value's home through a scratch register, so
            // any number of stack parameters needs no allocatable register.
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Stack {
                    offset,
                },
            } => {
                let s = scratch(t, *ty);
                let home = cx.home(v);

                t.load_param(*ty, s, *offset);
                t.store_frame(*ty, home, s);
            }
            ArgPlan::Indirect {
                loc: ArgLoc::Stack {
                    offset,
                },
                ..
            } => {
                let s = scratch(t, Ty::Ptr);
                let home = cx.home(v);

                t.load_param(Ty::Ptr, s, *offset);
                t.store_frame(Ty::Ptr, home, s);
            }
            ArgPlan::StackCopy {
                offset, ..
            } => {
                let s = scratch(t, Ty::Ptr);
                let home = cx.home(v);

                t.lea(s, &incoming(*offset));
                t.store_frame(Ty::Ptr, home, s);
            }
            // An aggregate's pieces go to its memory, and its address to the value's home,
            // through scratch registers: no allocatable register per parameter.
            ArgPlan::Pieces(pieces) => {
                let (size, align) = agg_param(sig, i);
                let area = cx.frame_area(size.next_multiple_of(8), align.max(8));

                for &(piece, loc) in pieces {
                    let r = match loc {
                        ArgLoc::Reg(r) => r,
                        ArgLoc::Stack {
                            offset,
                        } => {
                            let r = scratch(t, piece_ty(piece.ty));

                            t.load_param(piece_ty(piece.ty), r, offset);
                            r
                        }
                    };

                    // The frame's own store: a far area's address takes no scratch register.
                    t.store_frame(piece_ty(piece.ty), area.disp + piece.offset as i32, r);
                }

                let s = scratch(t, Ty::Ptr);
                let home = cx.home(v);

                t.lea(s, &area);
                t.store_frame(Ty::Ptr, home, s);
            }
            ArgPlan::Dropped => {
                if let RetPlan::Pieces(_) | RetPlan::X87 = plan.ret {
                    // The result is written here and loaded into its registers at the return.
                    let (size, align) = agg_ret(sig);
                    let area = cx.frame_area(size.next_multiple_of(8), align.max(8));
                    let s = scratch(t, Ty::Ptr);
                    let home = cx.home(v);

                    t.lea(s, &area);
                    t.store_frame(Ty::Ptr, home, s);
                }
            }
            _ => {}
        }
    }

    cx.end_inst(t);
}

/// At a return of a function whose C result is an aggregate: the pieces are loaded from the
/// memory the IR out-pointer names into their registers, or the hidden pointer is returned.
/// Scalar results are the target's.
pub fn ret_aggregate<T: TargetLower>(t: &mut T, cx: &mut FuncCx<'_>, plan: &CallPlan) {
    let out = Val(cx.func().sig.out_index() as u32);

    match &plan.ret {
        RetPlan::Pieces(pieces) => {
            for &(_, r) in pieces {
                cx.take_reg(t, r);
            }

            let p = cx.use_reg(t, out);

            for &(piece, r) in pieces {
                t.load_piece(piece.ty, r, &at_reg(p, piece.offset));
            }
        }
        RetPlan::Sret {
            returned_in: Some(r),
            ..
        } => cx.use_reg_in(t, out, *r),
        RetPlan::X87 => {
            let p = cx.use_reg(t, out);

            t.load_x87(&at_reg(p, 0));
        }
        _ => {}
    }
}

/// Lowers a call: arguments into their locations, the call, then the results.
pub fn lower_call<T: TargetLower>(t: &mut T, cx: &mut FuncCx<'_>, env: &Env<'_>, call: &CallInst) {
    let sig = match &call.callee {
        Callee::Func(id) => env
            .program
            .func_sig(*id)
            .expect("a called function has a signature"),
        Callee::Foreign(id) => {
            let foreign = &env.program.foreigns[id.0 as usize];

            if let Some(op) = LlvmIntrinsic::parse(&foreign.symbol) {
                t.llvm_intrinsic(cx, op, call);
                return;
            }

            &foreign.sig
        }
        Callee::Indirect(_, sig) => sig,
    };
    let target = match &call.callee {
        Callee::Func(id) => Some(CallTarget::Sym(env.symbols.func(*id), SymAccess::Direct)),
        Callee::Foreign(id) => {
            let (sym, access) = env.symbols.foreign(*id);

            Some(CallTarget::Sym(sym, access))
        }
        Callee::Indirect(..) => None,
    };
    let through = match &call.callee {
        Callee::Indirect(v, _) => Some(*v),
        _ => None,
    };
    let sig = call_site_sig(sig, cx, &call.args);

    // A call with the callee's own signature (not a variadic call's) finds its plan by index.
    if let std::borrow::Cow::Borrowed(own) = &sig
        && let Some(plan) = env.callee_plan(&call.callee, own)
    {
        call_with(t, cx, own, plan, target, through, &call.args, &call.results);
        return;
    }

    let plan = cx.plan(env, &sig);

    call_with(
        t,
        cx,
        &sig,
        &plan,
        target,
        through,
        &call.args,
        &call.results,
    );
}

/// Calls `sym`, a routine outside the program (a C library function), with signature `sig`.
pub fn call_helper<T: TargetLower>(
    t: &mut T,
    cx: &mut FuncCx<'_>,
    env: &Env<'_>,
    sym: SymId,
    sig: &Sig,
    args: &[Val],
    results: &[Val],
) {
    let target = Some(CallTarget::Sym(sym, SymAccess::Direct));
    let plan = cx.plan(env, sig);

    call_with(t, cx, sig, &plan, target, None, args, results);
}

/// The operands of a call.
struct Operands<'c> {
    args: &'c [Val],
    results: &'c [Val],
}

/// A call of `target`, or of the address the value `through` holds, with signature `sig`.
#[allow(clippy::too_many_arguments)]
fn call_with<T: TargetLower>(
    t: &mut T,
    cx: &mut FuncCx<'_>,
    sig: &Sig,
    plan: &CallPlan,
    target: Option<CallTarget>,
    through: Option<Val>,
    args: &[Val],
    results: &[Val],
) {
    let call = Operands {
        args,
        results,
    };
    let stack = t.reg_info().stack;
    let at_sp = |off: u32| at_reg(stack, off);
    let mut indirect_regs: Vec<(PReg, Addr)> = Vec::new();
    let mut mismatched: Vec<(Val, Ty, PReg)> = Vec::new();

    // Registers the plan writes without an IR value are taken first, so nothing else lands there.
    for p in &plan.args {
        match p {
            ArgPlan::Pieces(pieces) => {
                for (_, loc) in pieces {
                    if let ArgLoc::Reg(r) = loc {
                        cx.take_reg(t, *r);
                    }
                }
            }
            ArgPlan::Indirect {
                loc: ArgLoc::Reg(r),
                ..
            } => cx.take_reg(t, *r),
            // Written by a bit move below (Windows variadic floats), so held from the start too.
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Reg(r),
            } if RegClass::of(*ty) != r.class() => cx.take_reg(t, *r),
            _ => {}
        }
    }

    // As are the integer copies of Win64's variadic floats: the callee's address must not be
    // left in one.
    for &(_, r) in &plan.float_copies {
        cx.take_reg(t, r);
    }

    // Memory first: each is stored as soon as it is in a register.
    for (i, (&arg, p)) in call.args.iter().zip(&plan.args).enumerate() {
        match p {
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Stack {
                    offset,
                },
            } => {
                let s = scratch(t, cx.ty(arg));

                cx.copy_to(t, arg, s);
                t.store_stack_arg(*ty, *offset, s);
            }
            ArgPlan::StackCopy {
                offset,
                size,
                ..
            } => {
                let src = source(t, cx, arg);

                t.copy_bytes(cx, &at_sp(*offset), &at_reg(src, 0), u64::from(*size));
            }
            ArgPlan::Indirect {
                loc,
                size,
                align,
            } => {
                let area = cx.frame_area(size.next_multiple_of(8), *align);
                let src = source(t, cx, arg);

                t.copy_bytes(cx, &area, &at_reg(src, 0), u64::from(*size));

                match loc {
                    ArgLoc::Reg(r) => indirect_regs.push((*r, area)),
                    ArgLoc::Stack {
                        offset,
                    } => {
                        let s = scratch(t, Ty::Ptr);

                        t.lea(s, &area);
                        t.store_stack_arg(Ty::Ptr, *offset, s);
                    }
                }
            }
            ArgPlan::Pieces(pieces) => {
                let src = match t.piece_source() {
                    Some(r) => {
                        cx.copy_to(t, arg, r);
                        r
                    }
                    None => cx.use_reg(t, arg),
                };
                let (size, _) = agg_param(sig, i);

                for &(piece, loc) in pieces {
                    let from = at_reg(src, piece.offset);

                    match loc {
                        ArgLoc::Reg(r) => load_piece_within(t, piece, at_reg(src, 0), r, size),
                        // Through the source register, its bytes copied without another.
                        ArgLoc::Stack {
                            offset,
                        } if t.piece_source().is_some() => {
                            let bytes = piece_bytes(piece.ty).min(size - piece.offset);

                            t.copy_bytes(cx, &at_sp(offset), &from, u64::from(bytes));
                        }
                        ArgLoc::Stack {
                            offset,
                        } => {
                            let class = piece_class(piece.ty);
                            let tmp = cx.temp(t, class);

                            t.load_piece(piece.ty, tmp, &from);
                            t.store_piece(piece.ty, &at_sp(offset), tmp);
                        }
                    }
                }
            }
            ArgPlan::Scalar {
                ty,
                loc: ArgLoc::Reg(r),
            } if RegClass::of(*ty) != r.class() => mismatched.push((arg, *ty, *r)),
            ArgPlan::Dropped => {
                if let RetPlan::Sret {
                    loc: ArgLoc::Stack {
                        offset,
                    },
                    ..
                } = plan.ret
                {
                    debug_assert_eq!(i, sig.out_index());
                    let r = cx.use_reg(t, arg);

                    t.store_stack_arg(Ty::Ptr, offset, r);
                }
            }
            ArgPlan::Scalar {
                ..
            } => {}
        }
    }

    for (r, area) in indirect_regs {
        t.lea(r, &area);
    }

    for (&arg, p) in call.args.iter().zip(&plan.args) {
        if let ArgPlan::Scalar {
            ty,
            loc: ArgLoc::Reg(r),
        } = p
            && RegClass::of(*ty) == r.class()
        {
            cx.use_reg_in(t, arg, *r);
        }
    }

    for (i, p) in plan.args.iter().enumerate() {
        if let ArgPlan::Scalar {
            ty,
            loc: ArgLoc::Reg(r),
        } = p
            && RegClass::of(*ty) == RegClass::Int
            && let Some(extend) = c_extension(sig, i)
        {
            t.extend_c(*ty, extend == Extend::Sign, *r);
        }
    }

    let out = (sig.out_index() < call.args.len()).then(|| call.args[sig.out_index()]);

    if let (
        RetPlan::Sret {
            loc: ArgLoc::Reg(r),
            ..
        },
        Some(out),
    ) = (&plan.ret, out)
    {
        cx.use_reg_in(t, out, *r);
    }

    // The out-pointer of a result in register pieces is kept in the frame across the call.
    let saved_out = match (&plan.ret, out) {
        (RetPlan::Pieces(_) | RetPlan::X87, Some(out)) => {
            let slot = cx.frame_area(8, 8);
            let s = scratch(t, Ty::Ptr);

            cx.copy_to(t, out, s);
            t.store_frame(Ty::Ptr, slot.disp, s);
            Some(slot)
        }
        _ => None,
    };

    let target = match (target, through) {
        (Some(target), _) => target,
        (None, Some(v)) => CallTarget::Reg(cx.use_reg(t, v)),
        (None, None) => unreachable!("a call has a target"),
    };

    // A variadic float in an integer register (Windows): the register is freed, then written.
    // On Win64 the float is in its `xmm` register too.
    for &(i, r) in &plan.float_copies {
        mismatched.push((call.args[i], cx.ty(call.args[i]), r));
    }

    for &(arg, ty, r) in &mismatched {
        cx.clobber(t, RegSet::of(&[r]));

        let f = cx.use_reg(t, arg);

        cx.take_reg(t, r);
        t.move_bits(ty, r, f);
    }

    cx.clobber(t, plan.clobbers);
    t.call(target, plan);
    cx.release_operands();

    match &plan.ret {
        RetPlan::Scalars {
            in_regs,
            spill,
        } => {
            for (i, res) in call.results.iter().enumerate() {
                if let Some(r) = in_regs.get(i) {
                    // At the width C returns, which a routine of the backend's own may read in a
                    // narrower value (`memcmp`'s sign).
                    if sig.conv != Conv::Jai
                        && let Some(&ty) = sig.returns.get(i)
                        && RegClass::of(ty) == RegClass::Int
                    {
                        t.zero_extend(ty, *r);
                    }

                    cx.def_in(t, *res, *r);

                    continue;
                }

                let Some(ArgLoc::Stack {
                    offset,
                }) = spill
                else {
                    panic!("results past the return registers have a spill area");
                };
                let ty = cx.ty(*res);
                let s = scratch(t, ty);
                let home = cx.home(*res);

                t.load_stack_result(ty, s, offset + 8 * (i - in_regs.len()) as u32);
                t.store_frame(ty, home, s);
            }
        }
        RetPlan::Pieces(pieces) => {
            let slot = saved_out.expect("a result in pieces has an out-pointer");
            let (size, _) = agg_ret(sig);

            for &(_, r) in pieces {
                cx.take_reg(t, r);
            }

            let p = cx.temp(t, RegClass::Int);

            t.load_piece(PieceTy::I64, p, &slot);

            for &(piece, r) in pieces {
                store_piece_within(t, piece, at_reg(p, 0), r, size);
            }
        }
        RetPlan::Sret {
            ..
        } => {}
        RetPlan::X87 => {
            let slot = saved_out.expect("an x87 result has an out-pointer");
            let p = cx.temp(t, RegClass::Int);

            t.load_piece(PieceTy::I64, p, &slot);
            t.store_x87(&at_reg(p, 0));
        }
    }
}
