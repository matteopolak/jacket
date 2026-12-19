//! Ours: the x86-64 lowering for Linux, macOS and Windows on one hand-built program: the
//! assembly text is compared with a snapshot (`tests/snapshots/x64-<os>.s`;
//! `INSTA_UPDATE=always` rewrites them) and assembled with `clang --target` for each. Linux also runs it.
use jaic::ir::{BinOp, Builder, Callee, CmpOp, Conv, ConvOp, Program, Sig, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, build, export_entry, same_as_interp};

fn sig(params: &[Ty], returns: &[Ty]) -> Sig {
    Sig {
        params: params.to_vec(),
        returns: returns.to_vec(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// `sum8(a..h: I64, x: F64) -> (I64, F64)` called from `main`, which also has a frame of several
/// pages (Windows probes it), a division, a float compare and a loop.
fn sample() -> Program {
    let mut program = Program::default();
    let params = [Ty::I64; 8]
        .iter()
        .copied()
        .chain([Ty::F64])
        .collect::<Vec<_>>();
    let callee_sig = sig(&params, &[Ty::I64, Ty::F64]);
    let callee = program.reserve_func_with_sig("sum8".into(), callee_sig.clone(), 0x300);
    let main = program.reserve_func_with_sig("main".into(), sig(&[], &[Ty::I64]), 0x301);
    let mut b = Builder::new("sum8".into(), callee_sig);
    let mut acc = b.param(0);

    for i in 1..8 {
        let p = b.param(i);

        acc = b.bin(BinOp::Add, Ty::I64, acc, p);
    }

    let x = b.param(8);
    let two = b.fconst(Ty::F64, 2.0);
    let y = b.bin(BinOp::FMul, Ty::F64, x, two);

    b.ret(vec![acc, y]);
    program.funcs[callee.0 as usize] = Some(b.finish());

    let mut b = Builder::new("main".into(), sig(&[], &[Ty::I64]));
    let big = b.slot(20000, 16);
    let base = b.slot_addr(big);
    let mut args: Vec<_> = (0..8u64).map(|i| b.iconst(Ty::I64, i * 11 + 3)).collect();

    args.push(b.fconst(Ty::F64, 1.25));
    let r = b.call(Callee::Func(callee), args, &[Ty::I64, Ty::F64]);
    let (n, f) = (r.get(0), r.get(1));
    let at = b.ptr_offset(base, 16000);

    b.store(Ty::I64, at, n);

    let back = b.load(Ty::I64, at);
    let seven = b.iconst(Ty::I64, 7);
    let q = b.bin(BinOp::SDiv, Ty::I64, back, seven);
    let limit = b.fconst(Ty::F64, 2.0);
    let big_enough = b.cmp(CmpOp::FGt, Ty::F64, f, limit);
    let flag = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, big_enough);
    let out = b.bin(BinOp::Add, Ty::I64, q, flag);

    b.ret(vec![out]);
    program.funcs[main.0 as usize] = Some(b.finish());

    export_entry(&mut program, main);
    program
}

fn snapshot(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(format!("x64-{name}.s"));

    let update = jacket_config::env::INSTA_UPDATE
        .get()
        .is_some_and(|v| v == "always");

    if update || !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();

        return;
    }

    let want = std::fs::read_to_string(&path).unwrap();

    assert_eq!(
        text,
        want,
        "{} differs; INSTA_UPDATE=always rewrites it",
        path.display()
    );
}

fn assemble(text_path: &std::path::Path, triple: &str) {
    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .args(["-c", &format!("--target={triple}")])
        .arg(text_path)
        .arg("-o")
        .arg(text_path.with_extension("o"))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "clang --target={triple}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn flavour(os: TargetOs, name: &str, triple: &str) {
    let target = Target::new(os, TargetCpu::X64);
    let path = build(Input::Program(sample()), target, Via::TextAsm).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    assemble(&path, triple);
    snapshot(name, &text);
}

#[test]
fn linux_matches_its_snapshot() {
    flavour(TargetOs::Linux, "linux", "x86_64-linux-gnu");
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn linux_runs() {
    same_as_interp(Input::Program(sample()), Target::host(), Via::TextAsm);
}

#[test]
fn macos_assembles_and_matches_its_snapshot() {
    flavour(TargetOs::MacOS, "macos", "x86_64-apple-macos11");
}

#[test]
fn windows_probes_its_frame_and_matches_its_snapshot() {
    flavour(TargetOs::Windows, "windows", "x86_64-pc-windows-msvc");

    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/x64-windows.s"),
    )
    .unwrap();

    // Five pages of `main`'s frame, touched from the top.
    assert!(text.contains("movq\t-4096(%rbp), %r11"), "{text}");
    assert!(text.contains("movq\t-16384(%rbp), %r11"), "{text}");

    // The epilogue starts with the form Windows' unwinder recognises, never `mov rsp, rbp`.
    assert!(text.contains("leaq\t(%rbp), %rsp"), "{text}");
    assert!(!text.contains("movq\t%rbp, %rsp"), "{text}");
}

/// `syscall(number, a1..a6)`: the instruction, on every OS (the program chose the numbers for
/// its kernel, as LLVM's and Cranelift's lowering leave it).
fn syscall_program() -> Program {
    let mut program = Program::default();
    let main = program.reserve_func_with_sig("main".into(), sig(&[], &[Ty::I64]), 0x310);
    let mut b = Builder::new("main".into(), sig(&[], &[Ty::I64]));
    let args: Vec<_> = [100_000u64, 1, 2, 3, 4, 5, 6]
        .iter()
        .map(|&v| b.iconst(Ty::I64, v))
        .collect();
    let r = b
        .intrinsic(jaic::ir::Intrinsic::Syscall, args, &[Ty::I64])
        .get(0);

    b.ret(vec![r]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);
    program
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn syscall_runs_on_linux() {
    // No system call has this number.
    let ran = test_support::direct::run(
        Input::Program(syscall_program()),
        Target::host(),
        Via::TextAsm,
    )
    .unwrap();

    assert_eq!(ran.stdout, "-38\n", "ENOSYS: {ran:?}");
}

#[test]
fn syscall_is_the_instruction_on_macos_and_windows() {
    for (os, triple) in [
        (TargetOs::MacOS, "x86_64-apple-macos11"),
        (TargetOs::Windows, "x86_64-pc-windows-msvc"),
    ] {
        let path = build(
            Input::Program(syscall_program()),
            Target::new(os, TargetCpu::X64),
            Via::TextAsm,
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();

        assert!(text.contains("\tsyscall\n"), "{text}");

        if os == TargetOs::Windows {
            assert!(
                text.contains("pushq\t%rdi") && text.contains("popq\t%rdi"),
                "{text}"
            );
        }

        assemble(&path, triple);
    }
}

/// Windows: the 128-bit multiplication, shifts and product check, fibers and compile-time
/// `write_string`. rsi and rdi are callee-saved there and never allocated, so code that needs them
/// saves them; calls reserve the 32 bytes of home space. Assembled for `x86_64-pc-windows-msvc`.
#[test]
fn windows_wide_integers_fibers_and_writes_assemble() {
    use jaic::ir::{Intrinsic, WideIntArith, WideIntOp};

    let mut program = Program::default();
    let main = program.reserve_func_with_sig("main".into(), sig(&[], &[Ty::I64]), 0x320);
    let mut b = Builder::new("main".into(), sig(&[], &[Ty::I64]));
    let s = b.slot(64, 16);
    let p = b.slot_addr(s);
    let q = b.ptr_offset(p, 16);
    let d = b.ptr_offset(p, 32);
    let n = b.iconst(Ty::I64, 70);

    b.intrinsic(
        Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Mul), false),
        vec![d, p, q],
        &[],
    );
    b.intrinsic(
        Intrinsic::WideInt(WideIntOp::Shl, false),
        vec![d, p, n],
        &[],
    );

    let over = b
        .intrinsic(
            Intrinsic::WideInt(WideIntOp::Overflows(WideIntArith::Mul), true),
            vec![p, q],
            &[Ty::I8],
        )
        .get(0);
    let fiber = b.slot(32, 8);
    let fiber = b.slot_addr(fiber);
    let stack = b.slot(4096, 16);
    let stack = b.slot_addr(stack);
    let size = b.iconst(Ty::I64, 4096);
    let entry = b.func_addr(main);

    b.intrinsic(
        Intrinsic::FiberInit,
        vec![fiber, stack, size, entry, p],
        &[],
    );

    let len = b.iconst(Ty::I64, 2);
    let to_err = b.iconst(Ty::I8, 0);

    b.intrinsic(Intrinsic::CompilerWrite, vec![p, len, to_err], &[]);

    let r = b.conv(jaic::ir::ConvOp::ZExt, Ty::I8, Ty::I64, over);

    b.ret(vec![r]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);

    let target = Target::new(TargetOs::Windows, TargetCpu::X64);
    let path = build(Input::Program(program), target, Via::TextAsm).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    assert_eq!(
        text.matches("pushq\t%rsi").count(),
        text.matches("popq\t%rsi").count(),
        "{text}"
    );
    assert!(text.matches("pushq\t%rsi").count() >= 3, "{text}");
    // The fiber routines of Microsoft x64 are in the object, and `write` is called.
    assert!(
        text.contains("jaic_fiber_prepare:") && text.contains("call\twrite"),
        "{text}"
    );
    assemble(&path, "x86_64-pc-windows-msvc");
}

/// What the x86-64 lowering refuses, by name: 128-bit division where the toolchain has no
/// `__divti3` (Windows, Android), which sema only leaves in a build without `Runtime_Support`;
/// with it, `Runtime_Support`'s soft procedures do the division (Cranelift refuses it there too;
/// LLVM builds it).
#[test]
fn wide_division_without_the_runtime_routines_is_refused_by_name() {
    use jaic::ir::{Intrinsic, WideIntArith, WideIntOp};

    for os in [TargetOs::Windows, TargetOs::Android] {
        let mut program = Program::default();
        let main = program.reserve_func_with_sig("main".into(), sig(&[], &[Ty::I64]), 0x330);
        let mut b = Builder::new("main".into(), sig(&[], &[Ty::I64]));
        let s = b.slot(48, 16);
        let p = b.slot_addr(s);

        b.intrinsic(
            Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Div), true),
            vec![p, p, p],
            &[],
        );

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
        program.funcs[main.0 as usize] = Some(b.finish());
        export_entry(&mut program, main);

        let err = build(
            Input::Program(program),
            Target::new(os, TargetCpu::X64),
            Via::TextAsm,
        )
        .expect_err("no 128-bit division routine");

        assert!(
            err.contains("direct does not support Intrinsic(WideInt(Arith(Div), true))")
                && err.contains("without `Runtime_Support`")
                && err.contains("in 'main'"),
            "{os:?}: {err}"
        );
    }
}
