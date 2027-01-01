//! Ours: ten hand-built programs, one per instruction of the Phase 0 slice, through
//! `same_as_interp` on x86-64 Linux with the text emitters; and what the slice refuses.
use jaic::ir::{BinOp, Builder, Callee, CmpOp, Conv, Func, FuncId, Program, Sig, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, export_entry, same_as_interp};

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

/// A program of `funcs` (name, signature, body builder); the last is the entry. The ids of all
/// functions are known to every body, so they can call one another.
type Body = Box<dyn Fn(&mut Builder, &[FuncId])>;

fn program(funcs: Vec<(&str, Sig, Body)>) -> Program {
    let mut program = Program::default();
    let ids: Vec<FuncId> = funcs
        .iter()
        .enumerate()
        .map(|(i, (name, sig, _))| {
            program.reserve_func_with_sig((*name).into(), sig.clone(), 0x100 + i as u64)
        })
        .collect();

    for (i, (name, sig, body)) in funcs.iter().enumerate() {
        let mut b = Builder::new((*name).into(), sig.clone());

        body(&mut b, &ids);
        let func: Func = b.finish();

        program.funcs[ids[i].0 as usize] = Some(func);
    }

    export_entry(&mut program, *ids.last().unwrap());
    program
}

fn main_only(body: impl Fn(&mut Builder, &[FuncId]) + 'static) -> Program {
    program(vec![("main", sig(&[], &[Ty::I64]), Box::new(body))])
}

fn linux() -> Target {
    Target::host()
}

fn check(program: Program) {
    let host = Target::host();

    assert!(
        host.cpu == TargetCpu::X64 && host.os == TargetOs::Linux,
        "these tests run natively on x86-64 Linux"
    );
    same_as_interp(Input::Program(program), linux(), Via::Objects);
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn iconst_and_ret() {
    check(main_only(|b, _| {
        let v = b.iconst(Ty::I64, 42);

        b.ret(vec![v]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn big_and_negative_constants() {
    check(main_only(|b, _| {
        let a = b.iconst(Ty::I64, 0x1234_5678_9abc_def0);
        let c = b.iconst(Ty::I64, u64::MAX - 4);
        let v = b.bin(BinOp::Add, Ty::I64, a, c);

        b.ret(vec![v]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn add_and_sub() {
    check(main_only(|b, _| {
        let a = b.iconst(Ty::I64, 100);
        let c = b.iconst(Ty::I64, 58);
        let d = b.bin(BinOp::Sub, Ty::I64, a, c);
        let e = b.iconst(Ty::I64, 5);
        let f = b.bin(BinOp::Sub, Ty::I64, e, a);
        let g = b.bin(BinOp::Add, Ty::I64, d, f);

        b.ret(vec![g]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn and_or_xor() {
    check(main_only(|b, _| {
        let a = b.iconst(Ty::I64, 0xff);
        let c = b.iconst(Ty::I64, 0x3c);
        let d = b.bin(BinOp::And, Ty::I64, a, c);
        let e = b.iconst(Ty::I64, 0x100);
        let f = b.bin(BinOp::Or, Ty::I64, d, e);
        let g = b.iconst(Ty::I64, 7);
        let h = b.bin(BinOp::Xor, Ty::I64, f, g);

        b.ret(vec![h]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn slots_hold_values() {
    check(main_only(|b, _| {
        let s = b.slot(8, 8);
        let t = b.slot(8, 8);
        let p = b.slot_addr(s);
        let q = b.slot_addr(t);
        let x = b.iconst(Ty::I64, 1234);
        let y = b.iconst(Ty::I64, 4321);

        b.store(Ty::I64, p, x);
        b.store(Ty::I64, q, y);
        let a = b.load(Ty::I64, p);
        let c = b.load(Ty::I64, q);
        let v = b.bin(BinOp::Sub, Ty::I64, c, a);

        b.ret(vec![v]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn narrow_loads_zero_extend_and_compares_use_their_width() {
    check(main_only(|b, _| {
        let s = b.slot(4, 4);
        let p = b.slot_addr(s);
        let x = b.iconst(Ty::I32, 0x7fff_ffff);
        let one = b.iconst(Ty::I32, 1);

        b.store(Ty::I32, p, x);
        let l = b.load(Ty::I32, p);
        let sum = b.bin(BinOp::Add, Ty::I32, l, one);
        let zero = b.iconst(Ty::I32, 0);
        let neg = b.cmp(CmpOp::SLt, Ty::I32, sum, zero);
        let big = b.cmp(CmpOp::UGt, Ty::I32, sum, l);
        let both = b.bin(BinOp::And, Ty::I8, neg, big);
        let yes = b.new_block();
        let no = b.new_block();

        b.branch(both, yes, no);
        b.switch_to(yes);
        let r = b.iconst(Ty::I64, 11);

        b.ret(vec![r]);
        b.switch_to(no);
        let r = b.iconst(Ty::I64, 22);

        b.ret(vec![r]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn direct_call_with_arguments() {
    check(program(vec![
        (
            "add3",
            sig(&[Ty::I64, Ty::I64, Ty::I64], &[Ty::I64]),
            Box::new(|b, _| {
                let (x, y, z) = (b.param(0), b.param(1), b.param(2));
                let s = b.bin(BinOp::Add, Ty::I64, x, y);
                let t = b.bin(BinOp::Sub, Ty::I64, s, z);

                b.ret(vec![t]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                let a = b.iconst(Ty::I64, 50);
                let c = b.iconst(Ty::I64, 20);
                let d = b.iconst(Ty::I64, 7);
                let r = b.call(Callee::Func(ids[0]), vec![a, c, d], &[Ty::I64]);

                b.ret(vec![r.get(0)]);
            }),
        ),
    ]));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn compare_and_branch() {
    check(main_only(|b, _| {
        let a = b.iconst(Ty::I64, 3);
        let c = b.iconst(Ty::I64, 9);
        let lt = b.cmp(CmpOp::SLt, Ty::I64, a, c);
        let yes = b.new_block();
        let no = b.new_block();

        b.branch(lt, yes, no);
        b.switch_to(no);
        let r = b.iconst(Ty::I64, 1);

        b.ret(vec![r]);
        b.switch_to(yes);
        let r = b.iconst(Ty::I64, 7);

        b.ret(vec![r]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn jumps_and_values_across_blocks() {
    check(main_only(|b, _| {
        let a = b.iconst(Ty::I64, 30);
        let mid = b.new_block();
        let end = b.new_block();

        b.jump(mid);
        b.switch_to(mid);
        let c = b.iconst(Ty::I64, 12);
        let d = b.bin(BinOp::Add, Ty::I64, a, c);

        b.jump(end);
        b.switch_to(end);
        let e = b.bin(BinOp::Add, Ty::I64, d, a);

        b.ret(vec![e]);
    }));
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn a_loop_and_recursion() {
    check(program(vec![
        (
            "fib",
            sig(&[Ty::I64], &[Ty::I64]),
            Box::new(|b, ids| {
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
                let n1 = b.bin(BinOp::Sub, Ty::I64, n, one);
                let n2 = b.bin(BinOp::Sub, Ty::I64, n, two);
                let a = b.call(Callee::Func(ids[0]), vec![n1], &[Ty::I64]).get(0);
                let c = b.call(Callee::Func(ids[0]), vec![n2], &[Ty::I64]).get(0);
                let s = b.bin(BinOp::Add, Ty::I64, a, c);

                b.ret(vec![s]);
            }),
        ),
        (
            "main",
            sig(&[], &[Ty::I64]),
            Box::new(|b, ids| {
                // sum = 0; i = 1; while i <= 10 { sum += i; i += 1 }; return sum + fib(10)
                let sum = b.slot(8, 8);
                let i = b.slot(8, 8);
                let sp = b.slot_addr(sum);
                let ip = b.slot_addr(i);
                let zero = b.iconst(Ty::I64, 0);
                let one = b.iconst(Ty::I64, 1);

                b.store(Ty::I64, sp, zero);
                b.store(Ty::I64, ip, one);
                let head = b.new_block();
                let body = b.new_block();
                let done = b.new_block();

                b.jump(head);
                b.switch_to(head);
                let iv = b.load(Ty::I64, ip);
                let ten = b.iconst(Ty::I64, 10);
                let more = b.cmp(CmpOp::SLe, Ty::I64, iv, ten);

                b.branch(more, body, done);
                b.switch_to(body);
                let sv = b.load(Ty::I64, sp);
                let iv = b.load(Ty::I64, ip);
                let s2 = b.bin(BinOp::Add, Ty::I64, sv, iv);
                let one = b.iconst(Ty::I64, 1);
                let i2 = b.bin(BinOp::Add, Ty::I64, iv, one);

                b.store(Ty::I64, sp, s2);
                b.store(Ty::I64, ip, i2);
                b.jump(head);
                b.switch_to(done);
                let total = b.load(Ty::I64, sp);
                let ten = b.iconst(Ty::I64, 10);
                let f = b.call(Callee::Func(ids[0]), vec![ten], &[Ty::I64]).get(0);
                let r = b.bin(BinOp::Add, Ty::I64, total, f);

                b.ret(vec![r]);
            }),
        ),
    ]));
}

#[test]
fn what_the_backend_does_not_do_is_refused_by_name() {
    let mut p = main_only(|b, _| {
        let v = b.iconst(Ty::I64, 1);

        b.ret(vec![v]);
    });

    p.module_asm.push("nop".into());

    let options = jaic_native::Options::default();
    let err = jaic_direct::emit_objects(&mut p, &options, &std::env::temp_dir().join("never.o"))
        .expect_err("module assembly is not compiled");

    assert_eq!(
        err.to_string(),
        "direct does not support module assembly (`@Module_Asm`)"
    );
    // The program is whole afterwards, for another backend.
    assert!(p.funcs[0].is_some());
}

#[test]
fn the_printed_result_is_the_programs() {
    let p = main_only(|b, _| {
        let a = b.iconst(Ty::I64, 40);
        let c = b.iconst(Ty::I64, 2);
        let v = b.bin(BinOp::Add, Ty::I64, a, c);

        b.ret(vec![v]);
    });
    let ran = test_support::direct::run(Input::Program(p), linux(), Via::Objects).unwrap();

    assert_eq!((ran.status, ran.stdout.as_str()), (Some(0), "42\n"));
}
