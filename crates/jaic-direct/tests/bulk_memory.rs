//! Ours: a large copy or zero fill is the C library's `memcpy` or `memset`, as in the other
//! backends, not a byte loop (`rep movsb` is one instruction a byte to an instruction counter);
//! values live across it survive the call.
use jaic::ir::{BinOp, Builder, Program, Sig, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, build, export_entry, same_as_interp};

const BYTES: u64 = 4096;

/// `main` zeroes one large slot, writes three bytes into it, copies it to another and returns the
/// sum of what arrived, plus a value computed before the copy.
fn program() -> Program {
    let sig = Sig {
        params: Vec::new(),
        returns: vec![Ty::I64],
        conv: jaic::ir::Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut program = Program::default();
    let main = program.reserve_func_with_sig("main".into(), sig.clone(), 0x100);
    let mut b = Builder::new("main".into(), sig);
    let (from, to) = (b.slot(BYTES, 16), b.slot(BYTES, 16));
    let (from, to) = (b.slot_addr(from), b.slot_addr(to));
    let kept = b.iconst(Ty::I64, 1000);
    let other = b.iconst(Ty::I64, 7);
    let kept = b.bin(BinOp::Mul, Ty::I64, kept, other);

    b.zero(from, BYTES);

    let places = [0, BYTES / 2, BYTES - 1];

    for (place, value) in places.into_iter().zip([1u64, 2, 3]) {
        let offset = b.iconst(Ty::I64, place);
        let at = b.ptr_add(from, offset);
        let value = b.iconst(Ty::I8, value);

        b.store(Ty::I8, at, value);
    }

    b.copy(to, from, BYTES);

    let mut sum = kept;

    for place in places.into_iter().chain([1]) {
        let offset = b.iconst(Ty::I64, place);
        let at = b.ptr_add(to, offset);
        let byte = b.load(Ty::I8, at);
        let byte = b.conv(jaic::ir::ConvOp::ZExt, Ty::I8, Ty::I64, byte);

        sum = b.bin(BinOp::Add, Ty::I64, sum, byte);
    }

    b.ret(vec![sum]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);
    program
}

fn disassembly(target: Target) -> String {
    let path = build(Input::Program(program()), target, Via::Objects).unwrap();

    test_support::direct::disassemble(&path).unwrap()
}

#[test]
fn a_large_copy_and_fill_call_the_c_library() {
    for cpu in [TargetCpu::X64, TargetCpu::Arm64] {
        let text = disassembly(Target::new(TargetOs::Linux, cpu));

        for routine in ["memset", "memcpy"] {
            // The call's relocation names what it calls.
            assert!(
                text.lines()
                    .map(str::split_whitespace)
                    .any(
                        |mut words| words.next().is_some_and(|kind| kind.starts_with("R_"))
                            && words.next().is_some_and(|sym| sym.starts_with(routine))
                    ),
                "{cpu:?}: no call of {routine}:\n{text}"
            );
        }

        assert!(!text.contains("rep\t"), "{cpu:?}:\n{text}");
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn the_copy_arrives_and_live_values_survive_the_calls() {
    same_as_interp(Input::Program(program()), Target::host(), Via::Objects);
}

/// A large copy whose operands arrive in each other's argument registers: `copy` takes the
/// source first and the destination second, as `memcpy` does not, and `main` checks a byte.
fn swapped() -> Program {
    let sig = |params: &[Ty], returns: &[Ty]| Sig {
        params: params.to_vec(),
        returns: returns.to_vec(),
        conv: jaic::ir::Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut program = Program::default();
    let copy_sig = sig(&[Ty::Ptr, Ty::Ptr], &[]);
    let main_sig = sig(&[], &[Ty::I64]);
    let copy = program.reserve_func_with_sig("copy".into(), copy_sig.clone(), 0x100);
    let main = program.reserve_func_with_sig("main".into(), main_sig.clone(), 0x101);
    let mut b = Builder::new("copy".into(), copy_sig);
    let (from, to) = (b.param(0), b.param(1));

    b.copy(to, from, BYTES);
    b.ret(vec![]);
    program.funcs[copy.0 as usize] = Some(b.finish());

    let mut b = Builder::new("main".into(), main_sig);
    let (from, to) = (b.slot(BYTES, 16), b.slot(BYTES, 16));
    let (from, to) = (b.slot_addr(from), b.slot_addr(to));
    let value = b.iconst(Ty::I8, 9);

    b.zero(from, BYTES);
    b.store(Ty::I8, from, value);
    b.call(jaic::ir::Callee::Func(copy), vec![from, to], &[]);

    let byte = b.load(Ty::I8, to);
    let byte = b.conv(jaic::ir::ConvOp::ZExt, Ty::I8, Ty::I64, byte);

    b.ret(vec![byte]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);
    program
}

#[test]
fn a_large_copy_of_swapped_operands_lowers_on_every_convention() {
    for (os, cpu) in [
        (TargetOs::Linux, TargetCpu::X64),
        (TargetOs::Windows, TargetCpu::X64),
        (TargetOs::Linux, TargetCpu::Arm64),
        (TargetOs::Windows, TargetCpu::Arm64),
    ] {
        build(
            Input::Program(swapped()),
            Target::new(os, cpu),
            Via::Objects,
        )
        .unwrap_or_else(|e| panic!("{os:?} {cpu:?}: {e}"));
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs"
)]
fn a_large_copy_of_swapped_operands_runs() {
    same_as_interp(Input::Program(swapped()), Target::host(), Via::Objects);
}
