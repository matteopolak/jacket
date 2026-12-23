//! The plan of an `#asm ARM64` block: registers, encodings and what it reads and writes.
use jaic_asm::a64::block::{Block, Line, build};
use jaic_isa::x64::block::{Bank, ErrorKind, Source, Variable};

fn gpr() -> Variable {
    Variable {
        bank: Bank::Gpr,
        bytes: 8,
        signed: false,
        natural: false,
        pin: None,
    }
}

fn vector() -> Variable {
    Variable {
        bank: Bank::Vec,
        bytes: 16,
        ..gpr()
    }
}

fn line<'a>(name: &'a str, suffix: Option<&'a str>, operands: &'a [Source]) -> Line<'a> {
    Line {
        name,
        suffix,
        operands,
        condition: None,
        shift: None,
    }
}

fn words(block: &Block) -> Vec<u32> {
    block.body.iter().map(|op| op.word).collect()
}

/// Aliases of the shifted-register forms, whose shift is not written: the words are the ones
/// an assembler gives for `x0` and `x1`.
#[test]
fn an_alias_of_a_shifted_form() {
    let ops = [Source::Var(0), Source::Var(1)];

    for (name, word) in [
        ("cmp", 0xeb01_001f),
        ("neg", 0xcb01_03e0),
        ("tst", 0xea01_001f),
        ("mov", 0xaa01_03e0),
        ("mvn", 0xaa21_03e0),
    ] {
        let block = build(&[gpr(), gpr()], &[line(name, None, &ops)]).unwrap();

        assert_eq!(words(&block), [word], "{name}");
    }
}

/// The registers of a table follow each other whatever order the variables came in.
#[test]
fn a_table_takes_registers_in_order() {
    let variables = [vector(), vector(), vector(), vector()];
    let ops = [
        Source::Var(0),
        Source::Var(2),
        Source::Var(1),
        Source::Var(3),
    ];
    let block = build(&variables, &[line("tbl", Some("16b"), &ops)]).unwrap();
    let registers: Vec<u8> = block.slots.iter().map(|s| s.register).collect();

    assert_eq!(registers[1], registers[2] + 1);
}

#[test]
fn what_is_read_and_written() {
    let variables = [gpr(), gpr(), gpr()];
    let add = [Source::Var(0), Source::Var(1), Source::Var(2)];
    let block = build(&variables, &[line("add", None, &add)]).unwrap();
    let use_of: Vec<(bool, bool)> = block.slots.iter().map(|s| (s.live_in, s.written)).collect();

    assert_eq!(use_of, [(false, true), (true, false), (true, false)]);
    let missing = build(&variables, &[line("adc", None, &add)]).unwrap_err();

    assert_eq!(missing.kind, ErrorKind::Flags);
}
