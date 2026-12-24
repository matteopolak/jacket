//! What the two evaluators share: how they fail and how they reach memory.

/// Why an instruction did not complete.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// `div` or `idiv` by zero, or a quotient too wide.
    Divide,
    /// Memory that cannot be read or written, at this address.
    Memory(u64),
    /// An address the instruction requires to be aligned, and it is not.
    Unaligned(u64),
    /// The result depends on the machine: the caller supplies it.
    Host,
    /// Something this evaluator does not compute, named.
    Unsupported(&'static str),
}

/// The memory instructions read and write.
pub trait Memory {
    /// Fills `bytes` from `address`.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be read.
    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault>;

    /// Writes `bytes` at `address`.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be written.
    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault>;

    /// Reads `length` bytes (at most 16) at `address`, changes them and writes them back as
    /// one step no other thread can come between.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be read or written.
    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault>;

    /// A `syscall` made by the program whose memory this is, given its number and arguments:
    /// what it returns, or `None` to leave it to the system.
    fn system_call(&mut self, _args: &[u64; 7]) -> Option<u64> {
        None
    }
}
