//! The server on a Windows host.
use std::os::windows::process::CommandExt;

/// Freed pages go back to the operating system (see `windows_alloc`).
#[global_allocator]
static ALLOCATOR: jai_language_server::windows_alloc::Allocator = mimalloc::MiMalloc;

/// Before anything is allocated: freed pages are returned at once (see `windows_alloc`).
pub(super) fn start() {
    jai_language_server::windows_alloc::purge_immediately();
}

/// Start `command`'s process without a console and in its own process group, so a Ctrl-C to
/// the editor's does not stop it.
pub(super) fn detach(command: &mut std::process::Command) {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}
