//! The environment a program reads: one interface, answered by the machine or by the sandbox.
//!
//! The sandbox reads the machine's only through a reader its embedder hands over
//! (`SandboxHost::environment`). Changing a variable is something only a Windows host answers
//! (`foreign/answers/windows_host.rs`).

/// The environment of one kind of world.
pub(super) trait Environment {
    /// The value of the variable `name`, as the bytes a C library gives.
    fn variable(&mut self, name: &str) -> Option<Vec<u8>>;
}

/// What the machine's variable `name` holds.
pub fn host_variable(name: &str) -> Option<Vec<u8>> {
    jacket_config::env::for_program_bytes(name)
}
