//! Output the program writes to the terminal while the live status is up. On Unix the program's
//! standard output and error are pseudo-terminals and a relay hands what arrives to the status,
//! which takes its line down before it writes the bytes to the real terminal. On Windows they are
//! a pipe, which has no colours or window size for the program. Elsewhere nothing
//! is relayed ([`active`] is false), and the status steps aside before every call into foreign
//! code instead.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[cfg(not(any(unix, windows)))]
mod other;
#[cfg(not(any(unix, windows)))]
use other as platform;

/// What the relay hands to the status for each piece of output: the descriptor of the real
/// terminal it is for, and its bytes.
pub(crate) type Forward = fn(i32, &[u8]);

pub(crate) use platform::{active, install, release, release_now, write_relayed, write_status};
