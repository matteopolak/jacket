//! x64 Windows `.pdata` and `.xdata`: one `RUNTIME_FUNCTION` per function and one `UNWIND_INFO`
//! per distinct frame shape, written from Microsoft's x64 exception-handling documentation.
//!
//! The prologue is `push rbp`, `mov rbp, rsp`, `sub rsp, frame_size`, then the saved registers
//! are stored with `mov`. It is described with `UWOP_PUSH_NONVOL`, `UWOP_SET_FPREG` (frame register
//! `rbp`, offset 0), `UWOP_ALLOC_SMALL` or `UWOP_ALLOC_LARGE`, and `UWOP_SAVE_NONVOL` (or
//! `UWOP_SAVE_XMM128` for `xmm` registers, hardware numbers 16 to 31), their `_FAR` forms when the
//! offset does not fit.
//!
//! [`FrameDesc`] has no position for the register stores, so they are described as done at the end
//! of the prologue; an unwind from the middle of the prologue would read slots not yet written.
#![allow(
    clippy::disallowed_methods,
    reason = "these tables are bytes of an object file, little-endian by their formats, not program data"
)]
use std::collections::BTreeMap;

use crate::{
    FrameDesc, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind, UnwindWriter,
};

const UWOP_PUSH_NONVOL: u8 = 0;
const UWOP_ALLOC_LARGE: u8 = 1;
const UWOP_ALLOC_SMALL: u8 = 2;
const UWOP_SET_FPREG: u8 = 3;
const UWOP_SAVE_NONVOL: u8 = 4;
const UWOP_SAVE_NONVOL_FAR: u8 = 5;
const UWOP_SAVE_XMM128: u8 = 8;
const UWOP_SAVE_XMM128_FAR: u8 = 9;
const RBP: u8 = 5;
/// Bytes of an `UNWIND_INFO` before its codes.
const HEADER: usize = 4;

/// What makes two functions share an `UNWIND_INFO`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    frameless: bool,
    after_push: u8,
    after_set_fp: u8,
    prologue_len: u8,
    frame_size: u32,
    saved: Vec<(u8, u32)>,
}

impl Shape {
    fn of(frame: &FrameDesc) -> Self {
        Self {
            frameless: frame.frameless,
            after_push: frame.after_push,
            after_set_fp: frame.after_set_fp,
            prologue_len: frame.prologue_len,
            frame_size: frame.frame_size,
            saved: frame.saved.clone(),
        }
    }

    /// The `UNWIND_INFO` bytes of the shape.
    fn info(&self) -> Result<Vec<u8>, String> {
        let mut codes: Vec<[u8; 2]> = Vec::new();
        let put = |codes: &mut Vec<[u8; 2]>, offset: u8, op: u8, info: u8| {
            codes.push([offset, op | info << 4]);
        };

        if !self.frameless {
            let size = self.frame_size;

            if self.after_push == 0
                || self.after_push > self.after_set_fp
                || self.after_set_fp > self.prologue_len
            {
                return Err(format!(
                    "the prologue offsets {}, {}, {} of a frame are not in order",
                    self.after_push, self.after_set_fp, self.prologue_len
                ));
            }

            if !size.is_multiple_of(8) {
                return Err(format!("the frame size {size} is not a multiple of 8"));
            }

            // Codes are listed last prologue instruction first.
            for &(hw, below) in &self.saved {
                if below < 8 || below > size || !below.is_multiple_of(8) {
                    return Err(format!(
                        "the register {hw} is saved {below} bytes below the frame pointer, which is outside a frame of {size} bytes"
                    ));
                }
            }

            let mut saves = Vec::new();

            for &(hw, below) in &self.saved {
                // From the stack pointer after the allocation.
                let at = size - below;
                let end = self.prologue_len;

                match hw {
                    0..=15 if hw != 4 && hw != RBP => saves.push((end, hw, at, false)),
                    16..=31 => {
                        if !at.is_multiple_of(16) {
                            return Err(format!(
                                "xmm{} is saved at {at} from the stack pointer, not a multiple of 16",
                                hw - 16
                            ));
                        }

                        saves.push((end, hw - 16, at, true));
                    }
                    _ => {
                        return Err(format!(
                            "register {hw} cannot be saved, it is the stack pointer, the frame pointer or not a register"
                        ));
                    }
                }
            }

            for (at, reg, offset, xmm) in saves {
                if xmm {
                    if offset / 16 <= 0xffff {
                        put(&mut codes, at, UWOP_SAVE_XMM128, reg);
                        codes.push(u16s(offset / 16));
                    } else {
                        put(&mut codes, at, UWOP_SAVE_XMM128_FAR, reg);
                        codes.extend_from_slice(&split32(offset));
                    }
                } else if offset / 8 <= 0xffff {
                    put(&mut codes, at, UWOP_SAVE_NONVOL, reg);
                    codes.push(u16s(offset / 8));
                } else {
                    put(&mut codes, at, UWOP_SAVE_NONVOL_FAR, reg);
                    codes.extend_from_slice(&split32(offset));
                }
            }

            match size {
                0 => {}
                8..=128 => put(
                    &mut codes,
                    self.prologue_len,
                    UWOP_ALLOC_SMALL,
                    ((size - 8) / 8) as u8,
                ),
                _ if size / 8 <= 0xffff => {
                    put(&mut codes, self.prologue_len, UWOP_ALLOC_LARGE, 0);
                    codes.push(u16s(size / 8));
                }
                _ => {
                    put(&mut codes, self.prologue_len, UWOP_ALLOC_LARGE, 1);
                    codes.extend_from_slice(&split32(size));
                }
            }

            put(&mut codes, self.after_set_fp, UWOP_SET_FPREG, 0);
            put(&mut codes, self.after_push, UWOP_PUSH_NONVOL, RBP);
        }

        if codes.len() > 255 {
            return Err("a frame needs more than 255 unwind code slots".into());
        }

        let mut out = vec![1, 0, codes.len() as u8, 0];

        if !self.frameless {
            out[1] = self.prologue_len;
            // Frame register rbp, offset 0.
            out[3] = RBP;
        }

        for code in &codes {
            out.extend_from_slice(code);
        }

        // The code array has an even number of slots.
        if codes.len() % 2 == 1 {
            out.extend_from_slice(&[0, 0]);
        }

        debug_assert_eq!((out.len() - HEADER) % 4, 0);
        Ok(out)
    }
}

/// A 16-bit operand as the code slot it takes.
fn u16s(v: u32) -> [u8; 2] {
    (v as u16).to_le_bytes()
}

/// A 32-bit operand as the two code slots it takes.
fn split32(v: u32) -> [[u8; 2]; 2] {
    let b = v.to_le_bytes();

    [[b[0], b[1]], [b[2], b[3]]]
}

/// Writes `.pdata` and `.xdata` for x64 Windows objects.
#[derive(Default)]
pub struct WinX64Writer {
    frames: Vec<FrameDesc>,
}

impl WinX64Writer {
    /// A writer with no functions yet.
    pub fn new() -> Self {
        Self::default()
    }
}

impl UnwindWriter for WinX64Writer {
    fn function(&mut self, frame: &FrameDesc) {
        self.frames.push(frame.clone());
    }

    fn finish(self: Box<Self>, object: &mut dyn ObjectSink<'_>) -> Result<(), ObjectError> {
        if self.frames.is_empty() {
            return Ok(());
        }

        let mut shapes: BTreeMap<Shape, usize> = BTreeMap::new();
        let mut order: Vec<Shape> = Vec::new();

        for frame in &self.frames {
            let shape = Shape::of(frame);

            if !shapes.contains_key(&shape) {
                shapes.insert(shape.clone(), order.len());
                order.push(shape);
            }
        }

        let xdata = object.section(SectionKind::Xdata, 4);
        let names: crate::SymbolNames<'_> = Box::new(|i, out| {
            use std::fmt::Write;

            let _ = write!(out, ".Lunwind.{i}");
        });
        let first = object.local_symbols(order.len() as u32, SymKind::Data, names);

        for (i, shape) in order.iter().enumerate() {
            let bytes = shape.info().map_err(|what| ObjectError::Missing {
                what: format!("x64 `.xdata` cannot describe this frame: {what}"),
            })?;
            let at = object.append(xdata, &bytes, 4);

            object.define(
                crate::SymId(first.0 + i as u32),
                xdata,
                at,
                bytes.len() as u64,
            );
        }

        let pdata = object.section(SectionKind::Pdata, 4);

        for frame in &self.frames {
            let info = crate::SymId(first.0 + shapes[&Shape::of(frame)] as u32);
            let at = object.append(pdata, &[0; 12], 4);
            let func = RelocTarget::Sym(frame.func);

            object.reloc(pdata, at, RelocKind::CoffImageRel32, func, 0);
            object.reloc(
                pdata,
                at + 4,
                RelocKind::CoffImageRel32,
                func,
                i64::from(frame.code_len),
            );
            object.reloc(
                pdata,
                at + 8,
                RelocKind::CoffImageRel32,
                RelocTarget::Sym(info),
                0,
            );
        }

        Ok(())
    }
}
