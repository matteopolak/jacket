//! A procedure fills the temporaries a branch may read, and only one side reads them: the filling
//! belongs on that side. `assert(ok, "bad %", x)` builds its message and argument list for every
//! caller, and only a failure looks at them.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use jaic::ir::{
    Builder, Callee, Conv, DebugVar, Func, FuncDebug, FuncId, Inst, Program, Sig, Ty,
    sink_initializers,
};

fn sig(params: &[Ty]) -> Sig {
    Sig {
        params: params.to_vec(),
        returns: Vec::new(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// A program of `func` and the procedure it calls on failure, `FuncId(1)`.
fn run(func: Func) -> Func {
    let mut program = Program::default();
    let mut report = Builder::new("report".into(), sig(&[Ty::Ptr]));

    report.ret(Vec::new());

    let mut report = report.finish();

    report.cold = true;
    program.funcs.push(Some(func));
    program.funcs.push(Some(report));
    sink_initializers(&mut program);
    program.funcs.remove(0).unwrap()
}

/// The program has no procedure that runs on failure for `func` to call.
fn run_without_failure_code(func: Func) -> Func {
    let mut program = Program::default();

    program.funcs.push(Some(func));
    sink_initializers(&mut program);
    program.funcs.remove(0).unwrap()
}

fn stores(func: &Func, block: usize) -> usize {
    func.blocks[block]
        .insts
        .iter()
        .filter(|i| {
            matches!(
                i,
                Inst::Store { .. } | Inst::Copy { .. } | Inst::Zero { .. }
            )
        })
        .count()
}

/// `f(flag, p)`: `tmp = {p}` is read by a call on the `flag` side.
fn one_reader() -> (Builder, jaic::ir::SlotId, jaic::ir::BlockId) {
    let mut b = Builder::new("f".into(), sig(&[Ty::I8, Ty::Ptr]));
    let (flag, p) = (b.param(0), b.param(1));
    let slot = b.slot(8, 8);
    let tmp = b.slot_addr(slot);

    b.store(Ty::Ptr, tmp, p);

    let (then, join) = (b.new_block(), b.new_block());

    b.branch(flag, then, join);
    b.switch_to(then);
    b.call(Callee::Func(FuncId(1)), vec![tmp], &[]);
    b.jump(join);
    b.switch_to(join);
    (b, slot, then)
}

#[test]
fn a_value_stored_before_the_branch_is_stored_on_the_side_that_reads_it() {
    let (mut b, ..) = one_reader();

    b.ret(Vec::new());

    let func = run(b.finish());

    assert_eq!(stores(&func, 0), 0);
    assert_eq!(stores(&func, 1), 1);
}

#[test]
fn a_slot_the_other_side_reads_too_stays_where_it_is_filled() {
    let (mut b, slot, _) = one_reader();
    let tmp = b.slot_addr(slot);

    // Read after the join, as both sides reach it.
    b.call(Callee::Func(FuncId(1)), vec![tmp], &[]);
    b.ret(Vec::new());

    let func = run(b.finish());

    assert_eq!(stores(&func, 0), 1);
    assert_eq!(stores(&func, 1), 0);
}

#[test]
fn an_argument_list_moves_with_the_elements_it_points_at() {
    let mut b = Builder::new("f".into(), sig(&[Ty::I8, Ty::I64]));
    let (flag, n) = (b.param(0), b.param(1));
    let elements = b.slot(8, 8);
    let list = b.slot(16, 8);
    let elements_addr = b.slot_addr(elements);

    b.store(Ty::I64, elements_addr, n);

    let list_addr = b.slot_addr(list);
    let count = b.iconst(Ty::I64, 1);

    b.store(Ty::I64, list_addr, count);

    let pointer = b.ptr_offset(list_addr, 8);

    b.store(Ty::Ptr, pointer, elements_addr);

    let (then, join) = (b.new_block(), b.new_block());

    b.branch(flag, then, join);
    b.switch_to(then);
    b.call(Callee::Func(FuncId(1)), vec![list_addr], &[]);
    b.jump(join);
    b.switch_to(join);
    b.ret(Vec::new());

    let func = run(b.finish());

    assert_eq!(stores(&func, 0), 0, "{}", func.listing());
    assert_eq!(stores(&func, 1), 3, "{}", func.listing());
}

#[test]
fn a_variable_a_debugger_shows_stays_where_it_is_filled() {
    let (mut b, slot, _) = one_reader();

    b.ret(Vec::new());

    let mut func = b.finish();
    let addr = func
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .find_map(|i| match i {
            Inst::SlotAddr {
                dst,
                slot: s,
            } if s.0 == slot.0 => Some(*dst),
            _ => None,
        })
        .unwrap();

    func.debug = Some(Box::new(FuncDebug {
        result: None,
        vars: vec![DebugVar {
            name: "tmp".into(),
            ty: 0,
            addr,
            arg: 0,
            indirect: false,
            scope: 0,
            lends: false,
            file: 0,
            line: 1,
            col: 1,
        }],
        ..FuncDebug::default()
    }));

    let func = run(func);

    assert_eq!(stores(&func, 0), 1);
    assert_eq!(stores(&func, 1), 0);
}

#[test]
fn a_procedure_that_calls_no_failure_code_is_left_alone() {
    let (mut b, ..) = one_reader();

    b.ret(Vec::new());

    let func = run_without_failure_code(b.finish());

    assert_eq!(stores(&func, 0), 1);
    assert_eq!(stores(&func, 1), 0);
}
