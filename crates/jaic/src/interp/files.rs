//! Files, once per world.
//!
//! [`Files`] is what a program can do with files, in one neutral form: paths as the program
//! writes them, descriptors, [`records::FileStat`] and Linux's error numbers. `virtual_files`
//! implements it in memory for the sandbox, `host_files` over the machine's own files.
//! `calls` is the C library on top of it: which procedure does which operation, how its
//! arguments are read and how it reports a failure. The Win32 calls (`windows.rs`) are the other
//! translation over the same trait.
pub(super) mod calls;
#[cfg(not(target_arch = "wasm32"))]
pub(super) mod host_files;
pub(super) mod virtual_files;

use super::posix::{Open, records};

/// A file descriptor of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Fd(pub i32);

impl Fd {
    /// The descriptor in a C `int` argument.
    pub(super) fn from_arg(value: u64) -> Fd {
        Fd(value as u32 as i32)
    }
}

/// An error number in Linux's numbering, the neutral one: each program's own system has its
/// numbers for the same errors (`posix::PosixAbi::errno`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Errno(pub u64);

impl Errno {
    pub(super) const ACCES: Errno = Errno(13);
    pub(super) const AGAIN: Errno = Errno(11);
    pub(super) const BADF: Errno = Errno(9);
    pub(super) const EXIST: Errno = Errno(17);
    pub(super) const INVAL: Errno = Errno(22);
    pub(super) const IO: Errno = Errno(5);
    pub(super) const ISDIR: Errno = Errno(21);
    pub(super) const LOOP: Errno = Errno(40);
    pub(super) const NOENT: Errno = Errno(2);
    pub(super) const NOSPC: Errno = Errno(28);
    pub(super) const NOTDIR: Errno = Errno(20);
    pub(super) const NOTEMPTY: Errno = Errno(39);
    pub(super) const PERM: Errno = Errno(1);
    pub(super) const RANGE: Errno = Errno(34);
    #[cfg(windows)]
    pub(super) const ROFS: Errno = Errno(30);
    #[cfg(windows)]
    pub(super) const XDEV: Errno = Errno(18);
}

/// Why an operation did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// The program's system would report this error.
    Errno(Errno),
    /// This world cannot do what was asked as the program's system would: the call has no
    /// answer and is refused by name.
    Refused,
}

impl From<Errno> for Failure {
    fn from(code: Errno) -> Failure {
        Failure::Errno(code)
    }
}

pub(super) type Result<T> = std::result::Result<T, Failure>;

/// Where a seek counts from: `SEEK_SET`, `SEEK_CUR` and `SEEK_END`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Whence {
    Start,
    Current,
    End,
}

/// A time to give a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stamp {
    Now,
    Keep,
    /// Seconds and nanoseconds since 1970.
    At(u64, u32),
}

/// `flock`'s request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lock {
    Shared,
    Exclusive,
    Unlock,
}

/// One name `readdir` reports.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub name: Vec<u8>,
    pub inode: u64,
    /// `records::DT_DIR`, `DT_REG` or `DT_LNK`.
    pub kind: u8,
}

/// A standard stream, which the world running the program reads and writes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standard {
    Input,
    Output,
    Error,
}

/// The files of one world. A path is the program's, as its bytes: absolute, or relative to
/// [`Files::working_directory`].
pub(super) trait Files {
    /// Opens `path`, giving it the permission bits of `mode` if this creates it.
    fn open(&mut self, path: &[u8], how: Open, mode: u32) -> Result<Fd>;

    /// [`Files::open`] of a relative `path` under the open folder `dir`.
    fn open_under(&mut self, _dir: Fd, _path: &[u8], _how: Open, _mode: u32) -> Result<Fd> {
        Err(Failure::Refused)
    }

    /// [`Files::stat`] of a relative `path` under the open folder `dir`.
    fn stat_under(&mut self, _dir: Fd, _path: &[u8], _follow: bool) -> Result<records::FileStat> {
        Err(Failure::Refused)
    }

    fn close(&mut self, fd: Fd) -> Result<()>;

    /// The standard stream `fd` is, if it is one that is still open.
    fn standard(&self, fd: Fd) -> Option<Standard>;

    fn is_open(&self, fd: Fd) -> bool;

    /// The bytes read into `into`: fewer than asked for only at the end.
    fn read(&mut self, fd: Fd, into: &mut [u8]) -> Result<usize>;

    fn write(&mut self, fd: Fd, bytes: &[u8]) -> Result<usize>;

    /// The new position.
    fn seek(&mut self, fd: Fd, offset: i64, whence: Whence) -> Result<u64>;

    /// The record of `path`, or of the link itself when `follow` is false and it names one.
    fn stat(&mut self, path: &[u8], follow: bool) -> Result<records::FileStat>;

    fn descriptor_stat(&mut self, fd: Fd) -> Result<records::FileStat>;
    fn set_length(&mut self, fd: Fd, length: i64) -> Result<()>;
    fn sync(&mut self, fd: Fd) -> Result<()>;
    fn lock(&mut self, fd: Fd, lock: Lock, wait: bool) -> Result<()>;
    fn make_directory(&mut self, path: &[u8], mode: u32) -> Result<()>;

    /// Makes a directory no one else can name from `template`, whose last six bytes are
    /// `XXXXXX`; answers what replaced them.
    fn make_temporary_directory(&mut self, template: &[u8]) -> Result<[u8; 6]>;

    fn remove_directory(&mut self, path: &[u8]) -> Result<()>;

    /// Removes a name that is not a directory's.
    fn unlink(&mut self, path: &[u8]) -> Result<()>;

    fn rename(&mut self, from: &[u8], to: &[u8]) -> Result<()>;
    fn hard_link(&mut self, from: &[u8], to: &[u8]) -> Result<()>;

    /// Makes `link` a symbolic link holding `target` as written.
    fn symbolic_link(&mut self, target: &[u8], link: &[u8]) -> Result<()>;

    fn read_link(&mut self, path: &[u8]) -> Result<Vec<u8>>;
    fn set_mode(&mut self, path: &[u8], mode: u32) -> Result<()>;
    fn set_descriptor_mode(&mut self, fd: Fd, mode: u32) -> Result<()>;

    /// Gives `path` its access and modification times.
    fn set_times(&mut self, path: &[u8], accessed: Stamp, modified: Stamp) -> Result<()>;

    fn real_path(&mut self, path: &[u8]) -> Result<Vec<u8>>;

    /// The path `fd` was opened by, made real.
    fn descriptor_path(&mut self, fd: Fd) -> Result<Vec<u8>>;

    /// `.`, `..` and the names in the directory `path`.
    fn read_directory(&mut self, path: &[u8]) -> Result<Vec<Entry>>;

    fn working_directory(&mut self) -> Result<Vec<u8>>;
    fn set_working_directory(&mut self, path: &[u8]) -> Result<()>;

    /// The volume holding `path`.
    fn volume(&mut self, path: &[u8]) -> Result<records::VolumeStat>;
}
