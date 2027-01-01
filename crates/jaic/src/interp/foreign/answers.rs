//! What the host does for compile-time code's calls of another OS's C library that are not
//! native (`reach`): one module per kind of host, with the same methods.
//!
//! - macOS and Linux (`posix_host`) answer another POSIX target over their own files, clocks,
//!   processes and memory (`interp/posix`).
//! - Windows (`windows_host`) answers a POSIX target's clock, calendar, environment, memory and
//!   output, its file, stream and directory calls over its own files (`interp/files`), and its
//!   semaphores, read-write locks and thread keys on the thread scheduler.
//! - A build of the compiler without either (the browser) has no native calls to make.
#[cfg(not(any(unix, windows)))]
pub(in crate::interp) use no_host::Answered;
#[cfg(unix)]
pub(in crate::interp) use posix_host::{Answered, HostState};
#[cfg(windows)]
pub(in crate::interp) use windows_host::{Answered, HostState};

#[cfg(not(any(unix, windows)))]
mod no_host;
#[cfg(unix)]
mod posix_host;
#[cfg(windows)]
mod windows_host;
