//! The frame of one function: where stack slots and value homes are, and how big it is.
//!
//! Frame-pointer based: `[rbp - n]` for everything the function owns. Outgoing arguments are
//! at the stack pointer, so they need no layout here.
use jaic::ir::{Func, SlotId};

/// What the epilogue and the unwind tables need to know.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameLayout {
    /// Bytes below the frame record, a multiple of 16.
    pub size: u32,
}

/// Slot and home offsets, handed out as the function is lowered.
pub struct Frame {
    used: u32,
    slots: Vec<i32>,
}

impl Frame {
    /// Lays out the slots of `func`. A slot aligned to more than 16 gets `align - 16` bytes more,
    /// and its address is rounded up to its alignment where it is taken.
    pub fn new(func: &Func) -> Frame {
        Frame::new_in(func, Vec::new())
    }

    /// [`Frame::new`] in the list `slots`, emptied first: lowering keeps one from function to
    /// function ([`Frame::take_slots`]).
    pub fn new_in(func: &Func, mut slots: Vec<i32>) -> Frame {
        let mut used = 0u32;

        slots.clear();
        slots.extend(func.slots.iter().map(|s| {
            let align = s.align.clamp(1, 16) as u32;
            let extra = (s.align.max(16) - 16) as u32;

            used = (used + s.size as u32 + extra).next_multiple_of(align);
            -(used as i32)
        }));

        Frame {
            used,
            slots,
        }
    }

    /// The list of slot offsets, for the next function's frame.
    pub fn take_slots(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.slots)
    }

    /// The offset from the frame pointer of the first byte of `slot`.
    pub fn slot(&self, slot: SlotId) -> i32 {
        self.slots[slot.0 as usize]
    }

    /// `size` bytes aligned to `align` (at most 16), as an offset from the frame pointer: a
    /// caller's copy of a by-value argument, or an aggregate parameter's memory.
    pub fn alloc(&mut self, size: u32, align: u32) -> i32 {
        self.used = (self.used + size).next_multiple_of(align.clamp(1, 16));
        -(self.used as i32)
    }

    /// A new 8-byte home, as an offset from the frame pointer.
    pub fn alloc_home(&mut self) -> i32 {
        self.used = (self.used + 8).next_multiple_of(8);
        -(self.used as i32)
    }

    /// The layout so far, with the size rounded to the stack alignment.
    pub fn layout(&self) -> FrameLayout {
        FrameLayout {
            size: self.used.next_multiple_of(16),
        }
    }
}
