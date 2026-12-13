//! The server on a Windows host.

/// Freed pages go back to the operating system (see `windows_alloc`).
#[global_allocator]
static ALLOCATOR: jai_language_server::windows_alloc::Allocator = mimalloc::MiMalloc;

/// Before anything is allocated: freed pages are returned at once (see `windows_alloc`).
pub(super) fn start() {
    jai_language_server::windows_alloc::purge_immediately();
}
