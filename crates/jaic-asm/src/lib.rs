//! Machine-code buffers and instruction emitters for the `direct` code generator.
//!
//! [`CodeBuf`] holds the bytes, labels and relocations of one function. Per ISA an `Emit` trait
//! ([`x64::Emit`], [`a64::Emit`]) has one method per instruction form the lowering uses, with typed
//! operands and no instruction enum in between; `Asm` (`x64::Asm`, `a64::Asm`) implements it by
//! writing bytes into a [`CodeBuf`].
//!
//! What every emitter has, whatever the ISA, is [`Code`]: labels, the end of a function and what it
//! produced ([`Product`]).
//!
//! ```
//! use jaic_asm::Code;
//! use jaic_asm::x64::{Asm, Emit, Gpr, Size};
//!
//! let mut a = Asm::new();
//! a.mov_ri(Size::B4, Gpr::RAX, 42);
//! a.ret();
//! assert_eq!(a.product().bytes, [0xb8, 42, 0, 0, 0, 0xc3]);
//! ```
pub mod a64;
mod buf;
pub mod x64;

pub use buf::{AsmError, CodeBuf, CodeReloc, FixupKind, Label};
pub use jaic_isa::Prec;

/// What one finished function is.
#[derive(Clone, Copy, Debug)]
pub struct Product<'a> {
    pub bytes: &'a [u8],
    pub relocs: &'a [CodeReloc],
}

/// What every emitter has besides its instruction forms.
pub trait Code {
    /// The offset of the next instruction in bytes.
    fn pos(&self) -> u32;

    fn label(&mut self) -> Label;
    fn bind(&mut self, label: Label);

    /// Writes the frame size into the instruction a `*_patchable` method returned `token` for.
    ///
    /// # Panics
    /// When `size` does not fit the instruction (arm64: more than 16 MiB).
    fn patch_frame(&mut self, token: u32, size: u32);

    /// Ends a function: resolves its labels.
    ///
    /// # Errors
    /// An unbound label, or a branch that cannot reach its label.
    fn resolve(&mut self) -> Result<(), AsmError>;

    /// Starts over for the next function, keeping the capacity.
    fn clear(&mut self);

    /// What was emitted since the last [`Code::clear`].
    fn product(&self) -> Product<'_>;
}
