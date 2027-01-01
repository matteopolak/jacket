//! A Unix machine's files, for a program of another Unix or of Windows.
#![allow(unsafe_code, reason = "opens files with the flags only `open` takes")]
use std::ffi::{CString, OsStr, c_char};
use std::fs::{DirBuilder, DirEntry, File, FileType, Metadata, OpenOptions, Permissions};
use std::io;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, DirEntryExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::super::super::posix::{Open, PosixAbi, records};
use super::super::{Errno, Failure, Fd, Result};
use super::HostFiles;

impl HostFiles {
    /// Leaves `fd` open for the host's C library, whose `close` the program then calls.
    pub(in crate::interp) fn hand_over(&mut self, fd: Fd) {
        if let Some(file) = self.open.remove(&fd.0).and_then(|opened| opened.file) {
            let _ = file.into_raw_fd();
        }
    }
}

unsafe extern "C" {
    #[link_name = "open"]
    fn host_open(path: *const c_char, flags: i32, ...) -> i32;

    #[link_name = "openat"]
    fn host_openat(dir: i32, path: *const c_char, flags: i32, ...) -> i32;
}

/// An open file of the machine's, ours or borrowed from the program.
pub(in crate::interp) enum Borrowed<'a> {
    Ours(&'a File),
    Theirs(ManuallyDrop<File>),
}

impl Deref for Borrowed<'_> {
    type Target = File;

    fn deref(&self) -> &File {
        match self {
            Borrowed::Ours(file) => file,
            Borrowed::Theirs(file) => file,
        }
    }
}

/// The descriptor `number` the program opened through the host's C library. A number nothing
/// has open fails each operation with `EBADF`, as the library does.
pub(super) fn borrow<'a>(number: i32) -> Option<Borrowed<'a>> {
    // SAFETY: the descriptor is the program's, and is never closed through this value.
    (number >= 0).then(|| Borrowed::Theirs(ManuallyDrop::new(unsafe { File::from_raw_fd(number) })))
}

/// A descriptor is the machine's own: the calls that go to the host's library use it too.
pub(super) fn number(file: &File, _free: i32) -> i32 {
    file.as_raw_fd()
}

pub(super) fn name(path: &[u8], _case_sensitive: bool, _creates: bool) -> Result<PathBuf> {
    if path.is_empty() {
        return Err(Errno::NOENT.into());
    }

    Ok(PathBuf::from(OsStr::from_bytes(path)))
}

pub(super) fn program_path(path: &Path) -> Result<Vec<u8>> {
    Ok(path.as_os_str().as_bytes().to_vec())
}

pub(super) fn link_target(target: &[u8]) -> Result<PathBuf> {
    Ok(PathBuf::from(OsStr::from_bytes(target)))
}

pub(super) fn link_text(target: &Path) -> Result<Vec<u8>> {
    program_path(target)
}

pub(super) fn errno(error: &io::Error) -> Errno {
    let Some(code) = error.raw_os_error() else {
        return Errno::IO;
    };

    PosixAbi::host().map_or(Errno::IO, |host| Errno(host.linux_errno(code as u64)))
}

/// `open` with the program's flags in the host's numbers, and no others: a descriptor is
/// inherited by a child unless the program asks otherwise.
pub(super) fn open(path: &Path, how: Open, mode: u32) -> Result<Option<File>> {
    let host = PosixAbi::host().ok_or(Failure::Refused)?;
    let flags = host.encode_open(how) as i32;
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| Errno::INVAL)?;
    // SAFETY: `path` is zero-terminated; the mode is read only with `O_CREAT`.
    let fd = unsafe { host_open(path.as_ptr(), flags, mode) };

    if fd < 0 {
        return Err(errno(&io::Error::last_os_error()).into());
    }

    // SAFETY: `fd` was just opened here, and the file takes it over.
    Ok(Some(unsafe { File::from_raw_fd(fd) }))
}

/// `openat`: `open` of `path` under the open folder `dir`.
pub(super) fn open_under(dir: Fd, path: &Path, how: Open, mode: u32) -> Result<File> {
    let host = PosixAbi::host().ok_or(Failure::Refused)?;

    open_at(dir.0, path, host.encode_open(how) as i32, mode)
}

/// The metadata of `path` under the open folder `dir`, through a descriptor that reads nothing
/// (`O_PATH` on Linux, `O_EVTONLY` on macOS, where `O_SYMLINK` stops at a link).
pub(super) fn stat_under(dir: Fd, path: &Path, follow: bool) -> Result<records::FileStat> {
    let flags = if cfg!(target_os = "macos") {
        const O_EVTONLY: i32 = 0x8000;
        const O_SYMLINK: i32 = 0x20_0000;

        O_EVTONLY
            | if follow {
                0
            } else {
                O_SYMLINK
            }
    } else {
        const O_PATH: i32 = 0x20_0000;
        let host = PosixAbi::host().ok_or(Failure::Refused)?;
        let how = Open {
            no_follow: !follow,
            ..Open::default()
        };

        O_PATH | host.encode_open(how) as i32
    };
    let file = open_at(dir.0, path, flags, 0)?;
    let metadata = file.metadata().map_err(|e| errno(&e))?;

    Ok(file_stat(None, &metadata))
}

fn open_at(dir: i32, path: &Path, flags: i32, mode: u32) -> Result<File> {
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| Errno::INVAL)?;
    // SAFETY: `path` is zero-terminated; the mode is read only with `O_CREAT`.
    let fd = unsafe { host_openat(dir, path.as_ptr(), flags, mode) };

    if fd < 0 {
        return Err(errno(&io::Error::last_os_error()).into());
    }

    // SAFETY: `fd` was just opened here, and the file takes it over.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(super) fn file_stat(_path: Option<&Path>, metadata: &Metadata) -> records::FileStat {
    let birth = metadata
        .created()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |since| {
            (since.as_secs() as i64, since.subsec_nanos())
        });

    records::FileStat {
        dev: metadata.dev(),
        inode: metadata.ino(),
        mode: metadata.mode(),
        links: metadata.nlink(),
        uid: metadata.uid(),
        gid: metadata.gid(),
        rdev: metadata.rdev(),
        size: metadata.size(),
        blksize: metadata.blksize(),
        blocks: metadata.blocks(),
        times: [
            (metadata.atime(), metadata.atime_nsec() as u32),
            (metadata.mtime(), metadata.mtime_nsec() as u32),
            (metadata.ctime(), metadata.ctime_nsec() as u32),
            birth,
        ],
    }
}

pub(super) fn inode(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|metadata| metadata.ino())
}

pub(super) fn entry_name(entry: &DirEntry) -> Result<Vec<u8>> {
    Ok(entry.file_name().into_vec())
}

pub(super) fn entry_inode(entry: &DirEntry, _place: u64) -> u64 {
    entry.ino()
}

/// The `d_type` of a directory entry of type `kind`; the numbers are the same everywhere.
pub(super) fn entry_kind(kind: FileType) -> u8 {
    if kind.is_dir() {
        records::DT_DIR
    } else if kind.is_file() {
        records::DT_REG
    } else if kind.is_symlink() {
        records::DT_LNK
    } else if kind.is_fifo() {
        1
    } else if kind.is_char_device() {
        2
    } else if kind.is_block_device() {
        6
    } else if kind.is_socket() {
        12
    } else {
        0
    }
}

pub(super) fn make_directory(path: &Path, mode: u32) -> io::Result<()> {
    DirBuilder::new().mode(mode).create(path)
}

pub(super) fn unlink(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

pub(super) fn symbolic_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

pub(super) fn set_mode(path: &Path, mode: u32) -> Result<()> {
    std::fs::set_permissions(path, Permissions::from_mode(mode)).map_err(|e| errno(&e).into())
}

pub(super) fn set_descriptor_mode(file: &File, mode: u32) -> Result<()> {
    file.set_permissions(Permissions::from_mode(mode))
        .map_err(|e| errno(&e).into())
}

/// The owner of a file may set its times through any descriptor, a folder's too.
pub(super) fn open_for_times(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).open(path)
}

/// A program of another system asks its volumes through calls that are not answered here.
pub(super) fn volume(_path: &Path) -> Result<records::VolumeStat> {
    Err(Failure::Refused)
}
