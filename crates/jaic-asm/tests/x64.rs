//! Ours: replays the `llvm-mc` fixtures (`tests/fixtures/x64.txt`, written by
//! `tools/generators/asm_fixtures.py`) through the x86-64 encoder and the assembly printer, and
//! checks the contracts the fixtures cannot: frame patching, label ranges, relocation addends.
mod x64_ops;

use std::collections::BTreeMap;
use std::fmt::Write;

use jaic_asm::x64::{Alu, Asm, Cond, Emit, Gpr, Mem, Size, Text};
use jaic_asm::{AsmError, Code, FixupKind, Product};
use jaic_object::{RelocKind, SymId};
use x64_ops::{emit_methods, run, split};

const FIXTURE: &str = include_str!("fixtures/x64.txt");

/// One row: the call, the expected hex, the assembly text and the relocations.
struct Row<'a> {
    call: &'a str,
    hex: &'a str,
    asm: &'a str,
    relocs: &'a str,
}

fn rows() -> Vec<Row<'static>> {
    FIXTURE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|line| {
            let (call, rest) = line.split_once(" = ").expect("call = ...");
            let padded = format!("{rest} ");
            let mut parts = padded.splitn(3, " | ");
            let hex = parts.next().unwrap();
            let asm = parts.next().expect("asm column");
            let relocs = parts.next().expect("relocs column").trim();

            Row {
                call,
                hex: leak(hex),
                asm: leak(asm),
                relocs: leak(relocs),
            }
        })
        .collect()
}

fn leak(s: &str) -> &'static str {
    // Rows live for the whole test run; a few hundred kilobytes.
    Box::leak(s.to_string().into_boxed_str())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn names(s: SymId, out: &mut String) {
    let _ = write!(out, "sym{}", s.0);
}

#[test]
fn every_fixture_row_encodes_to_the_bytes_llvm_mc_made() {
    let mut bad = Vec::new();

    for row in rows() {
        let mut a = Asm::new();

        run(&mut a, row.call);

        let Product::Bytes {
            bytes,
            relocs,
        } = a.product()
        else {
            unreachable!()
        };
        let ours = relocs
            .iter()
            .map(|r| format!("{}:{:?}:sym{}:{}", r.at, r.kind, r.sym.0, r.addend))
            .collect::<Vec<_>>()
            .join(",");

        if hex(bytes) != row.hex || ours != row.relocs {
            bad.push(format!(
                "{}: want {} [{}], got {} [{}]",
                row.call,
                row.hex,
                row.relocs,
                hex(bytes),
                ours
            ));
        }
    }

    assert!(
        bad.is_empty(),
        "{} rows differ:\n{}",
        bad.len(),
        bad[..bad.len().min(30)].join("\n")
    );
}

#[test]
fn every_fixture_row_prints_the_text_llvm_mc_assembled() {
    let mut bad = Vec::new();

    for row in rows() {
        let mut t = Text::new(&names, 0);

        run(&mut t, row.call);

        let Product::Text(text) = t.product() else {
            unreachable!()
        };
        let ours = text
            .lines()
            .map(|l| l.trim_start_matches('\t'))
            .collect::<Vec<_>>()
            .join("\\n");

        if ours != row.asm {
            bad.push(format!("{}: want {:?}, got {:?}", row.call, row.asm, ours));
        }
    }

    assert!(
        bad.is_empty(),
        "{} rows differ:\n{}",
        bad.len(),
        bad[..bad.len().min(30)].join("\n")
    );
}

/// Methods whose operands allow fewer than twenty distinct cases.
const FEW: &[(&str, usize)] = &[
    // Bytes the caller encoded: there is nothing for the assembler to agree with.
    ("verbatim", 0),
    ("ret", 1),
    ("ud2", 1),
    ("int3", 1),
    ("pause", 1),
    ("cpuid", 1),
    ("xgetbv", 1),
    ("rdtsc", 1),
    ("rdtscp", 1),
    ("syscall", 1),
    ("rep_movsb", 1),
    ("rep_stosb", 1),
    ("sign_extend_acc", 4),
    ("fence", 3),
    ("jmp_r", 16),
    ("call_r", 16),
    ("push", 16),
    ("pop", 16),
];

#[test]
fn every_method_has_at_least_twenty_rows() {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();

    for row in rows() {
        *counts.entry(split(row.call).0.to_string()).or_default() += 1;
    }

    let mut problems = Vec::new();

    for m in emit_methods() {
        let found = counts.remove(&m).unwrap_or(0);
        let want = FEW.iter().find(|(n, _)| *n == m).map_or(20, |(_, n)| *n);

        if found < want {
            problems.push(format!("{m}: {found} rows, want {want}"));
        }
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        counts.is_empty(),
        "rows for methods the trait does not have: {counts:?}"
    );
}

#[test]
fn asm_is_an_emit() {
    fn takes<E: Emit + Code>() {
    }

    takes::<Asm>();
}

#[test]
fn the_prologue_is_eleven_bytes_and_the_frame_is_patched() {
    let mut a = Asm::new();

    a.push(Gpr::RBP);
    a.mov_rr(Size::B8, Gpr::RBP, Gpr::RSP);

    let token = a.sub_rsp_patchable();

    assert_eq!(a.pos(), 11);
    a.patch_frame(token, 48);

    let Product::Bytes {
        bytes, ..
    } = a.product()
    else {
        unreachable!()
    };

    assert_eq!(
        bytes,
        [0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec, 48, 0, 0, 0]
    );
}

#[test]
fn a_small_frame_still_uses_the_four_byte_immediate() {
    for size in [0, 8, 127, 128] {
        let mut a = Asm::new();
        let token = a.sub_rsp_patchable();

        a.patch_frame(token, size);
        assert_eq!(a.pos(), 7, "frame {size}");
        assert_eq!(a.buf.read_u32(token), size);
    }
}

#[test]
fn jumps_are_resolved_with_the_long_form() {
    let mut a = Asm::new();
    let end = a.label();
    let top = a.label();

    a.bind(top);
    a.jcc(Cond::Ne, end);
    a.jmp(top);
    a.bind(end);
    a.ret();
    a.resolve().unwrap();

    let Product::Bytes {
        bytes, ..
    } = a.product()
    else {
        unreachable!()
    };

    assert_eq!(
        bytes,
        [0x0f, 0x85, 5, 0, 0, 0, 0xe9, 0xf5, 0xff, 0xff, 0xff, 0xc3]
    );
}

#[test]
fn an_unbound_label_is_reported_and_clear_starts_over() {
    let mut a = Asm::new();
    let l = a.label();

    a.jmp(l);
    assert_eq!(a.resolve(), Err(AsmError::Unbound(l)));
    a.clear();
    assert_eq!(a.pos(), 0);
    a.ret();

    let Product::Bytes {
        bytes,
        relocs,
    } = a.product()
    else {
        unreachable!()
    };

    assert_eq!(bytes, [0xc3]);
    assert!(relocs.is_empty());
}

#[test]
fn relocation_addends_follow_the_end_of_the_instruction() {
    let mut a = Asm::new();

    a.call_sym(SymId(1), RelocKind::X64Plt32);
    a.alu_mi(Alu::Cmp, Size::B4, &Mem::rip(SymId(2), 0), 7);
    a.mov_got(Gpr::RAX, SymId(3));
    a.lea_sym(Gpr::RDX, SymId(4), 16);

    let Product::Bytes {
        relocs, ..
    } = a.product()
    else {
        unreachable!()
    };
    let got: Vec<_> = relocs
        .iter()
        .map(|r| (r.at, r.kind, r.sym.0, r.addend))
        .collect();

    assert_eq!(
        got,
        [
            (1, RelocKind::X64Plt32, 1, -4),
            (7, RelocKind::X64Pc32, 2, -5),
            (15, RelocKind::X64GotPcRel, 3, -4),
            (22, RelocKind::X64Pc32, 4, 12),
        ]
    );
    // `FixupKind` is the label side; make sure the import is the public one.
    let _ = FixupKind::Rel32;
}

#[test]
fn registers_that_need_a_sib_or_a_displacement_get_one() {
    let mut a = Asm::new();

    a.mov_rm(Size::B8, Gpr::RAX, &Mem::base(Gpr::RSP, 0));
    a.mov_rm(Size::B8, Gpr::RAX, &Mem::base(Gpr::R12, 0));
    a.mov_rm(Size::B8, Gpr::RAX, &Mem::base(Gpr::RBP, 0));
    a.mov_rm(Size::B8, Gpr::RAX, &Mem::base(Gpr::R13, 0));
    a.mov_rr(Size::B1, Gpr::RSI, Gpr::RDI);

    let Product::Bytes {
        bytes, ..
    } = a.product()
    else {
        unreachable!()
    };

    assert_eq!(
        hex(bytes),
        "488b0424498b0424488b4500498b4500".to_string() + "4088fe"
    );
}
