//! mimalloc settings that must be in place before the first allocation.
//!
//! mimalloc reserves one 1 GiB arena when the process first allocates, and decides then whether
//! to commit it as it goes or all at once. Its default is "all at once wherever the OS
//! overcommits", which is Linux but not macOS or Windows. A check of hello world therefore held
//! about 40 MiB more committed memory on Linux than elsewhere, because every 4 MiB segment it
//! opened was committed whole and the pages of freed blocks stayed resident until a delayed
//! purge. Committing as it goes is what the other systems already do, so this makes Linux match.
//!
//! The setting is read when the arena is made, and Rust allocates before `main`, so it is set
//! from an initialiser that the loader runs ahead of everything else.
//!
//! Freed pages are also handed back after 10 ms, where mimalloc's default waits much longer. A
//! compile frees whole phases (the parse buffers, the code generator's per-function state) and then
//! allocates something else, so the longer wait left tens of MiB of dead pages in the peak.

#![allow(unsafe_code)]

use std::ffi::c_long;

/// `mi_option_arena_eager_commit` in mimalloc v2's `mi_option_e`; `libmimalloc-sys` names only
/// the options before it. Checked by `crates/jaic-cli/tests/arena_commit.rs`, which counts what
/// the arena commits.
const ARENA_EAGER_COMMIT: libmimalloc_sys::mi_option_t = 4;

/// `mi_option_purge_delay`: milliseconds a freed page stays committed (`libmimalloc-sys` names
/// only the options before `arena_eager_commit`). Checked by `crates/jaic-cli/tests/arena_commit.rs`.
const PURGE_DELAY: libmimalloc_sys::mi_option_t = 15;

/// What a freed page waits before it goes back to the system, in milliseconds.
const PURGE_AFTER_MS: c_long = 10;

#[used]
#[unsafe(link_section = ".init_array")]
static COMMIT_AS_USED: extern "C" fn() = commit_as_used;

extern "C" fn commit_as_used() {
    // SAFETY: `mi_option_set` only stores a number, it is valid before mimalloc starts, and
    // initialisers run on one thread before `main`.
    unsafe {
        libmimalloc_sys::mi_option_set(ARENA_EAGER_COMMIT, 0 as c_long);
        libmimalloc_sys::mi_option_set(PURGE_DELAY, PURGE_AFTER_MS);
    }
}
