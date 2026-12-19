//! Ours: the arm64 intrinsics that use the runtime or loop over memory, through `same_as_interp`
//! under `qemu-aarch64`: 128-bit integers (inline products and shifts, `__divti3` and the other
//! C runtime routines), byte table lookups and sign masks, fibers on the `jaic::fiber` routines,
//! `write_string` at compile time, `rdtsc`; a Windows object read back with `llvm-readobj`; and
//! what stays refused.
mod a64_common;

use a64_common::{Body, arm64, check, fold, folded, main_only, program_with, sig};
use jaic::ir::{
    BinOp, Builder, CmpOp, Conv, FuncId, Global, GlobalId, Intrinsic, Program, Ty, Val,
    WideIntArith, WideIntOp,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, build, run};

/// A 16-byte slot holding `v` (little-endian halves); its address.
fn wide(b: &mut Builder, v: u128) -> Val {
    let s = b.slot(16, 16);
    let p = b.slot_addr(s);
    let lo = b.iconst(Ty::I64, v as u64);
    let hi = b.iconst(Ty::I64, (v >> 64) as u64);
    let eight = b.iconst(Ty::I64, 8);
    let ph = b.ptr_add(p, eight);

    b.store(Ty::I64, p, lo);
    b.store(Ty::I64, ph, hi);
    p
}

/// Both halves of the 16 bytes at `p`.
fn halves(b: &mut Builder, p: Val) -> [(Ty, Val); 2] {
    let eight = b.iconst(Ty::I64, 8);
    let ph = b.ptr_add(p, eight);

    [
        (Ty::I64, b.load(Ty::I64, p)),
        (Ty::I64, b.load(Ty::I64, ph)),
    ]
}

const WIDE: [u128; 8] = [
    0,
    1,
    7,
    0xffff_ffff_ffff_ffff,
    0x1_0000_0000_0000_0000,
    0x1234_5678_9abc_def0_0fed_cba9_8765_4321,
    u128::MAX,
    1 << 127,
];

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn wide_products_and_shifts_inline() {
    check(folded(|b| {
        let mut out = Vec::new();

        for &x in &WIDE {
            for &y in &WIDE[..6] {
                let (a, c, d) = (wide(b, x), wide(b, y), wide(b, 0));

                b.intrinsic(
                    Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Mul), true),
                    vec![d, a, c],
                    &[],
                );
                out.extend(halves(b, d));
            }

            for n in [0u64, 1, 13, 63, 64, 65, 100, 127, 128, 200, u64::MAX] {
                for (op, signed) in [
                    (WideIntOp::Shl, false),
                    (WideIntOp::Shr, false),
                    (WideIntOp::Shr, true),
                ] {
                    let (a, d) = (wide(b, x), wide(b, 0));
                    let k = b.iconst(Ty::I64, n);

                    b.intrinsic(Intrinsic::WideInt(op, signed), vec![d, a, k], &[]);
                    out.extend(halves(b, d));
                }
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn wide_division_and_conversions_call_the_runtime() {
    check(folded(|b| {
        let mut out = Vec::new();

        for &x in &WIDE {
            for &y in &WIDE[1..7] {
                for (arith, signed) in [
                    (WideIntArith::Div, true),
                    (WideIntArith::Div, false),
                    (WideIntArith::Rem, true),
                    (WideIntArith::Rem, false),
                ] {
                    let (a, c, d) = (wide(b, x), wide(b, y), wide(b, 0));

                    b.intrinsic(
                        Intrinsic::WideInt(WideIntOp::Arith(arith), signed),
                        vec![d, a, c],
                        &[],
                    );
                    out.extend(halves(b, d));
                }
            }

            for (op, ty) in [(WideIntOp::ToF64, Ty::F64), (WideIntOp::ToF32, Ty::F32)] {
                for signed in [true, false] {
                    let a = wide(b, x);

                    out.push((
                        ty,
                        b.intrinsic(Intrinsic::WideInt(op, signed), vec![a], &[ty])
                            .get(0),
                    ));
                }
            }
        }

        for v in [
            0.0,
            -0.0,
            1.5,
            -1.5,
            -0.9,
            1e20,
            -1e20,
            1e38,
            -1e38,
            1e40,
            -1e40,
            f64::INFINITY,
            f64::NAN,
        ] {
            for (op, ty) in [(WideIntOp::FromF64, Ty::F64), (WideIntOp::FromF32, Ty::F32)] {
                for signed in [true, false] {
                    let d = wide(b, 0);
                    let x = b.fconst(ty, v);

                    b.intrinsic(Intrinsic::WideInt(op, signed), vec![d, x], &[]);
                    out.extend(halves(b, d));
                }
            }
        }

        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn byte_lookups_and_sign_masks() {
    check(folded(|b| {
        let mut out = Vec::new();
        let table = b.slot(16, 16);
        let tp = b.slot_addr(table);

        for i in 0..16u64 {
            let o = b.iconst(Ty::I64, i);
            let a = b.ptr_add(tp, o);
            let v = b.iconst(Ty::I8, 0xa0 + i);

            b.store(Ty::I8, a, v);
        }

        for width in [16u8, 32, 64] {
            let idx = b.slot(64, 16);
            let ip = b.slot_addr(idx);
            let dst = b.slot(64, 16);
            let dp = b.slot_addr(dst);

            for i in 0..u64::from(width) {
                let o = b.iconst(Ty::I64, i);
                let a = b.ptr_add(ip, o);
                let v = b.iconst(Ty::I8, (i * 37 + 3) % 256);

                b.store(Ty::I8, a, v);
            }

            b.intrinsic(Intrinsic::ByteLookup(width), vec![dp, tp, ip], &[]);

            for i in 0..u64::from(width) / 8 {
                let o = b.iconst(Ty::I64, i * 8);
                let a = b.ptr_add(dp, o);

                out.push((Ty::I64, b.load(Ty::I64, a)));
            }

            out.push((
                Ty::I64,
                b.intrinsic(Intrinsic::SignMask(width), vec![ip], &[Ty::I64])
                    .get(0),
            ));
        }

        out
    }));
}

fn global(p: &mut Program, name: &str, size: u64) -> GlobalId {
    p.add_global(Global {
        name: name.into(),
        size,
        align: 16,
        init: vec![0; size as usize],
        relocs: Vec::new(),
        read_only: false,
        export: None,
        section: None,
    })
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn fibers_switch_back_and_forth() {
    let mut p = Program::default();
    let main_ctx = global(&mut p, "main_ctx", 32);
    let fiber_ctx = global(&mut p, "fiber_ctx", 32);
    let counter = global(&mut p, "counter", 8);
    let stack = global(&mut p, "fiber_stack", 64 * 1024);
    let p = program_with(
        p,
        vec![
            (
                // Adds `data` to the counter and switches back, forever.
                "fiber_entry",
                jaic::ir::Sig {
                    conv: Conv::C,
                    ..sig(&[Ty::I64], &[])
                },
                Box::new(move |b: &mut Builder, _: &[FuncId]| {
                    let step = b.param(0);
                    let top = b.new_block();

                    b.jump(top);
                    b.switch_to(top);
                    let c = b.global_addr(counter);
                    let v = b.load(Ty::I64, c);
                    let w = b.bin(BinOp::Add, Ty::I64, v, step);

                    b.store(Ty::I64, c, w);

                    let (from, to) = (b.global_addr(fiber_ctx), b.global_addr(main_ctx));

                    b.intrinsic(Intrinsic::FiberSwitch, vec![from, to], &[]);
                    b.jump(top);
                }) as Body,
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(move |b: &mut Builder, ids: &[FuncId]| {
                    let f = b.global_addr(fiber_ctx);
                    let s = b.global_addr(stack);
                    let size = b.iconst(Ty::I64, 64 * 1024);
                    let entry = b.func_addr(ids[0]);
                    let step = b.iconst(Ty::I64, 5);

                    b.intrinsic(Intrinsic::FiberInit, vec![f, s, size, entry, step], &[]);

                    let mut seen = Vec::new();

                    for _ in 0..3 {
                        let (from, to) = (b.global_addr(main_ctx), b.global_addr(fiber_ctx));

                        b.intrinsic(Intrinsic::FiberSwitch, vec![from, to], &[]);

                        let c = b.global_addr(counter);

                        seen.push((Ty::I64, b.load(Ty::I64, c)));
                    }

                    b.intrinsic(Intrinsic::FiberFree, vec![f], &[]);

                    let r = fold(b, &seen);

                    b.ret(vec![r]);
                }) as Body,
            ),
        ],
    );

    check(p);
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn write_string_at_compile_time_writes_to_stderr() {
    let mut p = Program::default();
    let text = p.add_global(Global {
        name: "text".into(),
        size: 6,
        align: 1,
        init: b"hello\n".to_vec(),
        relocs: Vec::new(),
        read_only: true,
        export: None,
        section: None,
    });
    let p = program_with(
        p,
        vec![(
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b: &mut Builder, _: &[FuncId]| {
                let t = b.global_addr(text);
                let n = b.iconst(Ty::I64, 6);
                let to_stderr = b.iconst(Ty::I8, 1);

                b.intrinsic(Intrinsic::CompilerWrite, vec![t, n, to_stderr], &[]);

                let r = b.iconst(Ty::I64, 3);

                b.ret(vec![r]);
            }) as Body,
        )],
    );
    let ran = run(Input::Program(p), arm64(), Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        (ran.status, ran.stdout.as_str(), ran.stderr.as_str()),
        (Some(0), "3\n", "hello\n")
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn dynamic_specialize_stops_a_program_that_reaches_it() {
    let p = main_only(|b, _| {
        let s = b.slot(8, 8);
        let a = b.slot_addr(s);
        let r = b
            .intrinsic(Intrinsic::DynamicSpecialize(0), vec![a], &[Ty::I64])
            .get(0);

        b.ret(vec![r]);
    });
    let ran = run(Input::Program(p), arm64(), Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));

    assert_ne!(ran.status, Some(0), "{ran:?}");
}

#[test]
fn x86_asm_blocks_name_the_instruction_and_the_target() {
    // `#asm` x86 instructions are refused before any backend runs; `syscall` reaches the
    // lowering as its intrinsic, refused there.
    let dir = test_support::TempDir::new("direct-a64-x86-asm");
    let cases = [
        (
            "cpuid",
            "main :: () { a, b, c, d: u32; #asm { cpuid a, b, c, d; } }",
            "`cpuid` is an x86-64 instruction and the target is aarch64-linux (arm64); no backend can compile it",
        ),
        (
            "pause",
            "main :: () { #asm { pause; } }",
            "`pause` is an x86-64 instruction and the target is aarch64-linux (arm64); no backend can compile it",
        ),
        (
            "syscall",
            "x86-syscall.jai",
            "direct does not support `syscall`, an x86-64 instruction, on aarch64-linux (arm64), in 'machine_write'",
        ),
    ];

    for (name, source, want) in cases {
        let file = dir.path().join(format!("{name}.jai"));
        let text = if source.ends_with(".jai") {
            std::fs::read_to_string(
                test_support::repo::root()
                    .join("tests/compiler/semantics")
                    .join(source),
            )
            .unwrap()
        } else {
            source.to_string()
        };

        std::fs::write(&file, text).unwrap();

        let built = std::process::Command::new(test_support::toolchain::built_jaic())
            .args([
                "-backend",
                "direct",
                "-quiet",
                "-target",
                "aarch64-linux-gnu",
            ])
            .arg(&file)
            .arg("-exe")
            .arg(dir.path().join(name))
            .current_dir(dir.path())
            .env("JAIC_STDLIB", test_support::repo::stdlib())
            .output()
            .expect("jaic runs");
        let stderr = String::from_utf8_lossy(&built.stderr);

        assert!(
            !built.status.success() && stderr.contains(want),
            "{name}: {stderr}"
        );
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn rdtsc_reads_the_virtual_counter() {
    // Two reads: the first not zero and the second not before it (1 on both sides).
    check(main_only(|b, _| {
        let ts = Intrinsic::X86Timestamp {
            aux: false,
        };
        let t0 = b.intrinsic(ts, vec![], &[Ty::I64]).get(0);
        let t1 = b.intrinsic(ts, vec![], &[Ty::I64]).get(0);
        let zero = b.iconst(Ty::I64, 0);
        let nonzero = b.cmp(CmpOp::Ne, Ty::I64, t0, zero);
        let ordered = b.cmp(CmpOp::UGe, Ty::I64, t1, t0);
        let both = b.bin(BinOp::And, Ty::I8, nonzero, ordered);
        let r = b.conv(jaic::ir::ConvOp::ZExt, Ty::I8, Ty::I64, both);

        b.ret(vec![r]);
    }));
}

/// `llvm-readobj` of `object` with `flag`.
fn readobj(flag: &str, object: &std::path::Path) -> String {
    let out = std::process::Command::new(
        jacket_config::llvm::tool("llvm-readobj").unwrap_or_else(|e| panic!("{e}")),
    )
    .arg(flag)
    .arg(object)
    .output()
    .expect("`llvm-readobj` could not run");

    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn windows_takes_wide_operations_from_the_runtime_and_writes_through_the_crt() {
    // A Jai program for Windows arm64: `sema` gives its 128-bit division, remainder and float
    // conversions to `Runtime_Support` (`int128_needs_runtime`), so the lowering never meets the
    // operations it refuses there. The object, kept by a stand-in linker, is read back.
    let dir = test_support::TempDir::new("direct-a64-windows-wide");
    let source = dir.path().join("wide.jai");
    let kept = dir.path().join("kept.obj");
    let linker = dir.path().join("keep.sh");

    std::fs::write(
        &source,
        r#"#import "Basic";
main :: () {
    a: s128 = -1000000000000000000000;
    u: u128 = 300000000000000000000;
    f := cast(float64) a;
    print("% % % % % %\n", a / 7, a % 7, u / 3, f, cast(s128) f, cast(float32) u);
}
"#,
    )
    .unwrap();
    std::fs::write(
        &linker,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in *.o) cp \"$a\" '{}';; esac; done\n",
            kept.display()
        ),
    )
    .unwrap();

    let chmod = std::process::Command::new("chmod")
        .arg("+x")
        .arg(&linker)
        .status()
        .unwrap();

    assert!(chmod.success());

    let built = std::process::Command::new(test_support::toolchain::built_jaic())
        .args([
            "-backend",
            "direct",
            "-quiet",
            "-target",
            "aarch64-pc-windows-msvc",
        ])
        .arg("-linker")
        .arg(&linker)
        .arg(&source)
        .arg("-exe")
        .arg(dir.path().join("wide.exe"))
        .current_dir(dir.path())
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .expect("jaic runs");

    assert!(
        built.status.success() && kept.exists(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(readobj("--file-headers", &kept).contains("IMAGE_FILE_MACHINE_ARM64"));

    let symbols = readobj("--symbols", &kept);

    for routine in [
        "s128_divide.",
        "s128_remainder.",
        "u128_divide.",
        "s128_to_float64.",
        "s128_from_float64.",
        "u128_to_float32.",
    ] {
        assert!(symbols.contains(&format!("Name: {routine}")), "{routine}");
    }

    for missing in [
        "__divti3",
        "__udivti3",
        "__modti3",
        "__floattidf",
        "__fixdfti",
        "__floatuntisf",
    ] {
        assert!(!symbols.contains(missing), "{missing}");
    }

    // Compile-time `write_string` calls `write`, the C runtime's POSIX name for `_write`
    // (`oldnames.lib`), as on x86-64.
    let p = main_only(|b, _| {
        let z = b.iconst(Ty::Ptr, 0);
        let n = b.iconst(Ty::I64, 0);
        let e = b.iconst(Ty::I8, 1);

        b.intrinsic(Intrinsic::CompilerWrite, vec![z, n, e], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });
    let windows = Target::new(TargetOs::Windows, TargetCpu::Arm64);
    let s = build(Input::Program(p), windows, Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));
    let object = s.with_extension("o");
    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .args(["--target=aarch64-pc-windows-msvc", "-c"])
        .arg(&s)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        readobj("--relocations", &object).contains("IMAGE_REL_ARM64_BRANCH26 write"),
        "{}",
        readobj("--relocations", &object)
    );
}

fn refusal(p: Program, target: Target) -> String {
    build(Input::Program(p), target, Via::TextAsm).expect_err("the lowering refuses this")
}

#[test]
fn what_stays_refused_says_why() {
    // The x86 machine instructions with no arm64 meaning are refused by their `#asm` name, with
    // the target.
    for (op, name, rets) in [
        (Intrinsic::CpuId, "cpuid", &[Ty::I32][..]),
        (Intrinsic::X86Xgetbv, "xgetbv", &[Ty::I32]),
        (
            Intrinsic::X86Random {
                seed: false,
                width: Ty::I64,
            },
            "rdrand",
            &[Ty::I32],
        ),
        (
            Intrinsic::X86Random {
                seed: true,
                width: Ty::I64,
            },
            "rdseed",
            &[Ty::I32],
        ),
        (Intrinsic::X86Pause, "pause", &[]),
        (
            Intrinsic::X86Timestamp {
                aux: true,
            },
            "rdtscp",
            &[Ty::I64, Ty::I32],
        ),
        (Intrinsic::Syscall, "syscall", &[Ty::I32]),
    ] {
        let p = main_only(move |b, _| {
            let z = b.iconst(Ty::I32, 0);
            let args = if rets.is_empty() || matches!(op, Intrinsic::X86Timestamp { .. }) {
                vec![]
            } else {
                vec![z, z]
            };

            b.intrinsic(op, args, rets);

            let r = b.iconst(Ty::I64, 0);

            b.ret(vec![r]);
        });

        assert_eq!(
            refusal(p, arm64()),
            format!(
                "direct does not support `{name}`, an x86-64 instruction, on aarch64-linux (arm64), in 'main'"
            ),
            "{op:?}"
        );
    }

    let windows = Target::new(TargetOs::Windows, TargetCpu::Arm64);
    let p = main_only(|b, _| {
        let (d, x) = (wide(b, 3), wide(b, 4));

        b.intrinsic(
            Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Div), true),
            vec![d, x, x],
            &[],
        );

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });

    // Only hand-built IR meets this: `sema` sends Windows programs to `Runtime_Support` instead
    // (`windows_takes_wide_operations_from_the_runtime_and_writes_through_the_crt`).
    assert!(refusal(p, windows).contains("no `__divti3` there"));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn sha_instructions_run_under_the_function_features() {
    // `sha1h` is a rotation by 30, which the test can state; the interpreter answers 0 for every
    // SHA query (the caller computes), so this is checked against Rust, not the interpreter.
    let x: u32 = 0x1234_5678;
    let mut p = main_only(move |b, _| {
        let s = b.slot(16, 16);
        let src = b.slot_addr(s);
        let d = b.slot(16, 16);
        let dst = b.slot_addr(d);
        let v = b.iconst(Ty::I32, u64::from(x));

        b.store(Ty::I32, src, v);

        let ran = b
            .intrinsic(
                Intrinsic::ArmSha(jaic::ir::ArmSha::Sha1h),
                vec![dst, src],
                &[Ty::I8],
            )
            .get(0);
        let out = b.load(Ty::I32, dst);
        let ran = b.conv(jaic::ir::ConvOp::ZExt, Ty::I8, Ty::I64, ran);
        let out = b.conv(jaic::ir::ConvOp::ZExt, Ty::I32, Ty::I64, out);
        let k = b.iconst(Ty::I64, 32);
        let ran = b.bin(BinOp::Shl, Ty::I64, ran, k);
        let r = b.bin(BinOp::Or, Ty::I64, ran, out);

        b.ret(vec![r]);
    });

    for f in p.funcs.iter_mut().flatten() {
        f.target_features = Some("+sha2".into());
    }

    let ran = run(Input::Program(p), arm64(), Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));
    let expected = (1u64 << 32) | u64::from(x.rotate_left(30));

    assert_eq!(ran.stdout, format!("{expected}\n"), "{ran:?}");
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn wide_product_overflow_checks() {
    let values: [u128; 12] = [
        0,
        1,
        2,
        3,
        0xffff_ffff_ffff_ffff,
        0x1_0000_0000_0000_0000,
        1 << 63,
        1 << 64 | 7,
        (1 << 127) - 1,
        1 << 127,
        u128::MAX,
        (-3i128) as u128,
    ];

    check(folded(move |b| {
        let mut out = Vec::new();

        for &x in &values {
            for &y in &values {
                for signed in [true, false] {
                    let (a, c) = (wide(b, x), wide(b, y));

                    out.push((
                        Ty::I8,
                        b.intrinsic(
                            Intrinsic::WideInt(WideIntOp::Overflows(WideIntArith::Mul), signed),
                            vec![a, c],
                            &[Ty::I8],
                        )
                        .get(0),
                    ));
                }
            }
        }

        // -2^64 * 2^63 is exactly -2^127: the one product of magnitude 2^127 that fits.
        let (a, c) = (wide(b, (-(1i128 << 64)) as u128), wide(b, 1 << 63));

        out.push((
            Ty::I8,
            b.intrinsic(
                Intrinsic::WideInt(WideIntOp::Overflows(WideIntArith::Mul), true),
                vec![a, c],
                &[Ty::I8],
            )
            .get(0),
        ));
        out
    }));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn float_atomics_work_on_the_bits() {
    check(folded(|b| {
        let mut out = Vec::new();

        for ty in [Ty::F32, Ty::F64] {
            let s = b.slot(8, 8);
            let p = b.slot_addr(s);
            let w = b.iconst(Ty::I64, ty.numeric_size());
            let x = b.fconst(ty, 1.5);

            b.intrinsic(
                Intrinsic::AtomicStore(jaic::ir::ORDER_SEQ_CST),
                vec![p, x, w],
                &[],
            );
            out.push((
                ty,
                b.intrinsic(
                    Intrinsic::AtomicLoad(jaic::ir::ORDER_ACQUIRE),
                    vec![p, w],
                    &[ty],
                )
                .get(0),
            ));

            let y = b.fconst(ty, -2.25);

            out.push((
                ty,
                b.intrinsic(
                    Intrinsic::AtomicRmw(jaic::ir::AtomicOp::Xchg, jaic::ir::ORDER_SEQ_CST),
                    vec![p, y, w],
                    &[ty],
                )
                .get(0),
            ));

            for old in [-2.25, 0.5] {
                let o = b.fconst(ty, old);
                let n = b.fconst(ty, 8.0);
                let r = b.intrinsic(Intrinsic::CompareAndSwap, vec![p, o, n, w], &[Ty::I8, ty]);

                out.push((Ty::I8, r.get(0)));
                out.push((ty, r.get(1)));
            }

            out.push((ty, b.load(ty, p)));
        }

        out
    }));
}

#[test]
fn x86_fences_and_prefetches_have_their_arm64_meaning() {
    let p = main_only(|b, _| {
        let s = b.slot(8, 8);
        let a = b.slot_addr(s);

        for f in [
            jaic::ir::X86Fence::Load,
            jaic::ir::X86Fence::Store,
            jaic::ir::X86Fence::Full,
        ] {
            b.intrinsic(Intrinsic::X86Fence(f), vec![], &[]);
        }

        b.intrinsic(
            Intrinsic::X86Prefetch(jaic::ir::X86Prefetch::T0),
            vec![a],
            &[],
        );

        let r = b.iconst(Ty::I64, 5);

        b.ret(vec![r]);
    });
    let s = build(Input::Program(p), arm64(), Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(s).unwrap();

    for barrier in ["dmb\tishld", "dmb\tishst", "dmb\tish\n"] {
        assert!(text.contains(barrier), "{barrier}: {text}");
    }
}

/// The 16 bytes of `text` (padded with zeros) in a slot; its address.
#[allow(
    clippy::disallowed_methods,
    reason = "the program runs on arm64, which is little-endian"
)]
fn bytes16(b: &mut Builder, text: &[u8]) -> Val {
    let s = b.slot(16, 16);
    let p = b.slot_addr(s);
    let mut padded = [0u8; 16];

    padded[..text.len()].copy_from_slice(text);

    for (k, chunk) in padded.chunks(8).enumerate() {
        let o = b.iconst(Ty::I64, 8 * k as u64);
        let a = b.ptr_add(p, o);
        let v = b.iconst(Ty::I64, u64::from_le_bytes(chunk.try_into().unwrap()));

        b.store(Ty::I64, a, v);
    }

    p
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn string_compares_of_every_control() {
    let pairs: [(&[u8], &[u8]); 6] = [
        (b"lo", b"hello world"),
        (b"az09", b"Hello, World 42"),
        (b"wor", b"hello world"),
        (b"hello", b"hello"),
        (b"", b"abc"),
        (&[0x80, 0xff, 1], &[0xff, 0x80, 0x7f, 2, 1]),
    ];

    check(folded(move |b| {
        let mut out = Vec::new();

        // Every aggregation and polarity, bytes and words, signed and not.
        for ctl in (0u8..64).step_by(1) {
            for explicit in [false, true] {
                for &(x, y) in &pairs {
                    let a = bytes16(b, x);
                    let c = bytes16(b, y);
                    let la = b.iconst(
                        Ty::I32,
                        if ctl & 1 == 0 {
                            x.len() as u64
                        } else {
                            (x.len() / 2) as u64
                        },
                    );
                    let lb = b.iconst(Ty::I32, (-(y.len() as i64)) as u64 & 0xffff_ffff);
                    let r = b.intrinsic(
                        Intrinsic::StringCompare(ctl, explicit),
                        vec![a, c, la, lb],
                        &[Ty::I32, Ty::I8, Ty::I8],
                    );

                    out.push((Ty::I32, r.get(0)));
                    out.push((Ty::I8, r.get(1)));
                    out.push((Ty::I8, r.get(2)));
                }
            }
        }

        out
    }));
}

/// The instruction words of the text section of `object`, as `llvm-objdump -d` prints them.
#[allow(
    clippy::disallowed_methods,
    reason = "arm64 instructions are little-endian words"
)]
fn text_words(object: &std::path::Path) -> Vec<u8> {
    let out = std::process::Command::new(
        jacket_config::llvm::tool("llvm-objdump").unwrap_or_else(|e| panic!("{e}")),
    )
    .arg("-d")
    .arg(object)
    .output()
    .expect("the LLVM tool could not run");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut bytes = Vec::new();

    for line in text.lines() {
        let mut parts = line.split_whitespace();

        if let (Some(at), Some(word)) = (parts.next(), parts.next())
            && at.ends_with(':')
            && word.len() == 8
            && let Ok(w) = u32::from_str_radix(word, 16)
        {
            bytes.extend(w.to_le_bytes());
        }
    }

    bytes
}

/// `jaic::fiber::code::AARCH64_WIN_SWITCH` and `AARCH64_PREPARE` are what the Windows arm64
/// module text of `jaic::fiber` assembles to (`llvm-mc`), so a Windows fiber switch keeps the
/// thread environment block's stack bounds as the LLVM backend's does.
#[test]
fn windows_fiber_routines_are_the_assembled_text() {
    let dir = test_support::TempDir::new("direct-a64-win-fiber");
    let text = jaic::fiber::module_asm(jaic::abi::Arch::Win64Arm, false).unwrap();
    let source = dir.path().join("fiber.s");
    let object = dir.path().join("fiber.o");

    std::fs::write(&source, text).unwrap();

    let out = std::process::Command::new(
        jacket_config::llvm::tool("llvm-mc").unwrap_or_else(|e| panic!("{e}")),
    )
    .args(["-triple=aarch64-pc-windows-msvc", "-filetype=obj"])
    .arg(&source)
    .arg("-o")
    .arg(&object)
    .output()
    .expect("the LLVM tool could not run");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let words = text_words(&object);
    let switch = &jaic::fiber::code::AARCH64_WIN_SWITCH;
    let prepare = &jaic::fiber::code::AARCH64_PREPARE;

    assert_eq!(&words[..switch.len()], &switch[..]);
    assert_eq!(
        &words[switch.len()..switch.len() + prepare.len()],
        &prepare[..]
    );
}

#[test]
fn windows_fibers_build_and_assemble() {
    let windows = Target::new(TargetOs::Windows, TargetCpu::Arm64);
    let p = main_only(|b, _| {
        let s = b.slot(64, 16);
        let ctx = b.slot_addr(s);

        b.intrinsic(Intrinsic::FiberSwitch, vec![ctx, ctx], &[]);

        let r = b.iconst(Ty::I64, 0);

        b.ret(vec![r]);
    });
    let s = build(Input::Program(p), windows, Via::TextAsm).unwrap_or_else(|e| panic!("{e}"));
    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = std::process::Command::new(clang)
        .args(["--target=aarch64-pc-windows-msvc", "-c"])
        .arg(&s)
        .arg("-o")
        .arg(s.with_extension("o"))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
