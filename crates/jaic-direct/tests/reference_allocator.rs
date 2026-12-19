//! Ours: the reference allocator on hand-built functions, with a target that records the moves
//! it is asked for.
use jaic::ir::{BinOp, Builder, Conv, Sig, Ty};
use jaic_direct::func::analysis::Analysis;
use jaic_direct::func::cx::{Addr, FuncCx, Moves};
use jaic_direct::func::reference::Reference;
use jaic_direct::reg::{PReg, RegInfo};
use jaic_object::SymId;

const fn r(hw: u8) -> PReg {
    PReg::int(hw)
}

static REGS: RegInfo = RegInfo {
    allocatable: [&[r(0), r(1), r(2)], &[PReg::float(0)]],
    scratch: [r(11), PReg::float(15)],
    frame: r(5),
    stack: r(4),
};

#[derive(Debug, PartialEq)]
enum Move {
    Mov(PReg, PReg),
    Load(PReg, i32),
    Store(i32, PReg),
}

#[derive(Default)]
struct Recorder(Vec<Move>);

impl Moves for Recorder {
    fn mov(&mut self, _: Ty, dst: PReg, src: PReg) {
        self.0.push(Move::Mov(dst, src));
    }

    fn load_const(&mut self, _: Ty, _: PReg, _: u64) {
    }

    fn load_frame(&mut self, _: Ty, dst: PReg, disp: i32) {
        self.0.push(Move::Load(dst, disp));
    }

    fn store_frame(&mut self, _: Ty, disp: i32, src: PReg) {
        self.0.push(Move::Store(disp, src));
    }

    fn lea(&mut self, _: PReg, _: &Addr) {
    }
}

fn function() -> jaic::ir::Func {
    let sig = Sig {
        params: vec![Ty::I64, Ty::I64],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut b = Builder::new("f".into(), sig);
    let (x, y) = (b.param(0), b.param(1));
    let s = b.bin(BinOp::Add, Ty::I64, x, y);

    b.ret(vec![s]);
    b.finish()
}

fn cx<'f>(func: &'f jaic::ir::Func, analysis: &'f mut Analysis) -> FuncCx<'f, Reference> {
    analysis.run(func);
    FuncCx::new(func, analysis, &REGS, SymId(0), Vec::new())
}

#[test]
fn a_definition_reaches_its_home_at_end_inst_and_a_use_loads_it() {
    let func = function();
    let mut analysis = Analysis::default();
    let mut cx = cx(&func, &mut analysis);
    let mut m = Recorder::default();
    let (x, y, s) = (jaic::ir::Val(0), jaic::ir::Val(1), jaic::ir::Val(2));

    cx.def_in(&mut m, x, r(7));
    cx.def_in(&mut m, y, r(6));
    cx.end_inst(&mut m);

    let home_x = cx.home(x);
    let home_y = cx.home(y);

    assert_ne!(home_x, home_y);
    assert!(
        home_x < 0 && home_y < 0,
        "homes are below the frame pointer"
    );
    assert_eq!(m.0, [Move::Store(home_x, r(7)), Move::Store(home_y, r(6))]);

    m.0.clear();
    let a = cx.use_reg(&mut m, y);
    let d = cx.def_reuse(&mut m, s, x);

    assert_ne!(
        a, d,
        "operand and result never share a register inside one instruction"
    );
    assert_eq!(m.0[0], Move::Load(a, home_y));
    assert_eq!(m.0[1], Move::Load(PReg::int(1), home_x));
    assert_eq!(m.0[2], Move::Mov(d, PReg::int(1)));
}

#[test]
fn registers_are_free_again_after_end_inst() {
    let func = function();
    let mut analysis = Analysis::default();
    let mut cx = cx(&func, &mut analysis);
    let mut m = Recorder::default();
    let x = jaic::ir::Val(0);
    let first = cx.use_reg(&mut m, x);
    let second = cx.use_reg(&mut m, x);

    assert_ne!(
        first, second,
        "a register handed out stays taken until end_inst"
    );

    cx.end_inst(&mut m);

    assert_eq!(cx.use_reg(&mut m, x), first);
}

#[test]
fn use_reg_in_loads_exactly_there_and_nothing_is_lazy() {
    let func = function();
    let mut analysis = Analysis::default();
    let mut cx = cx(&func, &mut analysis);
    let mut m = Recorder::default();
    let y = jaic::ir::Val(1);

    cx.use_reg_in(&mut m, y, r(9));

    let home = cx.home(y);

    assert_eq!(m.0, [Move::Load(r(9), home)]);
    assert!(!cx.is_lazy(y));
}

#[test]
#[should_panic(expected = "needs more registers")]
fn running_out_of_registers_in_one_instruction_is_a_fault_not_a_wrong_answer() {
    let func = function();
    let mut analysis = Analysis::default();
    let mut cx = cx(&func, &mut analysis);
    let mut m = Recorder::default();

    for _ in 0..4 {
        cx.use_reg(&mut m, jaic::ir::Val(0));
    }
}

#[test]
fn the_analysis_counts_uses_and_finds_last_uses() {
    let func = function();
    let mut analysis = Analysis::default();

    analysis.run(&func);

    // Position 0 binds the parameters, 1 is the add, 2 the return.
    let (x, s) = (&analysis.info[0], &analysis.info[2]);

    assert_eq!((x.uses, x.last_use, x.crosses), (1, 1, false));
    assert_eq!((s.uses, s.last_use, s.crosses), (1, 2, false));
}
