//! `.eh_frame` for ELF: one CIE and one FDE per function from a [`FrameDesc`], written from the
//! DWARF 5 call-frame-information chapter and the System V `psABI` (x86-64 and `AArch64` supplements).
//!
//! Every framed function has the same prologue: the frame record is pushed (`push rbp` or
//! `stp x29, x30, [sp, #-16]!`), the frame pointer is set, the stack pointer is lowered, and the
//! callee-saved registers are stored. From the frame-pointer set on the canonical frame address is
//! `fp + 16`, so the saved registers are described at `CFA - 16 - offset`.
//!
//! Register numbers in [`FrameDesc::saved`] are hardware numbers: on x86-64 `rax` 0 to `r15` 15,
//! then `xmm0` to `xmm15` as 16 to 31; on arm64 `x0` to `x30` as 0 to 30 and `v0` to `v31` as 32
//! to 63. The writer maps them to DWARF numbers.
#![allow(
    clippy::disallowed_methods,
    reason = "these tables are bytes of an object file, little-endian by their formats, not program data"
)]
use crate::{
    FrameDesc, FrameRows, Machine, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind,
    SymId, UnwindWriter,
};

const DW_CFA_ADVANCE_LOC: u8 = 0x40;
const DW_CFA_OFFSET: u8 = 0x80;
const DW_CFA_ADVANCE_LOC1: u8 = 0x02;
const DW_CFA_ADVANCE_LOC2: u8 = 0x03;
const DW_CFA_ADVANCE_LOC4: u8 = 0x04;
const DW_CFA_OFFSET_EXTENDED: u8 = 0x05;
const DW_CFA_DEF_CFA: u8 = 0x0c;
const DW_CFA_DEF_CFA_REGISTER: u8 = 0x0d;
const DW_CFA_DEF_CFA_OFFSET: u8 = 0x0e;
const DW_CFA_REMEMBER_STATE: u8 = 0x0a;
const DW_CFA_RESTORE_STATE: u8 = 0x0b;
const DW_CFA_RESTORE: u8 = 0xc0;

/// `DW_EH_PE_pcrel | DW_EH_PE_sdata4`: how an FDE says where its function starts.
const FDE_POINTER_ENCODING: u8 = 0x1b;

/// DWARF register numbers of the frame record and the stack pointer.
struct Regs {
    sp: u64,
    fp: u64,
    ra: u64,
    /// Code alignment factor: the size of the smallest instruction.
    code_align: u64,
}

impl Regs {
    fn of(machine: Machine) -> Option<Self> {
        match machine {
            Machine::X64 => Some(Self {
                sp: 7,
                fp: 6,
                ra: 16,
                code_align: 1,
            }),
            Machine::A64 => Some(Self {
                sp: 31,
                fp: 29,
                ra: 30,
                code_align: 1 << 2,
            }),
            Machine::Wasm32 | Machine::Wasm64 => None,
        }
    }
}

/// The DWARF number of hardware register `hw`, `None` when the machine has no such register.
fn dwarf_reg(machine: Machine, hw: u8) -> Option<u64> {
    let hw = u64::from(hw);

    match machine {
        // DWARF orders rax, rdx, rcx, rbx, rsi, rdi, rbp, rsp; the hardware orders rax, rcx, rdx,
        // rbx, rsp, rbp, rsi, rdi.
        Machine::X64 => match hw {
            0 => Some(0),
            1 => Some(2),
            2 => Some(1),
            3 => Some(3),
            4 => Some(7),
            5 => Some(6),
            6 => Some(4),
            7 => Some(5),
            8..=15 => Some(hw),
            16..=31 => Some(hw + 1),
            _ => None,
        },
        Machine::A64 => match hw {
            0..=30 => Some(hw),
            32..=63 => Some(hw + 32),
            _ => None,
        },
        Machine::Wasm32 | Machine::Wasm64 => None,
    }
}

fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        if v == 0 {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);

        if done {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

/// `DW_CFA_offset`: register `reg` is saved at `CFA - 8 * factored`.
fn cfa_offset(out: &mut Vec<u8>, reg: u64, factored: u64) {
    if reg < 0x40 {
        out.push(DW_CFA_OFFSET | reg as u8);
    } else {
        out.push(DW_CFA_OFFSET_EXTENDED);
        uleb(out, reg);
    }

    uleb(out, factored);
}

/// `DW_CFA_restore`: register `reg` is as the CIE says again.
fn restore(out: &mut Vec<u8>, reg: u64) {
    if reg < 0x40 {
        out.push(DW_CFA_RESTORE | reg as u8);
    } else {
        out.push(0x06);
        uleb(out, reg);
    }
}

fn advance(out: &mut Vec<u8>, units: u64) {
    match units {
        0 => {}
        1..=0x3f => out.push(DW_CFA_ADVANCE_LOC | units as u8),
        0x40..=0xff => {
            out.push(DW_CFA_ADVANCE_LOC1);
            out.push(units as u8);
        }
        0x100..=0xffff => {
            out.push(DW_CFA_ADVANCE_LOC2);
            out.extend_from_slice(&(units as u16).to_le_bytes());
        }
        _ => {
            out.push(DW_CFA_ADVANCE_LOC4);
            out.extend_from_slice(&(units as u32).to_le_bytes());
        }
    }
}

/// Pads a CIE or FDE body to a multiple of eight bytes with `DW_CFA_nop`, counting the four-byte
/// length field.
fn pad(entry: &mut Vec<u8>) {
    while !entry.len().is_multiple_of(8) {
        entry.push(0);
    }
}

/// Writes `.eh_frame` for ELF objects.
pub struct EhFrameWriter {
    machine: Machine,
    /// The registers of `machine`, none for a machine ELF objects here do not have.
    regs: Option<Regs>,
    /// The CIE, then each function's FDE as [`UnwindWriter::function`] is told of it.
    bytes: Vec<u8>,
    /// (offset in `bytes` of the `pc_begin` field, function)
    fixups: Vec<(usize, SymId)>,
    /// The first frame `.eh_frame` cannot describe.
    error: Option<ObjectError>,
}

impl EhFrameWriter {
    /// A writer for `machine`; `finish` fails for a machine ELF objects here do not have.
    pub fn new(machine: Machine) -> Self {
        let regs = Regs::of(machine);
        let mut this = Self {
            machine,
            regs: None,
            bytes: Vec::new(),
            fixups: Vec::new(),
            error: None,
        };

        if let Some(regs) = &regs {
            this.bytes = this.cie(regs);
        }

        this.regs = regs;
        this
    }

    fn cie(&self, regs: &Regs) -> Vec<u8> {
        let mut cie = vec![0; 4];

        // CIE id 0, version 1, augmentation "zR".
        cie.extend_from_slice(&[0; 4]);
        cie.push(1);
        cie.extend_from_slice(b"zR\0");
        uleb(&mut cie, regs.code_align);
        sleb(&mut cie, -8);
        cie.push(regs.ra as u8);
        uleb(&mut cie, 1);
        cie.push(FDE_POINTER_ENCODING);
        cie.push(DW_CFA_DEF_CFA);
        uleb(&mut cie, regs.sp);

        if self.machine == Machine::X64 {
            // The call pushed the return address: CFA = rsp + 8, the return address at CFA - 8.
            uleb(&mut cie, 8);
            cfa_offset(&mut cie, regs.ra, 1);
        } else {
            uleb(&mut cie, 0);
        }

        pad(&mut cie);
        let len = (cie.len() - 4) as u32;

        cie[..4].copy_from_slice(&len.to_le_bytes());
        cie
    }

    /// Appends the call-frame instructions of one function to `ins`.
    fn program(
        machine: Machine,
        regs: &Regs,
        frame: &FrameDesc,
        ins: &mut Vec<u8>,
    ) -> Result<(), ObjectError> {
        if frame.frameless {
            return Ok(());
        }

        let (push, set_fp, end) = (
            u64::from(frame.after_push),
            u64::from(frame.after_set_fp),
            u64::from(frame.prologue_len),
        );

        if push == 0 || push > set_fp || set_fp > end {
            return Err(bad(format!(
                "the prologue offsets {push}, {set_fp}, {end} of a frame are not in order"
            )));
        }

        if [push, set_fp, end]
            .iter()
            .any(|at| !at.is_multiple_of(regs.code_align))
        {
            return Err(bad(format!(
                "the prologue offsets {push}, {set_fp}, {end} are not multiples of {}",
                regs.code_align
            )));
        }

        advance(ins, push / regs.code_align);
        ins.push(DW_CFA_DEF_CFA_OFFSET);
        uleb(ins, 16);
        cfa_offset(ins, regs.fp, 2);

        if machine == Machine::A64 {
            cfa_offset(ins, regs.ra, 1);
        }

        advance(ins, (set_fp - push) / regs.code_align);
        ins.push(DW_CFA_DEF_CFA_REGISTER);
        uleb(ins, regs.fp);

        let mut at = set_fp;

        if !frame.saved.is_empty() {
            advance(ins, (end - set_fp) / regs.code_align);
            at = end;
        }

        let mut saved = Vec::with_capacity(frame.saved.len());

        for &(hw, below) in &frame.saved {
            let reg = dwarf_reg(machine, hw)
                .ok_or_else(|| bad(format!("register number {hw} is not a register")))?;
            let from_cfa = 16 + u64::from(below);

            if !from_cfa.is_multiple_of(8) {
                return Err(bad(format!(
                    "the register {hw} is saved {below} bytes below the frame pointer, not a multiple of 8"
                )));
            }

            cfa_offset(ins, reg, from_cfa / 8);
            saved.push(reg);
        }

        // Each epilogue: once the frame record is restored the stack pointer says where the frame
        // is (the return address is at the stack pointer on x86-64, in the link register on
        // arm64), and the registers it held are the caller's again; after the return the rows are
        // those of the body.
        for e in &frame.epilogues {
            let (released, ret) = (u64::from(e.released), u64::from(e.end));

            if released < at || ret < released || !released.is_multiple_of(regs.code_align) {
                return Err(bad(format!(
                    "the epilogue offsets {released}, {ret} are out of order or not multiples of {}",
                    regs.code_align
                )));
            }

            advance(ins, (released - at) / regs.code_align);
            ins.push(DW_CFA_REMEMBER_STATE);
            ins.push(DW_CFA_DEF_CFA);
            uleb(ins, regs.sp);
            uleb(
                ins,
                if machine == Machine::X64 {
                    8
                } else {
                    0
                },
            );

            for reg in [Some(regs.fp), (machine == Machine::A64).then_some(regs.ra)]
                .into_iter()
                .flatten()
                .chain(saved.iter().copied())
            {
                restore(ins, reg);
            }

            advance(ins, (ret - released) / regs.code_align);
            ins.push(DW_CFA_RESTORE_STATE);
            at = ret;
        }

        Ok(())
    }
}

fn bad(what: String) -> ObjectError {
    ObjectError::Missing {
        what: format!("`.eh_frame` cannot describe this frame: {what}"),
    }
}

/// The FDE of `frame` on `machine` as if it began `.eh_frame` (its CIE pointer is the writer's to
/// set), or why `.eh_frame` cannot describe the frame; `None` for a machine without the table.
pub(crate) fn fde(machine: Machine, frame: &FrameDesc) -> Option<Result<Vec<u8>, ObjectError>> {
    let regs = Regs::of(machine)?;
    let mut bytes = Vec::with_capacity(64);

    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&frame.code_len.to_le_bytes());
    // No augmentation data in an FDE of this CIE.
    uleb(&mut bytes, 0);

    Some(
        EhFrameWriter::program(machine, &regs, frame, &mut bytes).map(|()| {
            pad(&mut bytes);
            let len = (bytes.len() - 4) as u32;

            bytes[..4].copy_from_slice(&len.to_le_bytes());
            bytes
        }),
    )
}

impl EhFrameWriter {
    /// Appends `fde` (see [`fde`]) for `func`, or keeps its error.
    fn add(&mut self, func: SymId, fde: Result<Vec<u8>, ObjectError>) {
        if self.error.is_some() {
            return;
        }

        match fde {
            Ok(fde) => {
                let start = self.bytes.len();

                self.bytes.extend_from_slice(&fde);
                // The CIE pointer counts back from this field to the start of the CIE (offset 0).
                self.bytes[start + 4..start + 8]
                    .copy_from_slice(&((start + 4) as u32).to_le_bytes());
                self.fixups.push((start + 8, func));
            }
            Err(error) => self.error = Some(error),
        }
    }
}

impl UnwindWriter for EhFrameWriter {
    fn function(&mut self, frame: &FrameDesc) {
        if self.error.is_some() {
            return;
        }

        if let Some(fde) = fde(self.machine, frame) {
            self.add(frame.func, fde);
        }
    }

    fn add_rows(&mut self, rows: FrameRows) {
        match rows.eh_frame {
            Some(fde) => self.add(rows.frame.func, fde),
            None => self.function(&rows.frame),
        }
    }

    fn finish(self: Box<Self>, object: &mut dyn ObjectSink<'_>) -> Result<(), ObjectError> {
        if self.regs.is_none() {
            return Err(ObjectError::Missing {
                what: format!("ELF objects for {:?} have no `.eh_frame`", self.machine),
            });
        }

        if let Some(error) = self.error {
            return Err(error);
        }

        let Self {
            bytes,
            fixups,
            ..
        } = *self;

        if fixups.is_empty() {
            return Ok(());
        }

        let section = object.section(SectionKind::EhFrame, 8);
        let base = object.append(section, &bytes, 8);

        for (at, func) in fixups {
            // A function this object defines is named by its section and offset, as compilers'
            // `.eh_frame` does: a PC-relative field against a global symbol, which a shared object
            // may export and another module may preempt, is one a linker refuses without PIC.
            let (target, addend) = match object.defined_at(func) {
                Some((text, offset)) => (RelocTarget::Section(text), offset as i64),
                None => (RelocTarget::Sym(func), 0),
            };

            object.reloc(section, base + at as u64, RelocKind::Rel32, target, addend);
        }

        Ok(())
    }
}
