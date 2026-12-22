//! The x86-64 instructions an `#asm` block names (`Intrinsic::X86Inst`). Cranelift has no
//! operation or inline assembly for them, so each is a small function holding the instruction
//! (`data::Helper::X86Inst`), one per operand size.
//!
//! A helper takes its operands as they are in the IR. A second result goes to an address passed
//! after the operands, and the 16-byte instructions take the addresses of the destination and
//! the sources.
use cranelift_codegen::ir::{self, AbiParam, types};
use cranelift_codegen::isa::CallConv;
use jaic::ir::{Ty, X86Inst};
use jaic_asm::x64::{Alu, Asm, Cond, Emit, ExtOp, Gpr, Mem, Size, Xmm};
use jaic_asm::{Code, Product};

/// The operation of the assembler for `op`.
fn ext_op(op: X86Inst) -> ExtOp {
    use X86Inst as X;

    match op {
        X::Popcnt => ExtOp::Popcnt,
        X::Lzcnt => ExtOp::Lzcnt,
        X::Tzcnt => ExtOp::Tzcnt,
        X::Blsr => ExtOp::Blsr,
        X::Blsi => ExtOp::Blsi,
        X::Blsmsk => ExtOp::Blsmsk,
        X::Andn => ExtOp::Andn,
        X::Bextr => ExtOp::Bextr,
        X::Bzhi => ExtOp::Bzhi,
        X::Pdep => ExtOp::Pdep,
        X::Pext => ExtOp::Pext,
        X::Shlx => ExtOp::Shlx,
        X::Shrx => ExtOp::Shrx,
        X::Sarx => ExtOp::Sarx,
        X::Rorx(n) => ExtOp::Rorx(n),
        X::Mulx => ExtOp::Mulx,
        X::Crc32 => ExtOp::Crc32,
        X::Adcx => ExtOp::Adcx,
        X::Adox => ExtOp::Adox,
        X::MovbeLoad => ExtOp::MovbeLoad,
        X::MovbeStore => ExtOp::MovbeStore,
        X::Aesenc => ExtOp::Aesenc,
        X::Aesenclast => ExtOp::Aesenclast,
        X::Aesdec => ExtOp::Aesdec,
        X::Aesdeclast => ExtOp::Aesdeclast,
        X::Aesimc => ExtOp::Aesimc,
        X::Aeskeygenassist(n) => ExtOp::Aeskeygenassist(n),
        X::Pclmulqdq(n) => ExtOp::Pclmulqdq(n),
    }
}

/// Whether `op` works on 16 bytes in memory.
pub(crate) fn on_blocks(op: X86Inst) -> bool {
    use X86Inst as X;

    matches!(
        op,
        X::Aesenc
            | X::Aesenclast
            | X::Aesdec
            | X::Aesdeclast
            | X::Aesimc
            | X::Aeskeygenassist(_)
            | X::Pclmulqdq(_)
    )
}

/// Whether `op` has a second result, stored through an address.
pub(crate) fn has_second(op: X86Inst) -> bool {
    matches!(op, X86Inst::Mulx | X86Inst::Adcx | X86Inst::Adox)
}

pub(crate) fn name(op: X86Inst, ty: Ty) -> String {
    let immediate = match op {
        X86Inst::Rorx(n) | X86Inst::Aeskeygenassist(n) | X86Inst::Pclmulqdq(n) => {
            format!("_{n}")
        }
        _ => String::new(),
    };
    let plain = format!("{:?}", ext_op(op));
    let plain = plain.split('(').next().unwrap_or(&plain).to_lowercase();

    format!("jaic.x86.{plain}{immediate}.{}", ty.numeric_size() * 8)
}

pub(crate) fn signature(op: X86Inst, ty: Ty, call_conv: CallConv) -> ir::Signature {
    use X86Inst as X;

    let int = ir::Type::int((ty.numeric_size() * 8) as u16).unwrap_or(types::I64);
    let (params, result): (Vec<ir::Type>, Option<ir::Type>) = match op {
        _ if on_blocks(op) => {
            let sources = if matches!(op, X::Aesimc | X::Aeskeygenassist(_)) {
                1
            } else {
                2
            };

            (vec![types::I64; 1 + sources], None)
        }
        X::Popcnt | X::Lzcnt | X::Tzcnt | X::Blsr | X::Blsi | X::Blsmsk | X::Rorx(_) => {
            (vec![int], Some(int))
        }
        X::Mulx => (vec![int, int, types::I64], Some(int)),
        X::Adcx | X::Adox => (vec![int, int, types::I8, types::I64], Some(int)),
        X::Crc32 => (vec![types::I32, int], Some(types::I32)),
        X::MovbeLoad => (vec![types::I64], Some(int)),
        X::MovbeStore => (vec![types::I64, int], None),
        _ => (vec![int, int], Some(int)),
    };
    let mut sig = ir::Signature::new(call_conv);

    sig.params.extend(params.into_iter().map(AbiParam::new));
    sig.returns.extend(result.map(AbiParam::new));
    sig
}

/// The helper's machine code; `win64` is the Microsoft x64 convention rather than System V.
pub(crate) fn code(op: X86Inst, ty: Ty, win64: bool) -> Vec<u8> {
    use X86Inst as X;

    let size = match ty {
        Ty::I8 => Size::B1,
        Ty::I16 => Size::B2,
        Ty::I32 => Size::B4,
        _ => Size::B8,
    };
    // The registers of the first four arguments.
    let arg: [Gpr; 4] = if win64 {
        [Gpr::RCX, Gpr::RDX, Gpr::R8, Gpr::R9]
    } else {
        [Gpr::RDI, Gpr::RSI, Gpr::RDX, Gpr::RCX]
    };
    let ext = ext_op(op);
    let mut a = Asm::new();

    if on_blocks(op) {
        let (x0, x1) = (Xmm(0), Xmm(1));
        let sources = signature(op, ty, CallConv::SystemV).params.len() - 1;

        a.movdqu_rm(x0, &Mem::base(arg[1], 0));

        if sources == 2 {
            a.movdqu_rm(x1, &Mem::base(arg[2], 0));
            a.ext(ext, size, x0.0, x1.0, 0);
        } else {
            a.ext(ext, size, x0.0, x0.0, 0);
        }

        a.movdqu_mr(&Mem::base(arg[0], 0), x0);
    } else {
        match op {
            X::Mulx => {
                // The out address leaves `rdx` before the factor goes there.
                a.mov_rr(Size::B8, Gpr::R11, arg[2]);
                a.mov_rr(Size::B8, Gpr::RAX, arg[1]);
                a.mov_rr(Size::B8, Gpr::RDX, arg[0]);
                a.ext(ext, size, Gpr::R10.0, Gpr::R9.0, Gpr::RAX.0);
                a.mov_mr(size, &Mem::base(Gpr::R11, 0), Gpr::R9);
                a.mov_rr(Size::B8, Gpr::RAX, Gpr::R10);
            }
            X::Adcx | X::Adox => {
                let (add, cond) = if op == X::Adcx {
                    (-1, Cond::B)
                } else {
                    (127, Cond::O)
                };

                a.mov_rr(Size::B8, Gpr::R11, arg[3]);
                a.mov_rr(Size::B8, Gpr::R10, arg[2]);
                a.mov_rr(Size::B8, Gpr::RAX, arg[0]);
                a.alu_ri(Alu::Add, Size::B1, Gpr::R10, add);
                a.ext(ext, size, Gpr::RAX.0, arg[1].0, 0);
                a.setcc(cond, Gpr::R10);
                a.mov_mr(Size::B1, &Mem::base(Gpr::R11, 0), Gpr::R10);
            }
            X::Crc32 => {
                a.mov_rr(Size::B4, Gpr::RAX, arg[0]);
                a.ext(ext, size, Gpr::RAX.0, arg[1].0, 0);
            }
            X::MovbeStore => a.ext(ext, size, arg[1].0, arg[0].0, 0),
            _ => a.ext(ext, size, Gpr::RAX.0, arg[0].0, arg[1].0),
        }
    }

    a.ret();

    match a.product() {
        Product::Bytes {
            bytes, ..
        } => bytes.to_vec(),
        Product::Text(_) => unreachable!("`Asm` makes bytes"),
    }
}
