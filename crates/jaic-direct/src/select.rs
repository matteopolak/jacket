//! What the targets' operation tables (`x64/select.rs`, `a64/select.rs`) have in common.

/// A division: both targets compute the quotient and the remainder with the same instructions.
#[derive(Clone, Copy)]
pub(crate) struct Divide {
    pub(crate) signed: bool,
    /// The remainder is wanted, not the quotient.
    pub(crate) rem: bool,
}
