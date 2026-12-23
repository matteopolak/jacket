//! Ours: `Inst::Vector` where its three addresses are values the allocator has to keep, spill and
//! reload: more pointers are live than there are registers, and every operand may be in one.
use jaic::ir::{BinOp, Builder, Conv, Inst, LaneKind, LaneOp, LaneSpec, Program, Sig, Ty, Val};
use jaic::target::Target;
use test_support::direct::{Input, Via, export_entry, same_as_interp};

/// The vectors: more than x86-64 has integer registers.
const VECTORS: u64 = 14;
const BYTES: u64 = 32;

fn program() -> Program {
    let sig = Sig {
        params: vec![],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut program = Program::default();
    let main = program.reserve_func_with_sig("main".into(), sig.clone(), 0x400);
    let mut b = Builder::new("main".into(), sig);
    let data = b.slot(VECTORS * BYTES, 16);
    let table = b.slot(VECTORS * 8, 8);
    let data = b.slot_addr(data);
    let table = b.slot_addr(table);

    for word in 0..VECTORS * BYTES / 8 {
        let at = b.ptr_offset(data, word * 8);
        // Lanes on both sides of every size's top bit.
        let value = b.iconst(
            Ty::I64,
            word.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15),
        );

        b.store(Ty::I64, at, value);
    }

    for i in 0..VECTORS {
        let at = b.ptr_offset(table, i * 8);
        let vector = b.ptr_offset(data, i * BYTES);

        b.store(Ty::Ptr, at, vector);
    }

    // Loaded, so each address is a value of its own and not a frame offset.
    let pointers: Vec<Val> = (0..VECTORS)
        .map(|i| {
            let at = b.ptr_offset(table, i * 8);

            b.load(Ty::Ptr, at)
        })
        .collect();
    let operations = [
        LaneOp::Add,
        LaneOp::Min,
        LaneOp::Max,
        LaneOp::Lt,
        LaneOp::Ge,
        LaneOp::Mul,
        LaneOp::Xor,
        LaneOp::Sub,
    ];
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };

    for round in 0..200 {
        let op = operations[round % operations.len()];
        let size = [1u8, 2, 4, 8][next(4) as usize];
        let kind = if next(2) == 0 {
            LaneKind::Unsigned
        } else {
            LaneKind::Signed
        };
        let bytes = [16u8, 32][next(2) as usize];
        let spec = LaneSpec::new(op, kind, size, bytes / size, false).unwrap();
        let dst = pointers[next(VECTORS) as usize];
        let a = pointers[next(VECTORS) as usize];
        let second = pointers[next(VECTORS) as usize];

        b.push(Inst::Vector {
            spec,
            dst,
            a,
            b: second,
        });
    }

    let mut hash = b.iconst(Ty::I64, 0xcbf2_9ce4_8422_2325);
    let prime = b.iconst(Ty::I64, 0x100_0000_01b3);

    for word in 0..VECTORS * BYTES / 8 {
        let at = b.ptr_offset(data, word * 8);
        let value = b.load(Ty::I64, at);
        let mixed = b.bin(BinOp::Xor, Ty::I64, hash, value);

        hash = b.bin(BinOp::Mul, Ty::I64, mixed, prime);
    }

    // Every address is still wanted after the last operation.
    for &p in &pointers {
        let value = b.load(Ty::I64, p);

        hash = b.bin(BinOp::Add, Ty::I64, hash, value);
    }

    b.ret(vec![hash]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);
    program
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn vector_operands_that_are_spilled() {
    for via in [Via::TextAsm, Via::TextAsmReference] {
        same_as_interp(Input::Program(program()), Target::host(), via);
    }
}
