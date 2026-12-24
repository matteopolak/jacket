//! Ours: hand-built programs through the wasm lowering, as text assembled by LLVM's `clang`,
//! linked by `wasm-ld` and run by node 24's WASI, on wasm32 and wasm64; each must print what the
//! interpreter prints. The binary encoder's bodies of each program must be the bytes LLVM's
//! assembler makes of the text, but for the relocated fields. Then what the wasm lowering
//! refuses.
use jaic::ir::{
    AtomicOp, BinOp, Builder, Callee, CmpOp, Conv, ConvOp, Func, FuncId, Global, Intrinsic,
    Program, Reloc, RelocTarget, Sig, Term, Ty, UnOp,
};
use jaic::target::Target;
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

type Body = Box<dyn Fn(&mut Builder, &[FuncId], &mut Vec<jaic::ir::GlobalId>)>;

/// A program of `funcs` (name, signature, body); the last is the entry. `globals` are added
/// first and their ids given to every body.
fn program_with(globals: Vec<Global>, funcs: Vec<(&str, Sig, Body)>) -> Program {
    let mut program = Program::default();
    let mut gids: Vec<_> = globals.into_iter().map(|g| program.add_global(g)).collect();
    let ids: Vec<FuncId> = funcs
        .iter()
        .enumerate()
        .map(|(i, (name, sig, _))| {
            program.reserve_func_with_sig((*name).into(), sig.clone(), 0x100 + i as u64)
        })
        .collect();

    for (i, (name, sig, body)) in funcs.iter().enumerate() {
        let mut b = Builder::new((*name).into(), sig.clone());

        body(&mut b, &ids, &mut gids);
        let func: Func = b.finish();

        program.funcs[ids[i].0 as usize] = Some(func);
    }

    export_entry(&mut program, *ids.last().unwrap());
    program
}

fn program(funcs: Vec<(&str, Sig, Body)>) -> Program {
    program_with(Vec::new(), funcs)
}

fn main_only(body: impl Fn(&mut Builder) + 'static) -> Program {
    program(vec![(
        "main",
        sig(&[], &[Ty::I64]),
        Box::new(move |b, _, _| body(b)),
    )])
}

fn wasm32() -> Target {
    Target {
        memory32: true,
        ..Target::wasi()
    }
}

fn wasm64() -> Target {
    Target::wasi()
}

/// Runs the program built by `make` on both widths, and compares the encodings.
fn check(make: impl Fn() -> Program) {
    for target in [wasm32(), wasm64()] {
        same_as_interp(Input::Program(make()), target, Via::TextAsm);
        same_as_interp(Input::Program(make()), target, Via::Objects);
        same_encoding(&make, target);
    }
}

fn uleb(bytes: &[u8], at: &mut usize) -> u64 {
    let (mut v, mut shift) = (0u64, 0);

    loop {
        let b = bytes[*at];

        *at += 1;
        v |= u64::from(b & 0x7f) << shift;
        shift += 7;

        if b & 0x80 == 0 {
            return v;
        }
    }
}

/// The function bodies of the code section of a wasm object.
fn code_bodies(object: &[u8]) -> Vec<Vec<u8>> {
    let mut at = 8;

    while at < object.len() {
        let id = object[at];

        at += 1;
        let size = uleb(object, &mut at) as usize;
        let end = at + size;

        if id == 10 {
            let count = uleb(object, &mut at);

            return (0..count)
                .map(|_| {
                    let n = uleb(object, &mut at) as usize;

                    at += n;
                    object[at - n..at].to_vec()
                })
                .collect();
        }

        at = end;
    }

    panic!("the object has no code section");
}

/// The binary bodies of `make()` equal LLVM's assembly of its text, relocated fields aside.
fn same_encoding(make: impl Fn() -> Program, target: Target) {
    let options = jaic_native::Options {
        target: Some(target),
        ..jaic_native::Options::default()
    };
    let bodies = jaic_direct::emit_wasm_bodies(&make(), &options).expect("binary bodies");
    let text = build(Input::Program(make()), target, Via::TextAsm).expect("text");
    let clang = test_support::toolchain::require_pinned_llvm("clang").expect("LLVM's clang");
    let object = text.with_extension("o");
    let triple = if target.memory32 {
        "--target=wasm32"
    } else {
        "--target=wasm64"
    };
    let mut assemble = std::process::Command::new(clang);

    assemble.arg(triple);

    if !target.memory32 {
        // llvm/llvm-project#242985: the wasm64 assembler rejects a 64-bit `call_indirect` index;
        // drop this once the pinned LLVM has the fix.
        assemble.arg("-Wa,--no-type-check");
    }

    let out = assemble
        .arg("-c")
        .arg(&text)
        .arg("-o")
        .arg(&object)
        .output()
        .expect("clang runs");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let llvm = code_bodies(&std::fs::read(&object).expect("the object"));

    assert_eq!(llvm.len(), bodies.len(), "one body per function");

    // LLVM's code section is not always in definition order: pair each body with an equal one.
    let mut left = llvm;

    for body in bodies {
        let wide = !target.memory32;
        let fields: Vec<(u32, usize)> = body
            .relocs
            .iter()
            .map(|r| {
                let ptr = matches!(
                    r.kind,
                    jaic_object::RelocKind::WasmMemAddrSleb
                        | jaic_object::RelocKind::WasmTableIndexSleb
                );

                (
                    r.at,
                    if ptr && wide {
                        10
                    } else {
                        5
                    },
                )
            })
            .collect();

        let masked = |mut b: Vec<u8>| {
            for &(at, n) in &fields {
                if let Some(field) = b.get_mut(at as usize..at as usize + n) {
                    field.fill(0);
                }
            }

            b
        };
        let ours = masked(body.bytes.clone());
        let found = left
            .iter()
            .position(|theirs| masked(theirs.clone()) == ours);

        match found {
            Some(i) => {
                left.remove(i);
            }
            None => panic!(
                "LLVM made no body like ours for {:?}:\nours {ours:02x?}\nllvm's {left:02x?}",
                body.sym
            ),
        }
    }
}

/// Folds `vals` into one `I64` by `acc = acc * 31 + v`, so every value shows in the result.
fn mix(b: &mut Builder, vals: &[jaic::ir::Val]) -> jaic::ir::Val {
    let mut acc = b.iconst(Ty::I64, 7);
    let k = b.iconst(Ty::I64, 31);

    for &v in vals {
        let ty = b.val_ty(v);
        let v = match ty {
            Ty::I64 => v,
            Ty::I8 | Ty::I16 | Ty::I32 => b.conv(ConvOp::ZExt, ty, Ty::I64, v),
            Ty::F32 => {
                let w = b.conv(ConvOp::FExt, Ty::F32, Ty::F64, v);

                b.conv(ConvOp::Bitcast, Ty::F64, Ty::I64, w)
            }
            Ty::F64 => b.conv(ConvOp::Bitcast, Ty::F64, Ty::I64, v),
            _ => unreachable!(),
        };
        let m = b.bin(BinOp::Mul, Ty::I64, acc, k);

        acc = b.bin(BinOp::Add, Ty::I64, m, v);
    }

    acc
}

#[test]
fn a_constant() {
    check(|| {
        main_only(|b| {
            let v = b.iconst(Ty::I64, 42);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn integer_arithmetic_at_every_width() {
    check(|| {
        main_only(|b| {
            let mut out = Vec::new();

            for ty in [Ty::I8, Ty::I16, Ty::I32, Ty::I64] {
                let x = b.iconst(ty, 0xdead_beef_cafe_f00d);
                let y = b.iconst(ty, 0x1234_5678_9abc_def1);
                let m1 = b.iconst(ty, u64::MAX);
                let min = b.iconst(ty, 1 << (ty.numeric_size() * 8 - 1));

                for op in [
                    BinOp::Add,
                    BinOp::Sub,
                    BinOp::Mul,
                    BinOp::And,
                    BinOp::Or,
                    BinOp::Xor,
                    BinOp::SDiv,
                    BinOp::UDiv,
                    BinOp::SRem,
                    BinOp::URem,
                ] {
                    out.push(b.bin(op, ty, x, y));
                }

                // MIN / -1 wraps; MIN % -1 is 0.
                out.push(b.bin(BinOp::SDiv, ty, min, m1));
                out.push(b.bin(BinOp::SRem, ty, min, m1));
                out.push(b.un(UnOp::Neg, ty, x));
                out.push(b.un(UnOp::Not, ty, x));

                for amount in [0, 1, 7, 8, 15, 16, 31, 32, 63, 64, 200, u64::MAX] {
                    let a = b.iconst(ty, amount);

                    for op in [
                        BinOp::Shl,
                        BinOp::LShr,
                        BinOp::AShr,
                        BinOp::Rotl,
                        BinOp::Rotr,
                    ] {
                        out.push(b.bin(op, ty, x, a));
                        out.push(b.bin(op, ty, min, a));
                    }
                }

                for op in [
                    CmpOp::Eq,
                    CmpOp::Ne,
                    CmpOp::SLt,
                    CmpOp::SLe,
                    CmpOp::SGt,
                    CmpOp::SGe,
                    CmpOp::ULt,
                    CmpOp::ULe,
                    CmpOp::UGt,
                    CmpOp::UGe,
                ] {
                    out.push(b.cmp(op, ty, x, y));
                    out.push(b.cmp(op, ty, min, m1));
                    out.push(b.cmp(op, ty, x, x));
                }
            }

            let v = mix(b, &out);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn narrow_values_wrap_before_they_are_compared_or_widened() {
    check(|| {
        main_only(|b| {
            let x = b.iconst(Ty::I8, 200);
            let y = b.iconst(Ty::I8, 100);
            let s = b.bin(BinOp::Add, Ty::I8, x, y);
            let z = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, s);
            let w = b.conv(ConvOp::SExt, Ty::I8, Ty::I64, x);
            let lt = b.cmp(CmpOp::ULt, Ty::I8, s, y);
            let slt = b.cmp(CmpOp::SLt, Ty::I8, x, y);
            let t = b.conv(ConvOp::Trunc, Ty::I64, Ty::I16, w);
            let tw = b.conv(ConvOp::SExt, Ty::I16, Ty::I32, t);
            let v = mix(b, &[s, z, w, lt, slt, t, tw]);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn floats_and_conversions() {
    check(|| {
        main_only(|b| {
            let mut out = Vec::new();

            for ty in [Ty::F32, Ty::F64] {
                let x = b.fconst(ty, 2.75);
                let y = b.fconst(ty, -1.5e10);
                let nan = b.fconst(ty, f64::NAN);
                let inf = b.fconst(ty, f64::INFINITY);

                for op in [BinOp::FAdd, BinOp::FSub, BinOp::FMul, BinOp::FDiv] {
                    out.push(b.bin(op, ty, x, y));
                }

                out.push(b.un(UnOp::FNeg, ty, x));

                for op in [
                    CmpOp::FEq,
                    CmpOp::FNe,
                    CmpOp::FLt,
                    CmpOp::FLe,
                    CmpOp::FGt,
                    CmpOp::FGe,
                ] {
                    out.push(b.cmp(op, ty, x, y));
                    out.push(b.cmp(op, ty, x, nan));
                }

                for to in [Ty::I8, Ty::I16, Ty::I32, Ty::I64] {
                    for v in [x, y, nan, inf] {
                        out.push(b.conv(ConvOp::FToS, ty, to, v));
                        out.push(b.conv(ConvOp::FToU, ty, to, v));
                    }

                    let i = b.iconst(to, 0xf123_4567_89ab_cdef);

                    out.push(b.conv(ConvOp::SToF, to, ty, i));
                    out.push(b.conv(ConvOp::UToF, to, ty, i));
                }

                for op in [
                    Intrinsic::Sqrt,
                    Intrinsic::Floor,
                    Intrinsic::Ceil,
                    Intrinsic::Round,
                    Intrinsic::Trunc,
                    Intrinsic::Fabs,
                ] {
                    for v in [x, y] {
                        let r = b.intrinsic(op, vec![v], &[ty]);

                        out.push(r.get(0));
                    }
                }
            }

            let half = b.fconst(Ty::F64, -2.5);
            let r = b.intrinsic(Intrinsic::Round, vec![half], &[Ty::F64]);
            let d = b.fconst(Ty::F64, 1.0 / 3.0);
            let f = b.conv(ConvOp::FTrunc, Ty::F64, Ty::F32, d);
            let bits = b.conv(ConvOp::Bitcast, Ty::F32, Ty::I32, f);

            out.extend([r.get(0), f, bits]);

            let v = mix(b, &out);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn a_loop_over_a_slot() {
    // sum = 0; i = 0; while i < 100 { sum += i * i; i += 1 }
    check(|| {
        main_only(|b| {
            let sum = b.slot(8, 8);
            let i = b.slot(4, 4);
            let head = b.new_block();
            let body = b.new_block();
            let exit = b.new_block();
            let ps = b.slot_addr(sum);
            let pi = b.slot_addr(i);
            let zero = b.iconst(Ty::I64, 0);
            let zero32 = b.iconst(Ty::I32, 0);

            b.store(Ty::I64, ps, zero);
            b.store(Ty::I32, pi, zero32);
            b.jump(head);
            b.switch_to(head);
            let ps = b.slot_addr(sum);
            let pi = b.slot_addr(i);
            let iv = b.load(Ty::I32, pi);
            let limit = b.iconst(Ty::I32, 100);
            let more = b.cmp(CmpOp::SLt, Ty::I32, iv, limit);

            b.branch(more, body, exit);
            b.switch_to(body);
            let iv = b.load(Ty::I32, pi);
            let wide = b.conv(ConvOp::SExt, Ty::I32, Ty::I64, iv);
            let sq = b.bin(BinOp::Mul, Ty::I64, wide, wide);
            let s = b.load(Ty::I64, ps);
            let s2 = b.bin(BinOp::Add, Ty::I64, s, sq);

            b.store(Ty::I64, ps, s2);
            let one = b.iconst(Ty::I32, 1);
            let next = b.bin(BinOp::Add, Ty::I32, iv, one);

            b.store(Ty::I32, pi, next);
            b.jump(head);
            b.switch_to(exit);
            let v = b.load(Ty::I64, ps);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn recursion_several_results_and_indirect_calls() {
    check(make_rec);
}

fn make_rec() -> Program {
    {
        program(vec![
            (
                "fib",
                sig(&[Ty::I64], &[Ty::I64]),
                Box::new(|b, ids, _| {
                    let n = b.param(0);
                    let two = b.iconst(Ty::I64, 2);
                    let small = b.cmp(CmpOp::SLt, Ty::I64, n, two);
                    let base = b.new_block();
                    let rec = b.new_block();

                    b.branch(small, base, rec);
                    b.switch_to(base);
                    b.ret(vec![n]);
                    b.switch_to(rec);
                    let one = b.iconst(Ty::I64, 1);
                    let two = b.iconst(Ty::I64, 2);
                    let a = b.bin(BinOp::Sub, Ty::I64, n, one);
                    let c = b.bin(BinOp::Sub, Ty::I64, n, two);
                    let fa = b.call(Callee::Func(ids[0]), vec![a], &[Ty::I64]).get(0);
                    let fc = b.call(Callee::Func(ids[0]), vec![c], &[Ty::I64]).get(0);
                    let s = b.bin(BinOp::Add, Ty::I64, fa, fc);

                    b.ret(vec![s]);
                }),
            ),
            (
                "divmod",
                sig(&[Ty::I32, Ty::I32], &[Ty::I32, Ty::I32, Ty::F64]),
                Box::new(|b, _, _| {
                    let (x, y) = (b.param(0), b.param(1));
                    let q = b.bin(BinOp::SDiv, Ty::I32, x, y);
                    let r = b.bin(BinOp::SRem, Ty::I32, x, y);
                    let f = b.conv(ConvOp::SToF, Ty::I32, Ty::F64, q);

                    b.ret(vec![q, r, f]);
                }),
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(|b, ids, _| {
                    let n = b.iconst(Ty::I64, 20);
                    let f = b.call(Callee::Func(ids[0]), vec![n], &[Ty::I64]).get(0);
                    let x = b.iconst(Ty::I32, -47i64 as u64);
                    let y = b.iconst(Ty::I32, 5);
                    let qr = b.call(
                        Callee::Func(ids[1]),
                        vec![x, y],
                        &[Ty::I32, Ty::I32, Ty::F64],
                    );
                    let p = b.func_addr(ids[0]);
                    let n2 = b.iconst(Ty::I64, 10);
                    let g = b
                        .call(
                            Callee::Indirect(p, Box::new(sig(&[Ty::I64], &[Ty::I64]))),
                            vec![n2],
                            &[Ty::I64],
                        )
                        .get(0);
                    let v = mix(b, &[f, qr.get(0), qr.get(1), qr.get(2), g]);

                    b.ret(vec![v]);
                }),
            ),
        ])
    }
}

fn switch_program(cases: Vec<u64>, values: Vec<u64>, ty: Ty) -> Program {
    main_only(move |b| {
        // For each value: r = r * 10 + (the index of the case it matches, or 9).
        let r = b.slot(8, 8);
        let pr = b.slot_addr(r);
        let zero = b.iconst(Ty::I64, 0);

        b.store(Ty::I64, pr, zero);

        for &value in &values {
            let targets: Vec<_> = cases.iter().map(|_| b.new_block()).collect();
            let default = b.new_block();
            let join = b.new_block();
            let v = b.iconst(ty, value);

            b.terminate(Term::Switch {
                value: v,
                ty,
                cases: cases.iter().copied().zip(targets.iter().copied()).collect(),
                default,
            });

            for (k, &t) in targets.iter().chain([&default]).enumerate() {
                b.switch_to(t);
                let pr = b.slot_addr(r);
                let old = b.load(Ty::I64, pr);
                let ten = b.iconst(Ty::I64, 10);
                let m = b.bin(BinOp::Mul, Ty::I64, old, ten);
                let digit = b.iconst(
                    Ty::I64,
                    if k == cases.len() {
                        9
                    } else {
                        k as u64
                    },
                );
                let n = b.bin(BinOp::Add, Ty::I64, m, digit);

                b.store(Ty::I64, pr, n);
                b.jump(join);
            }

            b.switch_to(join);
        }

        let pr = b.slot_addr(r);
        let v = b.load(Ty::I64, pr);

        b.ret(vec![v]);
    })
}

#[test]
fn dense_and_sparse_switches() {
    check(|| {
        switch_program(
            vec![3, 4, 5, 6, 8],
            vec![2, 3, 8, 6, 7, 9, 1 << 40],
            Ty::I64,
        )
    });
    check(|| switch_program(vec![1, 1000, 77777], vec![1000, 5, 77777, 1], Ty::I32));
    check(|| switch_program(vec![0, 1, 2, 255], vec![255, 2, 7], Ty::I8));
}

#[test]
fn globals_with_pointers_between_them() {
    check(|| {
        let globals = vec![
            Global {
                name: "counter".into(),
                size: 8,
                align: 8,
                init: vec![5, 0, 0, 0, 0, 0, 0, 0],
                relocs: Vec::new(),
                read_only: false,
                export: None,
                section: None,
            },
            Global {
                name: "table".into(),
                size: 16,
                align: 8,
                init: vec![0; 16],
                relocs: vec![Reloc {
                    offset: 0,
                    target: RelocTarget::Global(jaic::ir::GlobalId(0)),
                    addend: 0,
                }],
                read_only: true,
                export: None,
                section: None,
            },
            Global {
                name: "zeros".into(),
                size: 64,
                align: 16,
                init: Vec::new(),
                relocs: Vec::new(),
                read_only: false,
                export: None,
                section: None,
            },
        ];

        program_with(
            globals,
            vec![(
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(|b, _, g| {
                    // *table[0] += 37, through the pointer the data holds.
                    let t = b.global_addr(g[1]);
                    let p = b.load(Ty::Ptr, t);
                    let v = b.load(Ty::I64, p);
                    let k = b.iconst(Ty::I64, 37);
                    let w = b.bin(BinOp::Add, Ty::I64, v, k);

                    b.store(Ty::I64, p, w);
                    let c = b.global_addr(g[0]);
                    let r = b.load(Ty::I64, c);
                    let z = b.global_addr(g[2]);
                    let off = b.iconst(Ty::I64, 40);
                    let zp = b.ptr_add(z, off);
                    let zv = b.load(Ty::I64, zp);
                    let v = mix(b, &[r, zv]);

                    b.ret(vec![v]);
                }),
            )],
        )
    });
}

#[test]
fn copies_fills_and_compares_of_memory() {
    check(|| {
        main_only(|b| {
            let a = b.slot(100, 8);
            let c = b.slot(100, 8);
            let pa = b.slot_addr(a);
            let pc = b.slot_addr(c);
            let mut out = Vec::new();

            b.zero(pa, 100);

            for i in 0..12u64 {
                let off = b.iconst(Ty::I64, i * 7);
                let p = b.ptr_add(pa, off);
                let v = b.iconst(Ty::I8, i * 13 + 1);

                b.store(Ty::I8, p, v);
            }

            b.copy(pc, pa, 13);
            b.copy(pc, pa, 100);
            let n = b.iconst(Ty::I64, 100);
            let eq = b.intrinsic(Intrinsic::Memcmp, vec![pa, pc, n], &[Ty::I16]);

            out.push(eq.get(0));
            let off = b.iconst(Ty::I64, 50);
            let p = b.ptr_add(pc, off);
            let byte = b.iconst(Ty::I8, 0xee);
            let len = b.iconst(Ty::I64, 3);

            b.intrinsic(Intrinsic::Memset, vec![p, byte, len], &[]);
            let gt = b.intrinsic(Intrinsic::Memcmp, vec![pc, pa, n], &[Ty::I16]);
            let lt = b.intrinsic(Intrinsic::Memcmp, vec![pa, pc, n], &[Ty::I16]);

            out.extend([gt.get(0), lt.get(0)]);
            let len = b.iconst(Ty::I64, 40);

            b.intrinsic(Intrinsic::Memcpy, vec![pa, pc, len], &[]);

            for i in 0..13u64 {
                let off = b.iconst(Ty::I64, i * 8);
                let p = b.ptr_add(pa, off);

                out.push(b.load(Ty::I64, p));
            }

            let v = mix(b, &out);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn bit_counts_byte_swaps_overflow_checks_and_wide_products() {
    check(|| {
        main_only(|b| {
            let mut out = Vec::new();

            for (ty, bits) in [(Ty::I8, 8), (Ty::I16, 16), (Ty::I32, 32), (Ty::I64, 64)] {
                let nbits = b.iconst(ty, bits);

                for x in [0u64, 1, 0x80, 0x0f0f_0000_00f0_1200, u64::MAX] {
                    let v = b.iconst(ty, x);

                    for op in [
                        Intrinsic::Popcount,
                        Intrinsic::Ctlz,
                        Intrinsic::Cttz,
                        Intrinsic::Bswap,
                    ] {
                        out.push(b.intrinsic(op, vec![v, nbits], &[ty]).get(0));
                    }
                }

                let width = b.iconst(Ty::I64, bits / 8);

                for (x, y) in [
                    (1u64, 2u64),
                    (u64::MAX, 1),
                    (1 << (bits - 1), u64::MAX),
                    (77, 1 << 30),
                ] {
                    let (x, y) = (b.iconst(ty, x), b.iconst(ty, y));

                    for op in [
                        Intrinsic::SAddOverflow,
                        Intrinsic::UAddOverflow,
                        Intrinsic::SSubOverflow,
                        Intrinsic::USubOverflow,
                        Intrinsic::SMulOverflow,
                        Intrinsic::UMulOverflow,
                    ] {
                        out.push(b.intrinsic(op, vec![x, y, width], &[Ty::I8]).get(0));
                    }
                }
            }

            let x = b.iconst(Ty::I64, 0xfedc_ba98_7654_3210);
            let y = b.iconst(Ty::I64, 0x0123_4567_89ab_cdef);
            let p = b.intrinsic(Intrinsic::MulWide, vec![x, y], &[Ty::I64, Ty::I64]);

            out.extend([p.get(0), p.get(1)]);

            let v = mix(b, &out);

            b.ret(vec![v]);
        })
    });
}

#[test]
fn atomics_are_plain_accesses_on_one_thread() {
    check(|| {
        main_only(|b| {
            let s = b.slot(8, 8);
            let p = b.slot_addr(s);
            let five = b.iconst(Ty::I64, 5);
            let w = b.iconst(Ty::I64, 8);

            b.intrinsic(Intrinsic::AtomicStore(4), vec![p, five, w], &[]);
            let three = b.iconst(Ty::I64, 3);
            let old = b
                .intrinsic(
                    Intrinsic::AtomicRmw(AtomicOp::Add, 4),
                    vec![p, three, w],
                    &[Ty::I64],
                )
                .get(0);
            let eight = b.iconst(Ty::I64, 8);
            let nine = b.iconst(Ty::I64, 9);
            let cas = b.intrinsic(
                Intrinsic::AtomicCas(4, 4),
                vec![p, eight, nine, w],
                &[Ty::I8, Ty::I64],
            );
            let miss = b.intrinsic(
                Intrinsic::CompareAndSwap,
                vec![p, eight, five, w],
                &[Ty::I8, Ty::I64],
            );
            let now = b
                .intrinsic(Intrinsic::AtomicLoad(4), vec![p, w], &[Ty::I64])
                .get(0);
            let v = mix(
                b,
                &[old, cas.get(0), cas.get(1), miss.get(0), miss.get(1), now],
            );

            b.ret(vec![v]);
        })
    });
}

#[test]
fn a_deep_expression_and_many_values() {
    check(|| {
        main_only(|b| {
            let mut acc = b.iconst(Ty::I64, 1);

            for i in 0..3000u64 {
                let k = b.iconst(Ty::I64, i % 17 + 1);
                let m = b.bin(BinOp::Mul, Ty::I64, acc, k);
                let c = b.iconst(Ty::I64, i);

                acc = b.bin(BinOp::Xor, Ty::I64, m, c);
            }

            b.ret(vec![acc]);
        })
    });
}

#[test]
fn fibers_are_refused() {
    let p = main_only(|b| {
        let z = b.iconst(Ty::Ptr, 0);

        b.intrinsic(Intrinsic::FiberFree, vec![z], &[]);
        let v = b.iconst(Ty::I64, 0);

        b.ret(vec![v]);
    });
    let err = build(Input::Program(p), wasm64(), Via::TextAsm).unwrap_err();

    assert!(
        err.contains("Intrinsic(FiberFree) on wasm") && err.contains("in 'main'"),
        "{err}"
    );
}

#[test]
fn the_cycle_counter_is_refused() {
    let p = main_only(|b| {
        let v = b
            .intrinsic(Intrinsic::CycleCounter, vec![], &[Ty::I64])
            .get(0);

        b.ret(vec![v]);
    });
    let err = build(Input::Program(p), wasm32(), Via::TextAsm).unwrap_err();

    assert!(err.contains("Intrinsic(CycleCounter) on wasm"), "{err}");
}

/// `get(p) = *p + 1`, with null checks on, called by `main` with `pointer` (0: null).
/// `main` reaches `DynamicSpecialize`, which only compile-time code runs.
fn dynamic_specialize() -> Program {
    main_only(|b| {
        let s = b.slot(8, 8);
        let a = b.slot_addr(s);
        let r = b
            .intrinsic(Intrinsic::DynamicSpecialize(0), vec![a], &[Ty::I64])
            .get(0);

        b.ret(vec![r]);
    })
}

#[test]
fn dynamic_specialize_traps() {
    for target in [wasm32(), wasm64()] {
        same_encoding(dynamic_specialize, target);

        let ran =
            test_support::direct::run(Input::Program(dynamic_specialize()), target, Via::TextAsm)
                .expect("it builds");

        assert_eq!(ran.status, Some(134), "{ran:?}");
        assert!(ran.stderr.contains("wasm trap"), "{ran:?}");
    }
}

fn null_checked(null: bool) -> Program {
    let mut p = program(vec![
        (
            "get",
            sig(&[Ty::Ptr], &[Ty::I64]),
            Box::new(|b, _, _| {
                let p = b.param(0);
                let v = b.load(Ty::I64, p);
                let one = b.iconst(Ty::I64, 1);
                let w = b.bin(BinOp::Add, Ty::I64, v, one);

                b.store(Ty::I64, p, w);
                b.ret(vec![w]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(move |b, ids, _| {
                let s = b.slot(8, 8);
                let p = if null {
                    b.iconst(Ty::Ptr, 0)
                } else {
                    b.slot_addr(s)
                };
                let k = b.iconst(Ty::I64, 41);

                if !null {
                    b.store(Ty::I64, p, k);
                }

                let v = b.call(Callee::Func(ids[0]), vec![p], &[Ty::I64]).get(0);

                b.ret(vec![v]);
            }),
        ),
    ]);

    for f in p.funcs.iter_mut().flatten() {
        f.null_checks = true;
    }

    p
}

#[test]
fn null_checks_pass_real_addresses() {
    check(|| null_checked(false));
}

#[test]
fn a_null_access_traps() {
    for target in [wasm32(), wasm64()] {
        let ran =
            test_support::direct::run(Input::Program(null_checked(true)), target, Via::TextAsm)
                .expect("it builds");

        assert_eq!(ran.status, Some(134), "{ran:?}");
        assert!(ran.stderr.contains("wasm trap"), "{ran:?}");
    }
}

fn layout(size: u64, fields: &[(u64, Ty)]) -> jaic::ir::AggLayout {
    jaic::ir::AggLayout {
        size,
        align: 8,
        member_align: 8,
        fields: fields.to_vec(),
    }
}

fn c_sig(params: &[Option<jaic::ir::AggLayout>], ret: Option<jaic::ir::AggLayout>) -> Sig {
    Sig {
        params: vec![Ty::Ptr; params.len()],
        returns: Vec::new(),
        conv: Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: Some(Box::new(jaic::ir::CAbi {
            params: params.to_vec(),
            ret,
            ret_indirect: false,
            ret_after_this: false,
            extend: Vec::new(),
            ret_extend: None,
        })),
    }
}

#[test]
fn c_aggregates_by_value_as_scalars_and_through_the_hidden_pointer() {
    let one = || Some(layout(8, &[(0, Ty::F64)]));
    let pair = || Some(layout(16, &[(0, Ty::I64), (8, Ty::I64)]));

    check(move || {
        program(vec![
            (
                // (a: {f64}, b: {i64, i64}) -> {i64, i64}: a travels as an f64, b by pointer to
                // a copy, the result through the hidden pointer.
                "combine",
                c_sig(&[one(), pair(), None], pair()),
                Box::new(|b, _, _| {
                    let (a, p, out) = (b.param(0), b.param(1), b.param(2));
                    let f = b.load(Ty::F64, a);
                    let i = b.conv(ConvOp::FToS, Ty::F64, Ty::I64, f);
                    let x = b.load(Ty::I64, p);
                    let eight = b.iconst(Ty::I64, 8);
                    let py = b.ptr_add(p, eight);
                    let y = b.load(Ty::I64, py);
                    let s = b.bin(BinOp::Add, Ty::I64, i, x);
                    let d = b.bin(BinOp::Sub, Ty::I64, y, i);
                    let out2 = b.ptr_add(out, eight);

                    b.store(Ty::I64, out, s);
                    b.store(Ty::I64, out2, d);
                    b.ret(vec![]);
                }),
            ),
            (
                // (a: {f64}) -> {f64}: the result comes back as an f64.
                "twice",
                c_sig(&[one(), None], one()),
                Box::new(|b, _, _| {
                    let (a, out) = (b.param(0), b.param(1));
                    let f = b.load(Ty::F64, a);
                    let g = b.bin(BinOp::FAdd, Ty::F64, f, f);

                    b.store(Ty::F64, out, g);
                    b.ret(vec![]);
                }),
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(|b, ids, _| {
                    let (sa, sb, so, st) =
                        (b.slot(8, 8), b.slot(16, 8), b.slot(16, 8), b.slot(8, 8));
                    let (a, p, out, t) = (
                        b.slot_addr(sa),
                        b.slot_addr(sb),
                        b.slot_addr(so),
                        b.slot_addr(st),
                    );
                    let f = b.fconst(Ty::F64, 12.75);
                    let x = b.iconst(Ty::I64, 1000);
                    let y = b.iconst(Ty::I64, 5000);
                    let eight = b.iconst(Ty::I64, 8);
                    let py = b.ptr_add(p, eight);

                    b.store(Ty::F64, a, f);
                    b.store(Ty::I64, p, x);
                    b.store(Ty::I64, py, y);
                    b.call(Callee::Func(ids[0]), vec![a, p, out], &[]);
                    b.call(Callee::Func(ids[1]), vec![a, t], &[]);
                    let r0 = b.load(Ty::I64, out);
                    let po = b.ptr_add(out, eight);
                    let r1 = b.load(Ty::I64, po);
                    let tw = b.load(Ty::F64, t);
                    let v = mix(b, &[r0, r1, tw]);

                    b.ret(vec![v]);
                }),
            ),
        ])
    });
}

/// `main` calls WASI's `args_sizes_get(&argc, &size)` and gives `errno * 1000 + argc`: the
/// foreign procedure of the library `wasi_snapshot_preview1` must be that module's import.
fn wasi_call() -> Program {
    let mut p = Program::default();

    p.libraries.push(jaic::ir::Library {
        name: "wasi_snapshot_preview1".into(),
        system: true,
        link_always: false,
        no_dll: false,
        base_dir: String::new(),
    });
    p.foreigns.push(jaic::ir::Foreign {
        symbol: "args_sizes_get".into(),
        library: Some(0),
        sig: Sig {
            conv: Conv::C,
            ..sig(&[Ty::I32, Ty::I32], &[Ty::I32])
        },
        is_data: false,
    });

    let id = p.reserve_func_with_sig("main".into(), sig(&[], &[Ty::I64]), 0x100);
    let mut b = Builder::new("main".into(), sig(&[], &[Ty::I64]));
    let (sa, sb) = (b.slot(8, 8), b.slot(8, 8));
    let (pa, pb) = (b.slot_addr(sa), b.slot_addr(sb));
    // WASI's addresses are 32-bit, also with 64-bit memory.
    let (a, c) = (
        b.conv(ConvOp::Trunc, Ty::Ptr, Ty::I32, pa),
        b.conv(ConvOp::Trunc, Ty::Ptr, Ty::I32, pb),
    );
    let errno = b
        .call(
            Callee::Foreign(jaic::ir::ForeignId(0)),
            vec![a, c],
            &[Ty::I32],
        )
        .get(0);
    let argc = b.load(Ty::I32, pa);
    let e = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, errno);
    let k = b.iconst(Ty::I64, 1000);
    let m = b.bin(BinOp::Mul, Ty::I64, e, k);
    let n = b.conv(ConvOp::ZExt, Ty::I32, Ty::I64, argc);
    let v = b.bin(BinOp::Add, Ty::I64, m, n);

    b.ret(vec![v]);
    p.funcs[id.0 as usize] = Some(b.finish());
    export_entry(&mut p, id);
    p
}

#[test]
fn a_wasi_procedure_is_imported_from_its_module() {
    for target in [wasm32(), wasm64()] {
        for via in [Via::Objects, Via::TextAsm] {
            let ran = test_support::direct::run(Input::Program(wasi_call()), target, via)
                .expect("it builds");

            // node's WASI gives the module one argument, its path.
            assert_eq!(
                (ran.status, ran.stdout.as_str()),
                (Some(0), "1\n"),
                "{via:?}: {ran:?}"
            );
        }
    }
}

/// Every control byte of the SSE4.2 string compares, with implicit and explicit lengths, over a
/// few pairs of operands, folded into one number.
fn string_compares(ctls: std::ops::Range<u8>) -> Program {
    main_only(move |b| {
        let data: [&[u8]; 4] = [
            b"lo\0zzzzzzzzzzzzz",
            b"hello, hello\0xyz",
            &[
                0x61, 0x7a, 0x30, 0x39, 0x80, 0xff, 0x7f, 0, 1, 2, 3, 4, 5, 6, 7, 8,
            ],
            &[
                0x90, 0x7f, 0, 0xfe, 0x81, 0x7e, 0xff, 5, 1, 2, 3, 4, 5, 6, 7, 8,
            ],
        ];
        let slots: Vec<_> = data
            .iter()
            .map(|bytes| {
                let s = b.slot(16, 16);
                let p = b.slot_addr(s);

                for (i, &byte) in bytes.iter().enumerate() {
                    let off = b.iconst(Ty::I64, i as u64);
                    let q = b.ptr_add(p, off);
                    let v = b.iconst(Ty::I8, u64::from(byte));

                    b.store(Ty::I8, q, v);
                }

                p
            })
            .collect();
        let mut out = Vec::new();

        for ctl in ctls.clone() {
            for explicit in [false, true] {
                for (x, y, la, lb) in [(0, 1, 2, 9), (2, 3, -12, 5), (1, 0, 16, 3), (3, 2, 7, 20)] {
                    let la = b.iconst(Ty::I32, la as i64 as u64);
                    let lb = b.iconst(Ty::I32, lb as i64 as u64);
                    let r = b.intrinsic(
                        Intrinsic::StringCompare(ctl, explicit),
                        vec![slots[x], slots[y], la, lb],
                        &[Ty::I32, Ty::I8, Ty::I8],
                    );

                    out.extend([r.get(0), r.get(1), r.get(2)]);
                }
            }
        }

        let v = mix(b, &out);

        b.ret(vec![v]);
    })
}

#[test]
fn sse42_string_compares_with_every_control_byte() {
    for chunk in [0..16u8, 16..32, 32..48, 48..64] {
        let make = || string_compares(chunk.clone());

        same_as_interp(Input::Program(make()), wasm32(), Via::Objects);
        same_as_interp(Input::Program(make()), wasm64(), Via::Objects);
    }
}

#[test]
fn a_c_variadic_procedure_is_defined_and_called() {
    // `pick(a: s64, b: s64, ..) -> s64 #c_call` returns `a - b`; the variadic arguments go into
    // the buffer its last wasm parameter points at.
    let variadic = Sig {
        conv: Conv::C,
        c_varargs: true,
        c_fixed: 2,
        ..sig(&[Ty::I64, Ty::I64], &[Ty::I64])
    };

    check(move || {
        program(vec![
            (
                "pick",
                variadic.clone(),
                Box::new(|b, _, _| {
                    let d = b.bin(BinOp::Sub, Ty::I64, b.param(0), b.param(1));

                    b.ret(vec![d]);
                }),
            ),
            (
                "main",
                sig(&[], &[Ty::I64]),
                Box::new(|b, ids, _| {
                    let x = b.iconst(Ty::I64, 50);
                    let y = b.iconst(Ty::I64, 8);
                    let i = b.iconst(Ty::I32, 3);
                    let f = b.fconst(Ty::F64, 2.5);
                    let v = b
                        .call(Callee::Func(ids[0]), vec![x, y, i, f], &[Ty::I64])
                        .get(0);

                    b.ret(vec![v]);
                }),
            ),
        ])
    });
}

#[test]
fn a_128_bit_division_intrinsic_is_refused() {
    // Sema writes `s128` division as Jai code on wasm; the intrinsic itself would call
    // compiler-rt's `__divti3`, which a WASI module does not have.
    let p = main_only(|b| {
        let s = b.slot(16, 16);
        let p = b.slot_addr(s);

        b.intrinsic(
            Intrinsic::WideInt(
                jaic::ir::WideIntOp::Arith(jaic::ir::WideIntArith::Div),
                true,
            ),
            vec![p, p, p],
            &[],
        );
        let v = b.iconst(Ty::I64, 0);

        b.ret(vec![v]);
    });
    let err = build(Input::Program(p), wasm64(), Via::Objects).unwrap_err();

    assert!(
        err.contains("Intrinsic(WideInt(Arith(Div), true)) on wasm"),
        "{err}"
    );
}

#[test]
fn an_unknown_llvm_intrinsic_is_refused() {
    let mut p = main_only(|b| {
        let v = b
            .call(Callee::Foreign(jaic::ir::ForeignId(0)), vec![], &[Ty::I64])
            .get(0);

        b.ret(vec![v]);
    });

    p.foreigns.push(jaic::ir::Foreign {
        symbol: "llvm.readcyclecounter".into(),
        library: None,
        sig: sig(&[], &[Ty::I64]),
        is_data: false,
    });

    let err = build(Input::Program(p), wasm32(), Via::Objects).unwrap_err();

    assert!(
        err.contains("the LLVM intrinsic `llvm.readcyclecounter` on wasm"),
        "{err}"
    );
}
