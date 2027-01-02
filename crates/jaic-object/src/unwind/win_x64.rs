//! x64 Windows `.pdata` and `.xdata`: one `RUNTIME_FUNCTION` per function and one `UNWIND_INFO`
//! per distinct frame shape, written from Microsoft's x64 exception-handling documentation.
//!
//! A framed function starts `push rbp`, `mov rbp, rsp`, `sub rsp, frame_size`. The described
//! prologue is the first two (`UWOP_PUSH_NONVOL`, and `UWOP_SET_FPREG` with frame register `rbp`,
//! offset 0). The allocation is made with the frame pointer already set, so an unwinder gets `rsp`
//! back from `rbp` and needs no code for it. A code would also mislead LLDB, which adds every
//! described allocation to the frame pointer's offset: right only for one made before the pointer
//! is set.
//!
//! A saved register is refused: its slot is below `rbp`, and the offset of `UWOP_SAVE_NONVOL`
//! counts up from `rsp` as it was when the frame pointer was set.
#![allow(
    clippy::disallowed_methods,
    reason = "these tables are bytes of an object file, little-endian by their formats, not program data"
)]
use std::collections::BTreeMap;

use crate::{
    FrameDesc, ObjectError, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind, UnwindWriter,
};

const UWOP_PUSH_NONVOL: u8 = 0;
const UWOP_SET_FPREG: u8 = 3;
const RBP: u8 = 5;
/// Bytes of an `UNWIND_INFO` before its codes.
const HEADER: usize = 4;

/// What makes two functions share an `UNWIND_INFO`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Frameless,
    /// Where `push rbp` and `mov rbp, rsp` end.
    Framed {
        after_push: u8,
        after_set_fp: u8,
    },
}

impl Shape {
    fn of(frame: &FrameDesc) -> Result<Self, String> {
        if let Some(&(hw, _)) = frame.saved.first() {
            return Err(format!(
                "the saved register {hw} has no offset to be described by"
            ));
        }

        if frame.frameless {
            return Ok(Self::Frameless);
        }

        let (after_push, after_set_fp) = (frame.after_push, frame.after_set_fp);

        if after_push == 0 || after_push > after_set_fp {
            return Err(format!(
                "the prologue offsets {after_push} and {after_set_fp} of a frame are not in order"
            ));
        }

        Ok(Self::Framed {
            after_push,
            after_set_fp,
        })
    }

    /// The `UNWIND_INFO` bytes of the shape.
    fn info(self) -> Vec<u8> {
        let out = match self {
            Self::Frameless => vec![1, 0, 0, 0],
            // Version 1, the prologue's length, two codes, frame register rbp at offset 0. The
            // codes are listed last prologue instruction first.
            Self::Framed {
                after_push,
                after_set_fp,
            } => vec![
                1,
                after_set_fp,
                2,
                RBP,
                after_set_fp,
                UWOP_SET_FPREG,
                after_push,
                UWOP_PUSH_NONVOL | RBP << 4,
            ],
        };

        debug_assert_eq!((out.len() - HEADER) % 4, 0);
        out
    }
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

        let missing = |what: String| ObjectError::Missing {
            what: format!("x64 `.xdata` cannot describe this frame: {what}"),
        };
        let mut shapes: BTreeMap<Shape, usize> = BTreeMap::new();
        let mut order: Vec<Shape> = Vec::new();
        let mut plan = Vec::with_capacity(self.frames.len());

        for frame in &self.frames {
            let shape = Shape::of(frame).map_err(missing)?;
            let next = order.len();
            let index = *shapes.entry(shape).or_insert(next);

            if index == next {
                order.push(shape);
            }

            plan.push(index);
        }

        let xdata = object.section(SectionKind::Xdata, 4);
        let names: crate::SymbolNames<'_> = Box::new(|i, out| {
            use std::fmt::Write;

            let _ = write!(out, ".Lunwind.{i}");
        });
        let first = object.local_symbols(order.len() as u32, SymKind::Data, names);

        for (i, shape) in order.iter().enumerate() {
            let bytes = shape.info();
            let at = object.append(xdata, &bytes, 4);

            object.define(
                crate::SymId(first.0 + i as u32),
                xdata,
                at,
                bytes.len() as u64,
            );
        }

        let pdata = object.section(SectionKind::Pdata, 4);

        for (frame, index) in self.frames.iter().zip(plan) {
            let info = crate::SymId(first.0 + index as u32);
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
