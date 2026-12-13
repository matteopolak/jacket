//! The server on a Unix host.
use std::os::unix::process::CommandExt;

/// Large blocks go back to the operating system when freed (see `large_alloc`).
#[global_allocator]
static ALLOCATOR: jai_language_server::large_alloc::LargeBlocksToOs =
    jai_language_server::large_alloc::LargeBlocksToOs;

/// Before anything is allocated: nothing to set up.
pub(super) fn start() {
}

/// Give `command`'s process its own process group, so a Ctrl-C to the editor's does not stop
/// it.
pub(super) fn detach(command: &mut std::process::Command) {
    command.process_group(0);
}
