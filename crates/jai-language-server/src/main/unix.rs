//! The server on a Unix host.

/// Large blocks go back to the operating system when freed (see `large_alloc`).
#[global_allocator]
static ALLOCATOR: jai_language_server::large_alloc::LargeBlocksToOs =
    jai_language_server::large_alloc::LargeBlocksToOs;

/// Before anything is allocated: nothing to set up.
pub(super) fn start() {
}
