//! Ours: the `.eh_frame` writer's output for ELF on both ISAs, read back by `gimli` (every CIE
//! field, every FDE and every row of its table, on the object with its relocations applied) and
//! by `llvm-readobj --unwind` (the call-frame programs as text).
mod unwind_support;

use std::collections::BTreeMap;

use gimli::{
    BaseAddresses, CfaRule, EhFrame, LittleEndian, RegisterRule, UnwindContext, UnwindSection,
};
use jaic_object::{Format, FrameDesc, Machine};
use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
use unwind_support::{SIZES, assemble, build, dir, framed, frameless, llvm, spec};

/// One row of an unwind table: where it starts, the CFA rule and the saved registers as
/// (DWARF number, offset from the CFA).
type Row = (u64, String, BTreeMap<u16, i64>);

fn triple(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "x86_64-linux-gnu",
        _ => "aarch64-linux-gnu",
    }
}

/// The frames the tests use: each size without saves, with saves, and a leaf.
fn frames(machine: Machine, saved: &[(u8, u32)]) -> Vec<FrameDesc> {
    let mut frames = Vec::new();

    for size in SIZES {
        frames.push(framed(machine, size, &[]));

        if size >= 16 {
            frames.push(framed(machine, size, saved));
        }
    }

    frames.push(frameless());
    frames
}

/// The `.eh_frame` bytes of the assembled object with the relocations of the section applied,
/// the way a linker places the code at address 0 and the section at 0.
fn linked_eh_frame(object: &[u8]) -> Vec<u8> {
    let file = object::File::parse(object).unwrap();
    let section = file.section_by_name(".eh_frame").unwrap();
    let mut bytes = section.data().unwrap().to_vec();

    for (offset, reloc) in section.relocations() {
        let RelocationTarget::Symbol(index) = reloc.target() else {
            panic!("a relocation against something but a symbol");
        };
        let target = file.symbol_by_index(index).unwrap().address() as i64;
        let value = (target + reloc.addend() - offset as i64) as i32;

        assert_eq!(reloc.size(), 32, "{reloc:?}");
        bytes[offset as usize..offset as usize + 4].copy_from_slice(&value.to_le_bytes());
    }

    bytes
}

/// What the format and the prologue say the rows of a frame are.
fn expected_rows(machine: Machine, frame: &FrameDesc, saved: &[(u16, u32)], base: u64) -> Vec<Row> {
    if frame.frameless {
        return vec![(
            base,
            cfa(machine_sp(machine), initial_offset(machine)),
            initial_regs(machine),
        )];
    }

    let (sp, fp, ra) = match machine {
        Machine::X64 => (7, 6, 16),
        _ => (31, 29, 30),
    };
    let mut rows = vec![(
        base,
        cfa(sp, initial_offset(machine)),
        initial_regs(machine),
    )];
    let mut regs = BTreeMap::from([(fp, -16), (ra, -8)]);

    rows.push((
        base + u64::from(frame.after_push),
        cfa(sp, 16),
        regs.clone(),
    ));
    rows.push((
        base + u64::from(frame.after_set_fp),
        cfa(fp, 16),
        regs.clone(),
    ));

    if !saved.is_empty() {
        for &(reg, below) in saved {
            regs.insert(reg, -16 - i64::from(below));
        }

        rows.push((base + u64::from(frame.prologue_len), cfa(fp, 16), regs));
    }

    rows
}

fn machine_sp(machine: Machine) -> u16 {
    if machine == Machine::X64 {
        7
    } else {
        31
    }
}

fn initial_offset(machine: Machine) -> i64 {
    if machine == Machine::X64 {
        8
    } else {
        0
    }
}

fn initial_regs(machine: Machine) -> BTreeMap<u16, i64> {
    if machine == Machine::X64 {
        BTreeMap::from([(16, -8)])
    } else {
        BTreeMap::new()
    }
}

fn cfa(reg: u16, offset: i64) -> String {
    format!("r{reg}{offset:+}")
}

/// Every FDE of `bytes`: (function address, length, rows), after checking the CIE.
fn read_fdes(machine: Machine, bytes: &[u8]) -> Vec<(u64, u64, Vec<Row>)> {
    let eh = EhFrame::new(bytes, LittleEndian);
    let bases = BaseAddresses::default().set_eh_frame(0);
    let mut entries = eh.entries(&bases);
    let mut ctx = UnwindContext::new();
    let mut out = Vec::new();
    let mut cies = 0;

    while let Some(entry) = entries.next().unwrap() {
        match entry {
            gimli::CieOrFde::Cie(cie) => {
                cies += 1;
                assert_eq!(cie.version(), 1);
                assert_eq!(cie.augmentation().map(|_| ()), Some(()));
                assert_eq!(
                    cie.code_alignment_factor(),
                    if machine == Machine::X64 {
                        1
                    } else {
                        4
                    }
                );
                assert_eq!(cie.data_alignment_factor(), -8);
                assert_eq!(
                    cie.return_address_register().0,
                    if machine == Machine::X64 {
                        16
                    } else {
                        30
                    }
                );
            }
            gimli::CieOrFde::Fde(partial) => {
                let fde = partial
                    .parse(|_, bases, offset| eh.cie_from_offset(bases, offset))
                    .unwrap();
                let mut table = fde.rows(&eh, &bases, &mut ctx).unwrap();
                let mut rows = Vec::new();

                while let Some(row) = table.next_row().unwrap() {
                    let CfaRule::RegisterAndOffset {
                        register,
                        offset,
                    } = row.cfa()
                    else {
                        panic!("an expression CFA");
                    };
                    let mut regs = BTreeMap::new();

                    for (reg, rule) in row.registers() {
                        let RegisterRule::Offset(at) = rule else {
                            panic!("{reg:?} has the rule {rule:?}");
                        };

                        regs.insert(reg.0, *at);
                    }

                    rows.push((row.start_address(), cfa(register.0, *offset), regs));
                }

                out.push((fde.initial_address(), fde.len(), rows));
            }
        }
    }

    assert_eq!(cies, 1, "one CIE per object");
    out
}

fn check(machine: Machine, saved: &[(u8, u32)], dwarf_saved: &[(u16, u32)]) {
    let frames = frames(machine, saved);
    let text = build(&spec(Format::Elf, machine), &frames).unwrap();
    let dir = dir("eh");
    let object = std::fs::read(assemble(&dir, triple(machine), &text)).unwrap();
    let fdes = read_fdes(machine, &linked_eh_frame(&object));

    assert_eq!(fdes.len(), frames.len());

    for (i, ((address, len, rows), frame)) in fdes.iter().zip(&frames).enumerate() {
        let base = i as u64 * 64;
        let with_saves = if frame.saved.is_empty() {
            &[][..]
        } else {
            dwarf_saved
        };

        assert_eq!(*address, base, "function {i}");
        assert_eq!(*len, u64::from(frame.code_len));
        assert_eq!(
            rows,
            &expected_rows(machine, frame, with_saves, base),
            "frame {frame:?}"
        );
    }
}

#[test]
fn x64_fdes_read_back_with_every_row() {
    // rbx (DWARF 3) 16 below the frame pointer, r12 (DWARF 12) 8 below.
    check(Machine::X64, &[(3, 16), (12, 8)], &[(3, 16), (12, 8)]);
}

#[test]
fn x64_registers_are_numbered_the_dwarf_way() {
    // The hardware orders rcx, rdx and rsi, rdi differently from DWARF.
    check(Machine::X64, &[(6, 16), (7, 8)], &[(4, 16), (5, 8)]);
    check(Machine::X64, &[(1, 16), (2, 8)], &[(2, 16), (1, 8)]);
}

#[test]
fn a64_fdes_read_back_with_every_row() {
    check(Machine::A64, &[(19, 16), (20, 8)], &[(19, 16), (20, 8)]);
}

#[test]
fn a64_vector_registers_are_numbered_the_dwarf_way() {
    // d8 is hardware 40 and DWARF 72.
    check(Machine::A64, &[(40, 16), (41, 8)], &[(72, 16), (73, 8)]);
}

/// The `DW_CFA_` lines and the address range of each FDE in `llvm-readobj --unwind` text.
fn programs(text: &str) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();

    for line in text.lines().map(str::trim) {
        if line.contains("] CIE ") || line.contains("] FDE ") {
            out.push(Vec::new());
        } else if !line.starts_with("DW_CFA_nop")
            && (line.starts_with("DW_CFA_") || line.starts_with("address_range:"))
        {
            let line = line.split(" (end").next().unwrap().to_string();

            out.last_mut().unwrap().push(line);
        }
    }

    out
}

fn readobj(machine: Machine, frames: &[FrameDesc]) -> Vec<Vec<String>> {
    let text = build(&spec(Format::Elf, machine), frames).unwrap();
    let dir = dir("eh-readobj");
    let object = assemble(&dir, triple(machine), &text);

    programs(&llvm("llvm-readobj", &["--unwind"], &object))
}

#[test]
fn x64_programs_as_llvm_prints_them() {
    let strs = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    let head = [
        "DW_CFA_advance_loc: 1 to 0x1",
        "DW_CFA_def_cfa_offset: +16",
        "DW_CFA_offset: reg6 -16",
        "DW_CFA_advance_loc: 3 to 0x4",
        "DW_CFA_def_cfa_register: reg6",
    ];
    let frames = [
        framed(Machine::X64, 4096, &[(3, 16), (12, 8)]),
        framed(Machine::X64, 0, &[]),
        frameless(),
    ];
    let mut with_saves = strs(&["address_range: 0x40"]);

    with_saves.extend(strs(&head));
    with_saves.extend(strs(&[
        "DW_CFA_advance_loc: 7 to 0xb",
        "DW_CFA_offset: reg3 -32",
        "DW_CFA_offset: reg12 -24",
    ]));
    // The second function starts at 0x40.
    let plain = strs(&[
        "address_range: 0x40",
        "DW_CFA_advance_loc: 1 to 0x41",
        "DW_CFA_def_cfa_offset: +16",
        "DW_CFA_offset: reg6 -16",
        "DW_CFA_advance_loc: 3 to 0x44",
        "DW_CFA_def_cfa_register: reg6",
    ]);

    assert_eq!(
        readobj(Machine::X64, &frames),
        [
            strs(&["DW_CFA_def_cfa: reg7 +8", "DW_CFA_offset: reg16 -8"]),
            with_saves,
            plain,
            strs(&["address_range: 0x10"]),
        ]
    );
}

#[test]
fn a64_programs_as_llvm_prints_them() {
    let strs = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    let frames = [
        framed(Machine::A64, 4096, &[(19, 16), (20, 8)]),
        frameless(),
    ];
    let with_saves = strs(&[
        "address_range: 0x40",
        "DW_CFA_advance_loc: 4 to 0x4",
        "DW_CFA_def_cfa_offset: +16",
        "DW_CFA_offset: reg29 -16",
        "DW_CFA_offset: reg30 -8",
        "DW_CFA_advance_loc: 4 to 0x8",
        "DW_CFA_def_cfa_register: reg29",
        "DW_CFA_advance_loc: 8 to 0x10",
        "DW_CFA_offset: reg19 -32",
        "DW_CFA_offset: reg20 -24",
    ]);

    assert_eq!(
        readobj(Machine::A64, &frames),
        [
            strs(&["DW_CFA_def_cfa: reg31 +0"]),
            with_saves,
            strs(&["address_range: 0x10"]),
        ]
    );
}
