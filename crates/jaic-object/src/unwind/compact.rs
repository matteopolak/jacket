//! Mach-O `__compact_unwind` entries, written from the encoding as documented in LLVM's public
//! compact-unwind header. Every framed function uses the frame-pointer mode on both ISAs; a
//! frameless helper uses the frameless mode with no stack and no saved register.
//!
//! An entry is 32 bytes: the function address (a relocation), its length, the encoding, the
//! personality and the language-specific data (both zero here). The linker folds the entries into
//! `__unwind_info`.
//!
//! Frame mode describes saved registers by position, not by offset: they must fill the slots just
//! below the frame record, from `fp - 8` downward, in the order the format lists them. A frame
//! whose saves do not have that shape has no compact encoding, and `finish` says so.
//! Register numbers in [`FrameDesc::saved`] are hardware numbers: x86-64 `rbx` 3 and `r12` to `r15`
//! as 12 to 15; arm64 `x19` to `x28` as 19 to 28 and `d8` to `d15` as 40 to 47.
#![allow(
    clippy::disallowed_methods,
    reason = "these tables are bytes of an object file, little-endian by their formats, not program data"
)]
use crate::{
    FrameDesc, Machine, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, UnwindWriter,
};

const X64_RBP_FRAME: u32 = 0x0100_0000;
const X64_FRAMELESS_IMMD: u32 = 0x0200_0000;
const A64_FRAMELESS: u32 = 0x0200_0000;
const A64_FRAME: u32 = 0x0400_0000;

/// The x86-64 frame-mode encoding for registers saved in `saved`.
fn x64_frame(saved: &[(u8, u32)]) -> Result<u32, String> {
    // The register slots, lowest address first.
    let mut slots: Vec<(u8, u32)> = saved.to_vec();

    slots.sort_by_key(|&(_, below)| std::cmp::Reverse(below));

    if slots.len() > 5 {
        return Err(format!(
            "{} saved registers, the frame mode takes 5",
            slots.len()
        ));
    }

    let count = slots.len() as u32;
    let mut regs = 0;

    for (i, &(hw, below)) in slots.iter().enumerate() {
        let want = 8 * (count - i as u32);

        if below != want {
            return Err(format!(
                "the register {hw} is {below} bytes below the frame pointer, the frame mode needs {want}"
            ));
        }

        let code = match hw {
            3 => 1,
            12..=15 => u32::from(hw) - 10,
            _ => {
                return Err(format!(
                    "the register {hw} is not one of rbx and r12 to r15, which the frame mode can restore"
                ));
            }
        };

        regs |= code << (3 * i);
    }

    Ok(X64_RBP_FRAME | count << 16 | regs)
}

/// The arm64 frame-mode encoding for registers saved in `saved`.
fn a64_frame(saved: &[(u8, u32)]) -> Result<u32, String> {
    // The pair flags in the order their slots follow the frame record, downward.
    const PAIRS: [(u8, u32); 9] = [
        (19, 0x1),
        (21, 0x2),
        (23, 0x4),
        (25, 0x8),
        (27, 0x10),
        (40, 0x100),
        (42, 0x200),
        (44, 0x400),
        (46, 0x800),
    ];

    let mut flags = 0;
    let mut slot = 0;
    let mut used = 0;

    for (first, flag) in PAIRS {
        let has = |hw: u8| saved.iter().any(|&(r, _)| r == hw);

        if !has(first) && !has(first + 1) {
            continue;
        }

        // A pair is both registers, in the next two slots below the previous pair.
        for (i, hw) in [first, first + 1].into_iter().enumerate() {
            let want = 8 * (slot + i as u32 + 1);

            if !saved.iter().any(|&(r, below)| r == hw && below == want) {
                return Err(format!(
                    "the register {hw} is not {want} bytes below the frame pointer, where the frame mode keeps it"
                ));
            }
        }

        slot += 2;
        used += 2;
        flags |= flag;
    }

    if used != saved.len() {
        return Err("a saved register is not one of x19 to x28 and d8 to d15 in pairs".into());
    }

    Ok(A64_FRAME | flags)
}

/// Writes `__compact_unwind` for Mach-O objects.
pub struct CompactWriter {
    machine: Machine,
    frames: Vec<FrameDesc>,
}

impl CompactWriter {
    /// A writer for `machine`.
    pub fn new(machine: Machine) -> Self {
        Self {
            machine,
            frames: Vec::new(),
        }
    }

    fn encoding(&self, frame: &FrameDesc) -> Result<u32, String> {
        match (self.machine, frame.frameless) {
            (Machine::X64, true) => Ok(X64_FRAMELESS_IMMD),
            (Machine::A64, true) => Ok(A64_FRAMELESS),
            (Machine::X64, false) => x64_frame(&frame.saved),
            (Machine::A64, false) => a64_frame(&frame.saved),
            (m, _) => Err(format!("{m:?} has no compact unwind")),
        }
    }
}

impl UnwindWriter for CompactWriter {
    fn function(&mut self, frame: &FrameDesc) {
        self.frames.push(frame.clone());
    }

    fn finish(self: Box<Self>, object: &mut dyn ObjectSink<'_>) -> Result<(), ObjectError> {
        if self.frames.is_empty() {
            return Ok(());
        }

        let section = object.section(SectionKind::CompactUnwind, 8);

        for frame in &self.frames {
            let encoding = self.encoding(frame).map_err(|what| ObjectError::Missing {
                what: format!("compact unwind cannot describe this frame: {what}"),
            })?;
            let mut entry = [0u8; 32];

            entry[8..12].copy_from_slice(&frame.code_len.to_le_bytes());
            entry[12..16].copy_from_slice(&encoding.to_le_bytes());
            let at = object.append(section, &entry, 8);

            object.reloc(
                section,
                at,
                RelocKind::Abs64,
                RelocTarget::Sym(frame.func),
                0,
            );
        }

        Ok(())
    }
}
