//! Ours: the greedy allocator against a checker that executes what it asked for, on hand-built and
//! random functions, with the reference allocator through the same checker.
mod alloc_check;

use alloc_check::{Ev, Operand, Record, Rng, Style, check, generate, lower, regs};
use jaic::ir::{BinOp, Builder, CmpOp, Conv, Sig, Ty, Val};
use jaic_direct::func::alloc::Greedy;
use jaic_direct::func::analysis::{Analysis, Lazy};
use jaic_direct::func::cx::{AddrBase, FuncCx};
use jaic_direct::func::reference::Reference;
use jaic_direct::reg::PReg;
use jaic_object::SymId;

fn sig(params: Vec<Ty>, returns: Vec<Ty>) -> Sig {
    Sig {
        params,
        returns,
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

const STYLE: Style = Style {
    k: 3,
    tight: false,
    careless: false,
};

fn run_greedy(func: &jaic::ir::Func, style: Style) -> Record {
    let mut analysis = Analysis::default();
    let rec = lower::<Greedy<'_>>(func, &mut analysis, style);

    if let Err(e) = check(func, &rec, style.k) {
        panic!("{e}\n{func:#?}\n{:#?}", rec.evs);
    }

    rec
}

fn moves(rec: &Record) -> usize {
    rec.evs
        .iter()
        .filter(|e| !matches!(e, Ev::Op { .. } | Ev::Block(_) | Ev::Def(..) | Ev::Lazy(_)))
        .count()
}

#[test]
fn constants_slot_addresses_and_compares_are_absorbed() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64], vec![Ty::I64]));

    b.keep_loads();

    let p = b.param(0);
    let slot = b.slot(16, 8);
    let addr = b.slot_addr(slot);
    let seven = b.iconst(Ty::I64, 7);

    b.store(Ty::I64, addr, seven);

    let field = b.ptr_offset(addr, 8);

    b.store(Ty::I64, field, p);

    let x = b.load(Ty::I64, field);
    let c = b.cmp(CmpOp::SLt, Ty::I64, p, seven);
    let (yes, no) = (b.new_block(), b.new_block());

    b.branch(c, yes, no);
    b.switch_to(yes);
    b.ret(vec![p]);
    b.switch_to(no);
    b.ret(vec![x]);

    let func = b.finish();
    let mut analysis = Analysis::default();

    analysis.run(&func);

    for (v, kind) in [
        (addr, Lazy::Frame),
        (seven, Lazy::Const),
        (field, Lazy::Offset),
        (c, Lazy::Cmp),
    ] {
        assert_eq!(analysis.info[v.0 as usize].lazy, kind, "value {}", v.0);
    }

    let rec = run_greedy(&func, STYLE);
    let ops: Vec<&Ev> = rec
        .evs
        .iter()
        .filter(|e| matches!(e, Ev::Op { .. }))
        .collect();
    let Ev::Op {
        uses, ..
    } = ops[0]
    else {
        unreachable!()
    };

    assert!(matches!(uses[0].1, Operand::Addr(a) if a.base == AddrBase::Frame));
    assert_eq!(uses[1].1, Operand::Imm(7));

    let Ev::Op {
        uses, ..
    } = ops[2]
    else {
        unreachable!()
    };

    assert!(matches!(uses[0].1, Operand::Addr(a) if a.base == AddrBase::Frame && a.disp == -8));

    let Ev::Op {
        uses, ..
    } = ops[3]
    else {
        unreachable!()
    };

    assert_eq!(uses[0].0, p, "the branch reads the compare's operands");
    assert_eq!(uses[1].1, Operand::Imm(7));
    // The parameter and the loaded value are used in other blocks; nothing else has a home.
    assert_eq!(rec.spills_and_reloads(), (2, 2), "{:?}", rec.evs);
}

#[test]
fn a_dying_operand_gives_its_register_to_the_result() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64, Ty::I64], vec![Ty::I64]));
    let (x, y) = (b.param(0), b.param(1));
    let s = b.bin(BinOp::Add, Ty::I64, x, y);
    let t = b.bin(BinOp::Sub, Ty::I64, s, x);

    b.ret(vec![t]);

    let func = b.finish();
    let rec = run_greedy(&func, STYLE);
    let defs: Vec<(Val, PReg)> = rec
        .evs
        .iter()
        .filter_map(|e| match e {
            Ev::Op {
                defs, ..
            } => defs.first().copied(),
            _ => None,
        })
        .collect();

    // `x` lives on, so `s` is a copy; `s` dies at `t`, so `t` takes its register.
    assert_eq!(defs[1].1, defs[0].1);
    assert_eq!(rec.spills_and_reloads(), (0, 0));
    assert_eq!(
        moves(&rec),
        2,
        "a copy for `s` and the result into r0: {:?}",
        rec.evs
    );
}

#[test]
fn a_value_used_in_another_block_is_stored_once_at_its_definition() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64], vec![Ty::I64]));
    let p = b.param(0);
    let one = b.iconst(Ty::I64, 1);
    let v = b.bin(BinOp::Add, Ty::I64, p, one);
    let (l, r, join) = (b.new_block(), b.new_block(), b.new_block());
    let c = b.cmp(CmpOp::Eq, Ty::I64, v, one);

    b.branch(c, l, r);

    for arm in [l, r] {
        b.switch_to(arm);

        let w = b.bin(BinOp::Xor, Ty::I64, v, v);

        b.store(Ty::I64, b.func.param(0), w);
        b.jump(join);
    }

    b.switch_to(join);
    b.ret(vec![v]);

    let func = b.finish();
    let rec = run_greedy(&func, STYLE);
    let (stores, loads) = rec.spills_and_reloads();

    // The parameter and `v` are stored once each; each later block loads what it reads.
    assert_eq!(stores, 2);
    assert_eq!(loads, 5);
}

#[test]
fn the_value_used_farthest_away_is_evicted() {
    // Three values live with two registers: the one whose last use is farthest leaves.
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64, Ty::I64], vec![Ty::I64]));
    let (x, y) = (b.param(0), b.param(1));
    let slot = b.slot(8, 8);
    let addr = b.slot_addr(slot);
    let z = b.load(Ty::I64, addr);
    let a = b.bin(BinOp::Add, Ty::I64, y, z);
    let c = b.bin(BinOp::Add, Ty::I64, a, x);

    b.ret(vec![c]);

    let func = b.finish();
    let rec = run_greedy(
        &func,
        Style {
            k: 2,
            ..STYLE
        },
    );
    let stores: Vec<&Ev> = rec
        .evs
        .iter()
        .filter(|e| matches!(e, Ev::Store(..)))
        .collect();

    // At the load, `x` (used last) is stored, not `y` (used next).
    assert_eq!(stores, [&Ev::Store(-16, PReg::int(0))], "{:?}", rec.evs);
}

#[test]
fn a_call_saves_what_lives_across_it_and_nothing_else() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64, Ty::I64], vec![Ty::I64]));
    let (x, y) = (b.param(0), b.param(1));
    let r = b
        .call(
            jaic::ir::Callee::Func(jaic::ir::FuncId(0)),
            vec![y],
            &[Ty::I64],
        )
        .get(0);
    let s = b.bin(BinOp::Add, Ty::I64, r, x);

    b.ret(vec![s]);

    let func = b.finish();
    let rec = run_greedy(&func, STYLE);

    // `x` lives across the call: stored once, loaded once. `y` dies at the call.
    assert_eq!(rec.spills_and_reloads(), (1, 1), "{:?}", rec.evs);
}

#[test]
fn a_target_that_emits_lazy_definitions_anyway_still_gets_right_operands() {
    for seed in 0..2000 {
        let generated = generate(&mut Rng::new(seed));

        run_greedy(
            &generated.func,
            Style {
                careless: true,
                ..STYLE
            },
        );
    }
}

#[test]
fn analysis_memory_is_reused() {
    let generated = generate(&mut Rng::new(7));
    let mut analysis = Analysis::default();
    let _ = lower::<Greedy<'_>>(&generated.func, &mut analysis, STYLE);
    let cap = analysis.info.capacity();
    let _ = lower::<Greedy<'_>>(&generated.func, &mut analysis, STYLE);

    assert_eq!(analysis.info.capacity(), cap);

    // The reference allocator runs through the same `FuncCx`.
    let mut analysis = Analysis::default();

    analysis.run(&generated.func);

    let cx: FuncCx<'_, Reference> = FuncCx::new(
        &generated.func,
        &mut analysis,
        regs(3),
        SymId(0),
        Vec::new(),
    );

    assert!(!cx.is_lazy(Val(0)));
}

fn style_for(rng: &mut Rng<'_>) -> Style {
    let k = 2 + rng.below(5) as usize;

    Style {
        k,
        tight: k >= 4 && rng.chance(2),
        careless: rng.chance(6),
    }
}

/// Runs `cases` random functions through both allocators and the checker.
fn random(first: u64, cases: u64) {
    for seed in first..first + cases {
        let mut rng = Rng::new(seed);
        let generated = generate(&mut rng);
        let style = style_for(&mut rng);
        let func = &generated.func;
        let mut analysis = Analysis::default();
        let rec = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            lower::<Greedy<'_>>(func, &mut analysis, style)
        }))
        .unwrap_or_else(|_| panic!("seed {seed}: the greedy allocator panicked"));

        if let Err(e) = check(func, &rec, style.k) {
            panic!("seed {seed}, greedy: {e}\n{func:#?}");
        }

        // The reference allocator needs three registers for a two-address instruction.
        if style.k >= 3 {
            let mut analysis = Analysis::default();
            let rec = lower::<Reference>(func, &mut analysis, style);

            if let Err(e) = check(func, &rec, style.k) {
                panic!("seed {seed}, reference: {e}\n{func:#?}");
            }
        }
    }
}

#[test]
fn random_functions_pass_the_checker() {
    random(0, 20_000);
}

/// The full run: `cargo nextest run -p jaic-direct --release --run-ignored only a_million`.
#[test]
#[ignore = "a long run; see its comment"]
fn a_million_random_functions_pass_the_checker() {
    random(1_000_000, 1_000_000);
}

#[test]
fn spills_and_reloads_on_ten_functions() {
    // (greedy stores, greedy loads, reference stores, reference loads), three registers.
    let expected = [
        (4, 4, 14, 17),
        (3, 4, 15, 17),
        (10, 23, 46, 64),
        (3, 5, 11, 18),
        (4, 5, 17, 17),
        (6, 14, 28, 40),
        (6, 16, 31, 44),
        (2, 2, 11, 12),
        (6, 15, 42, 53),
        (4, 13, 35, 55),
    ];
    let got: Vec<(usize, usize, usize, usize)> = (0..10)
        .map(|seed| {
            let generated = generate(&mut Rng::new(seed * 7919));
            let func = &generated.func;
            let greedy = run_greedy(func, STYLE).spills_and_reloads();
            let mut analysis = Analysis::default();
            let reference = lower::<Reference>(func, &mut analysis, STYLE).spills_and_reloads();

            (greedy.0, greedy.1, reference.0, reference.1)
        })
        .collect();

    assert_eq!(got, expected);
}

#[test]
fn a_constant_too_wide_for_the_instruction_is_made_in_a_register() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64], vec![Ty::I64]));
    let p = b.param(0);
    let big = b.iconst(Ty::I64, 1 << 40);
    let s = b.bin(BinOp::Add, Ty::I64, p, big);

    b.ret(vec![s]);

    let func = b.finish();
    let rec = run_greedy(&func, STYLE);

    assert!(
        rec.evs
            .iter()
            .any(|e| matches!(e, Ev::Const(Ty::I64, _, bits) if *bits == 1 << 40))
    );
    assert!(
        !rec.evs
            .iter()
            .any(|e| matches!(e, Ev::Op { defs, .. } if defs.iter().any(|d| d.0 == big)))
    );
}


#[test]
fn a_chain_of_offsets_past_32_bits_is_made_in_steps_in_one_register() {
    let mut b = Builder::new("f".into(), sig(vec![Ty::I64, Ty::Ptr], vec![]));
    let (x, p) = (b.param(0), b.param(1));
    let big = b.iconst(Ty::I64, 0x7fff_0000);
    let q = b.ptr_add(p, big);
    let r = b.ptr_add(q, big);

    b.store(Ty::I64, r, x);
    b.ret(vec![]);

    let func = b.finish();
    let mut analysis = Analysis::default();

    analysis.run(&func);
    assert_eq!(analysis.info[r.0 as usize].lazy, Lazy::Offset);

    let rec = run_greedy(
        &func,
        Style {
            k: 2,
            ..STYLE
        },
    );
    let leas = rec.evs.iter().filter(|e| matches!(e, Ev::Lea(..))).count();

    assert_eq!(leas, 2, "{:?}", rec.evs);
}
