//! The `errno` values the interpreter reports to Jai programs.
//!
//! The low numbers agree on Linux and macOS. `ETIMEDOUT` does not. The scheduler uses Linux's
//! number internally and a `pthread_cond_timedwait` result is translated to the target's.

pub(super) const EPERM: u64 = 1;
pub(super) const ENOENT: u64 = 2;
pub(super) const EBADF: u64 = 9;

/// `EAGAIN`, which is also `EWOULDBLOCK`: the call would have to wait.
pub(super) const EAGAIN: u64 = 11;

pub(super) const ENOMEM: u64 = 12;

pub(super) const EBUSY: u64 = 16;
pub(super) const EEXIST: u64 = 17;
pub(super) const ENOTDIR: u64 = 20;
pub(super) const EISDIR: u64 = 21;
pub(super) const EINVAL: u64 = 22;
pub(super) const ENOTEMPTY: u64 = 39;

/// `ETIMEDOUT` as the sandbox's Linux guest sees it.
pub(super) const ETIMEDOUT_LINUX: u64 = 110;

/// `ETIMEDOUT` as the host the interpreter runs on defines it.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(super) const ETIMEDOUT_HOST: u64 = if cfg!(target_os = "macos") {
    60
} else {
    ETIMEDOUT_LINUX
};
