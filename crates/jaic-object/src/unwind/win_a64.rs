//! arm64 Windows `.pdata` and `.xdata`, written from Microsoft's arm64 exception-handling
//! documentation.
//!
//! A function whose frame is only the frame record (or no frame at all) gets the packed form: one
//! eight-byte `.pdata` record and no `.xdata`. Any other frame gets an unpacked record in `.pdata`
//! that points at `.xdata`: the header word and the unwind codes of the prologue
//! (`alloc_s`/`alloc_m`/`alloc_l`, `set_fp`, `save_fplr_x`, `save_reg`, `save_regp`, `save_freg`,
//! `save_fregp`, `end`).
//!
//! The documentation's packed form puts the frame record at the bottom of the frame, below the
//! locals; this backend's prologue puts it at the top, so the packed form fits only a frame of
//! 16 bytes.
//!
//! Each epilogue (`mov sp, x29; ldp x29, x30, [sp], #16; ret`) is an epilogue scope of the
//! unpacked record: its start and the index of the unwind codes that undo it, which are the last
//! three of the prologue's (`set_fp`, `save_fplr_x`, `end`). The packed form is used only when
//! the single epilogue ends the function, since that is where the unwinder looks for it. A frame
//! that saves registers has no epilogue codes yet and is refused. Register numbers in
//! [`FrameDesc::saved`] are `x19` to `x28` as 19 to 28 and `d8` to `d15` as 40 to 47 (`v0` is 32).
//! A saved register is described relative to the stack pointer, which a code reaches only up to
//! 504 bytes; when a frame is larger, the allocation is described in two parts so the stores fall
//! inside that range, which an unwinder cannot tell from the real prologue.
#![allow(
    clippy::disallowed_methods,
    reason = "these tables are bytes of an object file, little-endian by their formats, not program data"
)]
use std::collections::BTreeMap;

use crate::{
    FrameDesc, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind, UnwindWriter,
};

const SET_FP: u8 = 0xe1;
const END: u8 = 0xe4;
const SAVE_FPLR_X_16: u8 = 0x81;
/// The longest function a packed record can describe, in bytes.
const PACKED_MAX: u32 = 0x7ff * 4;
/// The largest offset from the stack pointer of a register-save code.
const SAVE_MAX: u32 = 63 * 8;

fn alloc(codes: &mut Vec<u8>, size: u32) {
    let units = size / 16;

    match units {
        0 => {}
        1..=0x1f => codes.push(units as u8),
        0x20..=0x7ff => {
            codes.push(0xc0 | (units >> 8) as u8);
            codes.push(units as u8);
        }
        _ => {
            codes.push(0xe0);
            codes.extend_from_slice(&units.to_be_bytes()[1..]);
        }
    }
}

/// The unwind codes of a prologue, last instruction first, ending with `end`.
fn codes(frame: &FrameDesc) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();

    if frame.frameless {
        out.push(END);
        return Ok(out);
    }

    let size = frame.frame_size;

    if !size.is_multiple_of(16) {
        return Err(format!("the frame size {size} is not a multiple of 16"));
    }

    // (offset from the stack pointer after the allocation, register)
    let mut saves = Vec::new();

    for &(hw, below) in &frame.saved {
        if !matches!(hw, 19..=28 | 40..=47) {
            return Err(format!(
                "the register {hw} is not a callee-saved register of the Windows arm64 ABI"
            ));
        }

        if below < 8 || below > size || !below.is_multiple_of(8) {
            return Err(format!(
                "the register {hw} is saved {below} bytes below the frame pointer, which is outside a frame of {size} bytes"
            ));
        }

        saves.push((size - below, hw));
    }

    saves.sort_unstable();

    // The part of the allocation undone before the saves are read; 0 for no split.
    let base = match (saves.first(), saves.last()) {
        (Some(&(low, _)), Some(&(high, _))) if high > SAVE_MAX => {
            let base = low / 16 * 16;

            if base == 0 || high - base > SAVE_MAX {
                return Err(format!(
                    "the saved registers span {} bytes, more than a register-save code reaches",
                    high - low
                ));
            }

            base
        }
        _ => 0,
    };
    let mut at = 0;

    while at < saves.len() {
        let (offset, hw) = saves[at];
        let offset = offset - base;
        let next = saves.get(at + 1).copied();
        let pair = next.is_some_and(|(o, r)| o - base == offset + 8 && r == hw + 1);
        let z = (offset / 8) as u8;
        let (fp, x) = if hw >= 40 {
            (true, hw - 40)
        } else {
            (false, hw - 19)
        };

        // A pair starts on an even register of its file.
        let pair = pair
            && if fp {
                x < 7
            } else {
                x < 9
            };

        if pair {
            if fp {
                codes_push(&mut out, 0xd8 | (x >> 2), (x & 3) << 6 | z);
            } else {
                codes_push(&mut out, 0xc8 | (x >> 2), (x & 3) << 6 | z);
            }

            at += 2;
        } else {
            if fp {
                codes_push(&mut out, 0xdc | (x >> 2), (x & 3) << 6 | z);
            } else {
                codes_push(&mut out, 0xd0 | (x >> 2), (x & 3) << 6 | z);
            }

            at += 1;
        }
    }

    if base > 0 {
        // The saves above were described after the low part of the allocation.
        let mut head = Vec::new();

        alloc(&mut head, base);
        head.extend_from_slice(&out);
        out = head;
        alloc(&mut out, size - base);
    } else {
        alloc(&mut out, size);
    }

    out.push(SET_FP);
    out.push(SAVE_FPLR_X_16);
    out.push(END);
    Ok(out)
}

/// The epilogue scope words of `frame`, whose unwind codes are `code_bytes` long: the start in
/// instructions and the index of the codes that undo the epilogue.
fn epilogue_scopes(frame: &FrameDesc, code_bytes: usize) -> Result<Vec<u32>, String> {
    if frame.epilogues.is_empty() || frame.frameless {
        return Ok(Vec::new());
    }

    if !frame.saved.is_empty() {
        return Err("an epilogue of a frame that saves registers has no unwind codes here".into());
    }

    // `set_fp`, `save_fplr_x`, `end` close the prologue's codes and undo the epilogue.
    let index = code_bytes - 3;

    frame
        .epilogues
        .iter()
        .map(|e| {
            if !e.start.is_multiple_of(4) || e.start / 4 >= 1 << 18 || index >= 1 << 10 {
                return Err(format!("the epilogue at {} does not fit a scope", e.start));
            }

            Ok((e.start / 4) | ((index as u32) << 22))
        })
        .collect()
}

fn codes_push(out: &mut Vec<u8>, a: u8, b: u8) {
    out.push(a);
    out.push(b);
}

/// The packed second word of a `.pdata` record, when the frame fits it.
fn packed(frame: &FrameDesc) -> Option<u32> {
    if frame.code_len == 0 || !frame.code_len.is_multiple_of(4) || frame.code_len > PACKED_MAX {
        return None;
    }

    let length = (frame.code_len / 4) << 2;

    if frame.frameless {
        return Some(1 | length);
    }

    // The packed form's epilogue is the function's last instructions.
    let ends_function = frame.epilogues.is_empty()
        || matches!(frame.epilogues.as_slice(), [e] if e.end == frame.code_len);
    let record_only = frame.frame_size == 0
        && ends_function
        && frame.saved.is_empty()
        && frame.after_push == 4
        && frame.after_set_fp == 8
        && frame.prologue_len >= 8;

    // CR = 3 (chained, with the frame record), frame size 16.
    record_only.then_some(1 | length | 3 << 21 | 1 << 23)
}

/// Writes `.pdata` and `.xdata` for arm64 Windows objects.
#[derive(Default)]
pub struct WinA64Writer {
    frames: Vec<FrameDesc>,
}

impl WinA64Writer {
    /// A writer with no functions yet.
    pub fn new() -> Self {
        Self::default()
    }
}

impl UnwindWriter for WinA64Writer {
    fn function(&mut self, frame: &FrameDesc) {
        self.frames.push(frame.clone());
    }

    fn finish(self: Box<Self>, object: &mut dyn ObjectSink<'_>) -> Result<(), ObjectError> {
        if self.frames.is_empty() {
            return Ok(());
        }

        let missing = |what: String| ObjectError::Missing {
            what: format!("arm64 `.xdata` cannot describe this frame: {what}"),
        };
        // Unpacked records first: the bytes of each, shared between equal ones.
        let mut records: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
        let mut order: Vec<Vec<u8>> = Vec::new();
        let mut plan = Vec::with_capacity(self.frames.len());

        for frame in &self.frames {
            if let Some(word) = packed(frame) {
                plan.push(Err(word));
                continue;
            }

            if !frame.code_len.is_multiple_of(4) || frame.code_len / 4 >= 1 << 18 {
                return Err(missing(format!(
                    "a function of {} bytes does not fit",
                    frame.code_len
                )));
            }

            let codes = codes(frame).map_err(missing)?;
            // The codes fill whole words.
            let words = codes.len().div_ceil(4);
            let scopes = epilogue_scopes(frame, codes.len()).map_err(missing)?;
            let count = scopes.len();
            let mut bytes = Vec::new();
            let length = frame.code_len / 4;

            if words < 32 && count < 32 {
                bytes.extend_from_slice(
                    &(length | (count as u32) << 22 | (words as u32) << 27).to_le_bytes(),
                );
            } else if words < 256 && count < 1 << 16 {
                bytes.extend_from_slice(&length.to_le_bytes());
                bytes.extend_from_slice(&((words as u32) << 16 | count as u32).to_le_bytes());
            } else {
                return Err(missing("a frame needs more than 255 words of codes".into()));
            }

            for scope in scopes {
                bytes.extend_from_slice(&scope.to_le_bytes());
            }

            bytes.extend_from_slice(&codes);

            while bytes.len() % 4 != 0 {
                bytes.push(END);
            }

            let next = order.len();
            let index = *records.entry(bytes.clone()).or_insert(next);

            if index == next {
                order.push(bytes);
            }

            plan.push(Ok(index));
        }

        let mut syms = crate::SymId(0);

        if !order.is_empty() {
            let xdata = object.section(SectionKind::Xdata, 4);
            let names: crate::SymbolNames<'_> = Box::new(|i, out| {
                use std::fmt::Write;

                let _ = write!(out, ".Lunwind.{i}");
            });

            syms = object.local_symbols(order.len() as u32, SymKind::Data, names);

            for (i, bytes) in order.iter().enumerate() {
                let at = object.append(xdata, bytes, 4);

                object.define(
                    crate::SymId(syms.0 + i as u32),
                    xdata,
                    at,
                    bytes.len() as u64,
                );
            }
        }

        let pdata = object.section(SectionKind::Pdata, 4);

        for (frame, how) in self.frames.iter().zip(plan) {
            let at = match how {
                Err(word) => object.append(
                    pdata,
                    &[
                        0,
                        0,
                        0,
                        0,
                        word as u8,
                        (word >> 8) as u8,
                        (word >> 16) as u8,
                        (word >> 24) as u8,
                    ],
                    4,
                ),
                Ok(index) => {
                    let at = object.append(pdata, &[0; 8], 4);

                    object.reloc(
                        pdata,
                        at + 4,
                        RelocKind::CoffImageRel32,
                        RelocTarget::Sym(crate::SymId(syms.0 + index as u32)),
                        0,
                    );
                    at
                }
            };

            object.reloc(
                pdata,
                at,
                RelocKind::CoffImageRel32,
                RelocTarget::Sym(frame.func),
                0,
            );
        }

        Ok(())
    }
}
