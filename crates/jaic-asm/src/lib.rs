//! Machine-code buffers and instruction emitters for the `direct` code generator.
//!
//! [`CodeBuf`] holds the bytes, labels and relocations of one function. Per ISA an `Emit` trait
//! ([`x64::Emit`], [`a64::Emit`]) has one method per instruction form the lowering uses, with typed
//! operands and no instruction enum in between, and two implementations:
//!
//! - `Asm` (`x64::Asm`, `a64::Asm`) writes bytes into a [`CodeBuf`]. This is the product.
//! - `Text` prints GNU assembly a C driver can assemble. It is the test seam: a lowering can run
//!   programs before any encoder or object writer exists.
//!
//! Lowering is generic over the trait and monomorphized, so the product pays nothing for the seam.
//!
//! What every `Emit` implementation shares, whatever the ISA, is [`Code`]: labels, the end of a
//! function and what it produced ([`Product`]).
//!
//! ```
//! use jaic_asm::Code;
//! use jaic_asm::x64::{Emit, Gpr, Size, Text};
//!
//! let mut t = Text::new(&|_, out| out.push_str("f"), 0);
//! t.mov_ri(Size::B4, Gpr::RAX, 42);
//! t.ret();
//! let jaic_asm::Product::Text(text) = t.product() else {
//!     unreachable!()
//! };
//! assert_eq!(text, "\tmovl\t$42, %eax\n\tret\n");
//! ```
pub mod a64;
mod buf;
pub mod x64;

/// Scalar float precision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prec {
    F32,
    F64,
}

pub use buf::{AsmError, CodeBuf, CodeReloc, FixupKind, Label};

/// What one finished function is: bytes and relocations, or assembly text.
#[derive(Clone, Copy, Debug)]
pub enum Product<'a> {
    Bytes {
        bytes: &'a [u8],
        relocs: &'a [CodeReloc],
    },
    Text(&'a str),
}

/// What every emitter has besides its instruction forms.
pub trait Code {
    /// The offset of the next instruction in bytes (`Text`: the number of instructions so far,
    /// which is not an offset).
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
