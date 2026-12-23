//! What `select` must refuse: operands the bytes cannot hold.
use jaic_asm::x64::table::{Address, Insn, Operand, encode, select};
use jaic_isa::x64::{Enc, named};

fn memory(base: u8, index: Option<(u8, u8)>) -> Operand {
    Operand::Mem(Address {
        base: Some(base),
        index,
        disp: 0,
        rip: false,
    })
}

fn chosen(name: &str, operands: &[Operand], size: u16, length: u16) -> Option<&'static Enc> {
    let instruction = named(name).unwrap_or_else(|| panic!("no {name}"));
    select(instruction, operands, size, length, None, false)
}

fn refused(name: &str, operands: &[Operand], size: u16, length: u16) {
    assert!(
        chosen(name, operands, size, length).is_none(),
        "{name} {operands:?} at {length} bytes must be refused"
    );
}

#[test]
fn a_gather_index_above_15_needs_evex() {
    let ops = [Operand::Vec(1), memory(0, Some((17, 4))), Operand::Vec(2)];

    // The `VEX` form has no bit for it; with a mask vector there is no `EVEX` form.
    refused("vpgatherdd", &ops, 4, 16);
}

#[test]
fn rsp_is_not_an_index_and_scales_are_powers_of_two() {
    for index in [(4, 1), (2, 3), (2, 16), (2, 0)] {
        refused("mov", &[Operand::Gpr(0), memory(0, Some(index))], 8, 16);
    }
}

#[test]
fn registers_that_do_not_exist_are_refused() {
    refused("mov", &[Operand::Gpr(16), Operand::Gpr(0)], 8, 16);
    refused("mov", &[Operand::Gpr(0), memory(16, None)], 8, 16);
    refused("mov", &[Operand::Gpr(0), memory(0, Some((16, 1)))], 8, 16);
    refused(
        "kandw",
        &[Operand::Mask(8), Operand::Mask(1), Operand::Mask(1)],
        4,
        16,
    );
    refused("paddb", &[Operand::Vec(8), Operand::Vec(0)], 4, 8);
    refused(
        "vpaddb",
        &[Operand::Vec(32), Operand::Vec(0), Operand::Vec(0)],
        4,
        16,
    );
}

#[test]
fn k0_is_no_write_mask() {
    let instruction = named("vpaddd").unwrap();
    let ops = [Operand::Vec(1), Operand::Vec(2), Operand::Vec(3)];

    assert!(select(instruction, &ops, 4, 64, Some((1, false)), false).is_some());
    assert!(select(instruction, &ops, 4, 64, Some((0, false)), false).is_none());
    assert!(select(instruction, &ops, 4, 64, Some((8, false)), false).is_none());
}

#[test]
fn a_gather_index_above_15_is_encoded_under_evex() {
    let ops = [Operand::Vec(1), memory(0, Some((17, 4)))];
    let instruction = named("vpgatherdd").or_else(|| named("pgatherdd")).unwrap();
    let enc = select(instruction, &ops, 4, 16, Some((1, false)), false).expect("EVEX gather");
    let bytes = encode(&Insn {
        instruction,
        enc,
        operands: &ops,
        size: 4,
        length: 16,
        mask: Some((1, false)),
        broadcast: false,
        round: None,
    });

    assert_eq!(bytes[0], 0x62);
}

#[test]
fn a_mask_or_broadcast_the_instruction_has_no_bits_for_is_refused() {
    let gpr_or_memory = [Operand::Gpr(0), Operand::Gpr(1)];
    let instruction = named("add").unwrap();

    assert!(select(instruction, &gpr_or_memory, 4, 16, Some((1, false)), false).is_none());

    let store = [memory(0, None), Operand::Vec(1)];
    let instruction = named("vmovdqu32").unwrap();

    assert!(select(instruction, &store, 4, 64, Some((1, false)), false).is_some());
    assert!(select(instruction, &store, 4, 64, Some((1, true)), false).is_none());

    let bytes = [Operand::Vec(1), Operand::Vec(2), memory(0, None)];
    let instruction = named("vpaddb").unwrap();

    assert!(select(instruction, &bytes, 4, 64, None, true).is_none());
}
