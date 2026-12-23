//! Ours: `Inst::Vector` where its three addresses are values the allocator has to keep, spill and
//! reload: more pointers are live than there are registers, and every operand may be in one. In a
//! function that may use AVX2 the 32-byte ones are `ymm` instructions.
use jaic::ir::{
    BinOp, Builder, Conv, Inst, Intrinsic, LaneKind, LaneOp, LaneSpec, Program, Sig, Ty, Val,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, build, export_entry, same_as_interp};

/// The vectors: more than x86-64 has integer registers.
const VECTORS: u64 = 14;
const BYTES: u64 = 32;

/// Floats held across the vector operations, so their registers are taken.
const FLOATS: u64 = 10;

fn program(features: Option<&str>) -> Program {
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
    let floats: Vec<Val> = (0..FLOATS)
        .map(|i| {
            let at = b.ptr_offset(data, i * 8);

            b.load(Ty::F64, at)
        })
        .collect();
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

    // The byte table lookup and the bit per byte, on the same vectors.
    for i in 0..VECTORS - 2 {
        let i = i as usize;
        let width = [16u8, 32][i % 2];

        b.intrinsic(
            Intrinsic::ByteLookup(width),
            vec![pointers[i], pointers[i + 1], pointers[i + 2]],
            &[],
        );

        let mask = b.intrinsic(Intrinsic::SignMask(width), vec![pointers[i]], &[Ty::I64]);

        hash = b.bin(BinOp::Add, Ty::I64, hash, mask.get(0));
        hash = b.bin(BinOp::Mul, Ty::I64, hash, prime);
    }

    let kept = b.slot(FLOATS * 8, 8);
    let kept = b.slot_addr(kept);

    for (i, &value) in floats.iter().enumerate() {
        let at = b.ptr_offset(kept, i as u64 * 8);

        b.store(Ty::F64, at, value);

        let bits = b.load(Ty::I64, at);

        hash = b.bin(BinOp::Xor, Ty::I64, hash, bits);
        hash = b.bin(BinOp::Mul, Ty::I64, hash, prime);
    }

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
    let mut func = b.finish();

    func.target_features = features.map(str::to_string);
    program.funcs[main.0 as usize] = Some(func);
    export_entry(&mut program, main);
    program
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn vector_operands_that_are_spilled() {
    #[cfg(target_arch = "x86_64")]
    let has_avx2 = std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let has_avx2 = false;

    for features in [None, Some("avx2")] {
        if features.is_some() && !has_avx2 {
            eprintln!("this processor lacks AVX2, so the avx2 program was not run");
            continue;
        }

        for via in [Via::TextAsm, Via::TextAsmReference, Via::Objects] {
            let program = program(features);

            same_as_interp(Input::Program(program), Target::host(), via);
        }
    }
}

/// The same program for wasm: one lane at a time, and with `simd128`.
#[test]
fn wasm_vector_operations() {
    for cpu_is_64 in [false, true] {
        let mut target = Target::new(TargetOs::Wasm, TargetCpu::Wasm);

        target.memory32 = !cpu_is_64;

        for features in [None, Some("simd128")] {
            for via in [Via::TextAsm, Via::Objects] {
                same_as_interp(Input::Program(program(features)), target, via);
            }
        }
    }
}

/// The same program for arm64, where every function uses NEON.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn arm64_vector_operations() {
    let target = Target::new(TargetOs::Linux, TargetCpu::Arm64);

    for via in [Via::TextAsm, Via::TextAsmReference, Via::Objects] {
        same_as_interp(Input::Program(program(None)), target, via);
    }
}

fn listing(features: Option<&str>, os: TargetOs) -> String {
    let target = Target::new(os, TargetCpu::X64);
    let path = build(Input::Program(program(features)), target, Via::TextAsm).unwrap();

    std::fs::read_to_string(path).unwrap()
}

/// Only a function declared for AVX2 holds a VEX instruction, and every `ymm` use ends with
/// `vzeroupper` before control can leave the straight line it is on: no call, jump or return
/// finds the upper halves dirty.
#[test]
fn ymm_code_is_cleared_before_control_leaves() {
    for os in [TargetOs::Linux, TargetOs::Windows] {
        let baseline = listing(None, os);

        assert!(!baseline.contains("ymm") && !baseline.contains("vzeroupper"));

        let wide = listing(Some("avx2"), os);
        let mut dirty = false;
        let mut used = 0;

        for line in wide.lines().map(str::trim) {
            if line.contains("%ymm") {
                dirty = true;
                used += 1;
            } else if line == "vzeroupper" {
                dirty = false;
            }

            let leaves = ["call", "ret", "j", "ud2"]
                .iter()
                .any(|start| line.starts_with(start))
                || line.ends_with(':');

            assert!(!(dirty && leaves), "{os:?}: dirty at {line}");
        }

        assert!(used > 100, "{os:?}: {used} ymm lines");
    }
}

/// On Windows `xmm6` to `xmm15` are the caller's. The code generator's registers stop below
/// them, the `ymm` code included, so nothing has them to save.
#[test]
fn windows_leaves_the_callee_saved_vector_registers_alone() {
    let wide = listing(Some("avx2"), TargetOs::Windows);

    assert!(wide.contains("%ymm"));

    for n in 6..16 {
        for name in [format!("%xmm{n}"), format!("%ymm{n}")] {
            let used = wide
                .lines()
                .find(|line| line.split([' ', ',', '\t']).any(|word| word == name));

            assert_eq!(used, None, "{name}");
        }
    }
}
