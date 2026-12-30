//! Blocks built from variables and run.
#![allow(
    clippy::disallowed_methods,
    reason = "x86 registers are little-endian on every host"
)]
use jaic_isa::x64::block::{
    Bank, Block, Config, Error, ErrorKind, Line, MemoryRef, Source, Variable, build,
};
use jaic_isa::x64::{Fault, Memory, named};

struct NoMemory;

impl Memory for NoMemory {
    fn load(&mut self, address: u64, _: &mut [u8]) -> Result<(), Fault> {
        Err(Fault::Memory(address))
    }

    fn store(&mut self, address: u64, _: &[u8]) -> Result<(), Fault> {
        Err(Fault::Memory(address))
    }

    fn update(
        &mut self,
        address: u64,
        _: usize,
        _: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        Err(Fault::Memory(address))
    }
}

const SSE: Config = Config {
    vex: false,
    length: 16,
};

fn variable(bank: Bank, bytes: u16) -> Variable {
    Variable {
        bank,
        bytes,
        signed: false,
        natural: true,
        pin: None,
    }
}

fn gpr(bytes: u16) -> Variable {
    variable(Bank::Gpr, bytes)
}

fn line<'a>(written: &'a str, operands: &[Source]) -> Line<'a> {
    let (name, suffix) = written
        .split_once('.')
        .map_or((written, None), |(n, s)| (n, Some(s)));

    Line {
        instruction: named(name).unwrap_or_else(|| panic!("no `{name}`")),
        written: name,
        suffix,
        dynamic: None,
        operands: operands.to_vec(),
        mask: None,
        round: None,
    }
}

fn run(block: &Block, values: &[u64]) -> Vec<u64> {
    let mut storage: Vec<[u8; 64]> = values
        .iter()
        .map(|v| {
            let mut out = [0; 64];

            out[..8].copy_from_slice(&v.to_le_bytes());
            out
        })
        .collect();

    block
        .run(&mut storage, &mut NoMemory, &mut |_, _| Err(Fault::Host))
        .expect("the block runs");

    storage
        .iter()
        .map(|v| u64::from_le_bytes(*v.first_chunk().unwrap()))
        .collect()
}

use Source::{Imm, Var};

#[test]
fn multiplications_that_share_no_registers_get_them_in_turn() {
    // Two `mul`s with different variables both demand `rdx:rax`.
    let variables = [gpr(8), gpr(8), gpr(8), gpr(8), gpr(8), gpr(8)];
    let lines = [
        line("mul", &[Var(0), Var(1), Var(2)]),
        line("mul", &[Var(3), Var(4), Var(5)]),
        line("add", &[Var(1), Var(4)]),
    ];
    let block = build(SSE, &variables, &lines).expect("builds");
    let got = run(&block, &[0, 1 << 63, 4, 0, 7, 9]);

    assert_eq!(got, [2, 63, 4, 0, 63, 9]);
}

#[test]
fn a_shift_count_reaches_cl() {
    let variables = [gpr(8), gpr(8), gpr(4), gpr(4)];
    let lines = [
        line("shl", &[Var(0), Var(2)]),
        line("shr", &[Var(1), Var(3)]),
        line("shl", &[Var(2), Var(3)]),
    ];
    let block = build(SSE, &variables, &lines).expect("builds");

    assert_eq!(run(&block, &[1, 256, 4, 3]), [16, 32, 32, 3]);
}

#[test]
fn flags_do_not_come_from_before_the_block() {
    let variables = [gpr(8), gpr(8)];
    let error = build(SSE, &variables, &[line("adc", &[Var(0), Var(1)])]).unwrap_err();

    assert!(matches!(
        error,
        Error {
            line: 0,
            kind: ErrorKind::Flags,
            ..
        }
    ));
    assert!(
        build(
            SSE,
            &variables,
            &[line("clc", &[]), line("adc", &[Var(0), Var(1)])]
        )
        .is_ok()
    );
}

#[test]
fn a_narrow_variable_sets_the_size_and_keeps_its_bytes() {
    let variables = [gpr(2), gpr(8)];
    let block = build(SSE, &variables, &[line("add", &[Var(0), Var(1)])]).expect("builds");

    assert_eq!(run(&block, &[0xffff, 2]), [1, 2]);
}

#[test]
fn memory_names_variables_as_registers() {
    let variables = [gpr(8), gpr(8), gpr(8)];
    let memory = MemoryRef {
        base: Some(1),
        index: Some((2, 8)),
        disp: -4,
        broadcast: false,
    };
    let block = build(
        SSE,
        &variables,
        &[line("lea", &[Var(0), Source::Mem(memory)])],
    )
    .expect("builds");

    assert_eq!(run(&block, &[0, 100, 3]), [120, 100, 3]);
    assert!(!block.memory);
}

#[test]
fn an_immediate_that_does_not_fit_is_refused() {
    let variables = [gpr(8)];
    let error = build(SSE, &variables, &[line("add", &[Var(0), Imm(1 << 40)])]).unwrap_err();

    assert_eq!(error.kind, ErrorKind::Immediate);
}

#[test]
fn an_instruction_without_its_operands_is_refused() {
    for name in ["xorpd", "paddd", "vaddps"] {
        let refused = build(SSE, &[], &[line(name, &[])]);

        assert!(
            matches!(
                refused,
                Err(Error {
                    kind: ErrorKind::Count,
                    ..
                })
            ),
            "{name}: {refused:?}"
        );
    }
}
