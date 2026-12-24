//! Ours: a synthetic program of 2,000 functions for measuring what code generation costs per IR
//! instruction (plan section 4 targets at most 400 machine instructions of the compiler).
//!
//! Measured with callgrind, as the difference between a run that lowers the program and one that
//! only builds it, over the IR instruction count it prints:
//!
//! ```text
//! cargo test --release -p jaic-direct --test codegen_cost --no-run
//! valgrind --tool=callgrind <test binary> --ignored --exact synthetic_program_built
//! valgrind --tool=callgrind <test binary> --ignored --exact synthetic_program_lowered
//! valgrind --tool=callgrind <test binary> --ignored --exact synthetic_program_lowered_to_objects
//! valgrind --tool=callgrind <test binary> --ignored --exact synthetic_program_lowered_to_arm64_objects
//! ```
//!
//! The last two are the product: the binary encoders and the ELF writer (`emit_objects`).
//! `synthetic_program_cranelift_objects` is the same program through `-backend cranelift`.
//! `synthetic_program_with_lines_*` add a line marker per statement and a debug record per
//! function, and lower them without and with debug information (against `..._with_lines_built`).
//!
//! Allocation goes through mimalloc, as in `jaic`, so its cost is the product's.
//!
//! Run as a plain test, it checks that the program lowers on both allocators.
use jaic::ir::{BinOp, Builder, Callee, CmpOp, Conv, FuncId, Program, Sig, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_direct::func::alloc::Choice;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const FUNCS: usize = 2000;

fn sig() -> Sig {
    Sig {
        params: vec![Ty::I64, Ty::I64],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// Function `i`: slots, loads and stores, arithmetic, a loop and a call of function `i - 1`,
/// about 25 IR instructions, as compiled Jai procedures mostly are.
fn program() -> (Program, usize) {
    program_with(false)
}

/// [`program`], with `lines` a line marker before each statement and a debug record per function,
/// as a build with debug information has.
fn program_with(lines: bool) -> (Program, usize) {
    let mut program = Program::default();

    program.file_paths.push("synthetic.jai".into());
    let ids: Vec<FuncId> = (0..FUNCS)
        .map(|i| program.reserve_func_with_sig(format!("f{i}"), sig(), i as u64))
        .collect();
    let mut insts = 0;

    for (i, &id) in ids.iter().enumerate() {
        let mut b = Builder::new(format!("f{i}"), sig());

        b.keep_loads();

        let mut line = 1;
        let mut mark = |b: &mut Builder| {
            if lines {
                line += 1;
                b.loc(0, line, 5, 0);
            }
        };

        mark(&mut b);

        let (x, y) = (b.param(0), b.param(1));
        let slot = b.slot(24, 8);
        let base = b.slot_addr(slot);
        let field = b.ptr_offset(base, 8);

        mark(&mut b);
        b.store(Ty::I64, base, x);
        b.store(Ty::I64, field, y);

        let (head, body, done) = (b.new_block(), b.new_block(), b.new_block());

        b.jump(head);
        b.switch_to(head);

        mark(&mut b);
        let n = b.load(Ty::I64, base);
        let limit = b.iconst(Ty::I64, 100);
        let more = b.cmp(CmpOp::SLt, Ty::I64, n, limit);

        b.branch(more, body, done);
        b.switch_to(body);

        mark(&mut b);
        let n = b.load(Ty::I64, base);
        let acc = b.load(Ty::I64, field);
        let three = b.iconst(Ty::I64, 3);
        let t = b.bin(BinOp::Mul, Ty::I64, acc, three);
        let t = b.bin(BinOp::Xor, Ty::I64, t, n);
        let one = b.iconst(Ty::I64, 1);
        let next = b.bin(BinOp::Add, Ty::I64, n, one);

        mark(&mut b);
        b.store(Ty::I64, field, t);
        b.store(Ty::I64, base, next);
        b.jump(head);
        b.switch_to(done);

        mark(&mut b);
        let acc = b.load(Ty::I64, field);
        let r = if i > 0 {
            b.call(Callee::Func(ids[i - 1]), vec![acc, x], &[Ty::I64])
                .get(0)
        } else {
            acc
        };
        let s = b.bin(BinOp::Sub, Ty::I64, r, y);

        b.ret(vec![s]);

        let mut func = b.finish();

        if lines {
            func.debug = Some(Box::new(jaic::ir::FuncDebug {
                name: format!("f{i}"),
                file: 0,
                line: 1,
                result: None,
                scopes: vec![jaic::ir::DebugScope {
                    parent: 0,
                    line: 1,
                    col: 1,
                }],
                vars: Vec::new(),
            }));
        }

        insts += func.blocks.iter().map(|b| b.insts.len() + 1).sum::<usize>();
        program.funcs[id.0 as usize] = Some(func);
    }

    test_support::direct::export_entry(&mut program, ids[FUNCS - 1]);
    (program, insts)
}

fn lower(choice: Choice) -> usize {
    let (mut program, insts) = program();
    let dir = test_support::TempDir::new("direct-cost");
    let options = jaic_native::Options {
        target: Some(Target::new(TargetOs::Linux, TargetCpu::X64)),
        ..jaic_native::Options::default()
    };

    jaic_direct::emit_text_with(&mut program, &options, &dir.path().join("p.s"), choice).unwrap();
    insts
}

fn lower_to_objects(cpu: TargetCpu) -> usize {
    objects(cpu, false, false)
}

/// The program, with line markers when `lines`, to objects with debug information when `debug`.
fn objects(cpu: TargetCpu, lines: bool, debug: bool) -> usize {
    let (mut program, insts) = program_with(lines);
    let dir = test_support::TempDir::new("direct-cost-objects");
    let options = jaic_native::Options {
        target: Some(Target::new(TargetOs::Linux, cpu)),
        debug_info: debug,
        ..jaic_native::Options::default()
    };
    let objects =
        jaic_direct::emit_objects(&mut program, &options, &dir.path().join("p.o")).unwrap();

    assert!(std::fs::metadata(&objects[0]).unwrap().len() > 0);
    insts
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_lowered_to_objects() {
    eprintln!("{} IR instructions", lower_to_objects(TargetCpu::X64));
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_lowered_to_arm64_objects() {
    eprintln!("{} IR instructions", lower_to_objects(TargetCpu::Arm64));
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_with_lines_built() {
    eprintln!("{} IR instructions", program_with(true).1);
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_with_lines_to_objects() {
    eprintln!("{} IR instructions", objects(TargetCpu::X64, true, false));
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_with_lines_to_objects_and_debug_info() {
    eprintln!("{} IR instructions", objects(TargetCpu::X64, true, true));
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_cranelift_objects() {
    let (mut program, insts) = program();
    let dir = test_support::TempDir::new("direct-cost-cranelift");
    let options = jaic_native::Options {
        target: Some(Target::new(TargetOs::Linux, TargetCpu::X64)),
        ..jaic_native::Options::default()
    };

    jaic_cranelift::emit_objects(&mut program, &options, &dir.path().join("p.o")).unwrap();
    eprintln!("{insts} IR instructions");
}

#[test]
fn the_synthetic_program_becomes_objects_on_both_targets() {
    assert!(lower_to_objects(TargetCpu::X64) > 20 * FUNCS);
    assert!(lower_to_objects(TargetCpu::Arm64) > 20 * FUNCS);
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_built() {
    let (program, insts) = program();

    eprintln!(
        "{insts} IR instructions in {} functions",
        program.funcs.len()
    );
}

#[test]
#[ignore = "a measurement; see the file's comment"]
fn synthetic_program_lowered() {
    eprintln!("{} IR instructions", lower(Choice::Greedy));
}

#[test]
fn the_synthetic_program_lowers_on_both_allocators() {
    assert!(lower(Choice::Reference) > 20 * FUNCS);
    assert!(lower(Choice::Greedy) > 20 * FUNCS);
}
