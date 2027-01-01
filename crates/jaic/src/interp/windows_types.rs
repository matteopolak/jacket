//! Win32's own kinds of number. A `HANDLE` is not a file descriptor and a Windows error code is
//! not an `errno`, so neither passes for the other.

/// A Win32 `HANDLE` the program holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Handle(pub u64);

impl Handle {
    /// `INVALID_HANDLE_VALUE`.
    pub(super) const INVALID: Handle = Handle(u64::MAX);
}

/// What `GetLastError` answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WinError(pub u32);

impl WinError {
    pub(super) const ACCESS_DENIED: WinError = WinError(5);
    pub(super) const ALREADY_EXISTS: WinError = WinError(183);
    #[cfg(windows)]
    pub(super) const BROKEN_PIPE: WinError = WinError(109);
    pub(super) const DIR_NOT_EMPTY: WinError = WinError(145);
    pub(super) const ENVVAR_NOT_FOUND: WinError = WinError(203);
    pub(super) const FILE_EXISTS: WinError = WinError(80);
    pub(super) const FILE_NOT_FOUND: WinError = WinError(2);
    pub(super) const HANDLE_EOF: WinError = WinError(38);
    pub(super) const INSUFFICIENT_BUFFER: WinError = WinError(122);
    pub(super) const INVALID_ADDRESS: WinError = WinError(487);
    pub(super) const INVALID_HANDLE: WinError = WinError(6);
    pub(super) const INVALID_PARAMETER: WinError = WinError(87);
    #[cfg(windows)]
    pub(super) const IO_INCOMPLETE: WinError = WinError(996);
    #[cfg(windows)]
    pub(super) const IO_PENDING: WinError = WinError(997);
    pub(super) const NOACCESS: WinError = WinError(998);
    pub(super) const NONE: WinError = WinError(0);
    pub(super) const NOT_ENOUGH_MEMORY: WinError = WinError(8);
    #[cfg(windows)]
    pub(super) const NOT_FOUND: WinError = WinError(1168);
    pub(super) const NO_MORE_FILES: WinError = WinError(18);
    #[cfg(windows)]
    pub(super) const OPERATION_ABORTED: WinError = WinError(995);
    pub(super) const PATH_NOT_FOUND: WinError = WinError(3);
    #[cfg(windows)]
    pub(super) const PIPE_CONNECTED: WinError = WinError(535);
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) const TIMEOUT: WinError = WinError(1460);
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) const TOO_MANY_POSTS: WinError = WinError(298);
}
