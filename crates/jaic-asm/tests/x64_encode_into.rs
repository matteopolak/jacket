//! Encoding into a caller's buffer, with operands relative to the instruction pointer.
use jaic_asm::x64::table::{Address, Insn, Operand, encode_into, select, text};
use jaic_isa::x64::named;

/// Encodes `name` onto the end of `out`, and what the encoder says about it.
fn put(
    out: &mut Vec<u8>,
    name: &str,
    operands: &[Operand],
    size: u16,
    length: u16,
) -> (Option<usize>, usize) {
    let instruction = named(name).unwrap();
    let enc = select(instruction, operands, size, length, None, false)
        .unwrap_or_else(|| panic!("no encoding for {name} at {size}, {length}"));
    let insn = Insn {
        instruction,
        enc,
        operands,
        size,
        length,
        mask: None,
        broadcast: false,
        round: None,
    };
    let encoded = encode_into(&insn, out);

    assert_eq!(encoded.end, out.len(), "{}", text(&insn));
    (encoded.rip_disp32, encoded.end)
}

#[test]
fn says_where_the_relative_displacement_is() {
    let at = |disp| Operand::Mem(Address::relative(disp));
    let mut out = vec![0x90];

    // `mov rax, [rip + 0x1234]`, after the byte already there.
    assert_eq!(
        put(&mut out, "mov", &[Operand::Gpr(0), at(0x1234)], 8, 16),
        (Some(4), 8)
    );
    assert_eq!(out, [0x90, 0x48, 0x8b, 0x05, 0x34, 0x12, 0, 0]);

    // An immediate follows the displacement: the end is past it.
    out.clear();
    assert_eq!(
        put(&mut out, "cmp", &[at(0), Operand::Imm(5)], 4, 16),
        (Some(2), 7)
    );
    assert_eq!(out, [0x83, 0x3d, 0, 0, 0, 0, 5]);

    // `vmovdqu ymm1, [rip]`.
    out.clear();
    assert_eq!(
        put(&mut out, "vmovdqu", &[Operand::Vec(1), at(0)], 4, 32),
        (Some(5), 9)
    );
    assert_eq!(out, [0xc4, 0xe1, 0x7e, 0x6f, 0x0d, 0, 0, 0, 0]);
}

#[test]
fn has_no_displacement_to_report_without_one() {
    let mut out = Vec::new();

    assert_eq!(
        put(&mut out, "add", &[Operand::Gpr(0), Operand::Gpr(1)], 8, 16).0,
        None
    );
}
