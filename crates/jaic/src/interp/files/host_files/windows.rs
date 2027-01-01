//! A Windows machine's files, for a program of Linux or macOS.
//!
//! The program sees its own system: `/` separators and no translation of line ends. A drive's
//! files are `/C:/...`, as the sandbox names them; `C:/...` names them too. Where Windows would
//! read a name, a mode or a link differently from the program's system, there is no answer.
#![allow(
    unsafe_code,
    reason = "asks Windows for a file's index and a volume's space"
)]
use std::fs::{DirEntry, File, FileType, Metadata, OpenOptions};
use std::io::{self, ErrorKind};
use std::marker::PhantomData;
use std::ops::Deref;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    GetDiskFreeSpaceExW, GetFileInformationByHandle,
};

use super::super::super::posix::{Open, records};
use super::super::super::sandbox::{from_windows, host_path};
use super::super::{Errno, Failure, Result};

/// An open file of the machine's.
pub(in crate::interp) enum Borrowed<'a> {
    Ours(&'a File),
    #[allow(dead_code, reason = "a Windows program's descriptors are all ours")]
    Theirs(PhantomData<&'a File>),
}

impl Deref for Borrowed<'_> {
    type Target = File;

    fn deref(&self) -> &File {
        match self {
            Borrowed::Ours(file) => file,
            Borrowed::Theirs(_) => unreachable!("no descriptor is borrowed on Windows"),
        }
    }
}

/// The C library here has none of the program's descriptors.
pub(super) fn borrow<'a>(_number: i32) -> Option<Borrowed<'a>> {
    None
}

/// Descriptors are numbered here: the lowest free one.
pub(super) fn number(_file: &File, free: i32) -> i32 {
    free
}

pub(super) fn errno(error: &io::Error) -> Errno {
    match error.kind() {
        ErrorKind::NotFound => Errno::NOENT,
        ErrorKind::PermissionDenied => Errno::ACCES,
        ErrorKind::AlreadyExists => Errno::EXIST,
        ErrorKind::DirectoryNotEmpty => Errno::NOTEMPTY,
        ErrorKind::NotADirectory => Errno::NOTDIR,
        ErrorKind::IsADirectory => Errno::ISDIR,
        ErrorKind::InvalidInput | ErrorKind::InvalidFilename => Errno::INVAL,
        ErrorKind::CrossesDevices => Errno::XDEV,
        ErrorKind::StorageFull => Errno::NOSPC,
        ErrorKind::ReadOnlyFilesystem => Errno::ROFS,
        _ => Errno::IO,
    }
}

/// The machine's name for the path the program wrote.
pub(super) fn name(path: &[u8], case_sensitive: bool, creates: bool) -> Result<PathBuf> {
    let text = std::str::from_utf8(path).map_err(|_| Errno::INVAL)?;

    if text.is_empty() {
        return Err(Errno::NOENT.into());
    }

    // `\` is a letter of a name to the program's system, and a separator to Windows.
    if text.contains('\\') {
        return Err(Failure::Refused);
    }

    let path = host_path(text).into_owned();

    check_name(&path, case_sensitive, creates)?;

    if text.ends_with('/') && path.is_file() {
        return Err(Errno::NOTDIR.into());
    }

    Ok(path)
}

/// Refuses what the program's system and the machine would read differently in `path`: a name
/// under a file is `ENOTDIR`, a Linux name matches only in its own case, and a name Windows
/// gives another meaning has no answer.
fn check_name(path: &Path, case_sensitive: bool, creates: bool) -> Result<()> {
    let mut so_far = PathBuf::new();
    let mut parts = path.components().peekable();

    while let Some(part) = parts.next() {
        so_far.push(part);

        let Component::Normal(name) = part else {
            continue;
        };
        let name = name.to_str().ok_or(Errno::INVAL)?;

        if is_windows_name(name) {
            return Err(Failure::Refused);
        }

        let Ok(metadata) = std::fs::metadata(&so_far) else {
            continue;
        };
        let last = parts.peek().is_none();

        // macOS volumes take a name in any case, as Windows does.
        if case_sensitive && other_case(&so_far, name) {
            return Err(if creates && last {
                Failure::Refused
            } else {
                Errno::NOENT.into()
            });
        }

        if !last && !metadata.is_dir() {
            return Err(Errno::NOTDIR.into());
        }
    }

    Ok(())
}

/// Whether Windows reads `name` as something other than a file of that name.
fn is_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let numbered = |device: &str| {
        stem.strip_prefix(device)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };

    name.ends_with(['.', ' '])
        || name.contains(['<', '>', ':', '"', '|', '?', '*'])
        || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT")
}

/// Whether the folder of `path` lists `name` in another case only. A name it does not list in
/// any case, such as a short one, is Windows's own alias of a file.
fn other_case(path: &Path, name: &str) -> bool {
    let Some(Ok(entries)) = path.parent().map(std::fs::read_dir) else {
        return false;
    };
    let (mut written, mut folded) = (false, false);

    for entry in entries.flatten() {
        let listed = entry.file_name();

        written |= listed == name;
        folded |= listed.to_string_lossy().to_lowercase() == name.to_lowercase();
    }

    folded && !written
}

/// The program's name for the machine's absolute path `path`.
pub(super) fn program_path(path: &Path) -> Result<Vec<u8>> {
    let text = path.to_str().ok_or(Errno::INVAL)?;

    Ok(from_windows(text)
        .unwrap_or_else(|| text.to_string())
        .into_bytes())
}

pub(super) fn link_target(target: &[u8]) -> Result<PathBuf> {
    let text = std::str::from_utf8(target).map_err(|_| Errno::INVAL)?;

    Ok(host_path(text).into_owned())
}

pub(super) fn link_text(target: &Path) -> Result<Vec<u8>> {
    let text = target.to_str().ok_or(Errno::INVAL)?;

    Ok(text.replace('\\', "/").into_bytes())
}

/// Opens `path`; a folder opens only to be read, and has no bytes. A file made without the
/// owner's write bit is read-only from then on.
pub(super) fn open(path: &Path, how: Open, mode: u32) -> Result<Option<File>> {
    if how.no_follow && path.is_symlink() {
        return Err(Errno::LOOP.into());
    }

    if is_folder(path) {
        return if how.create && how.exclusive {
            Err(Errno::EXIST.into())
        } else if how.write || how.create {
            Err(Errno::ISDIR.into())
        } else {
            Ok(None)
        };
    }

    if how.directory {
        return Err(if path.exists() {
            Errno::NOTDIR.into()
        } else {
            Errno::NOENT.into()
        });
    }

    let failed = |error: io::Error| Failure::Errno(errno(&error));
    let made = how.create && !path.exists();

    // Making a file takes no right to write to it on the program's system, but Windows asks for
    // one: that is done through a handle of its own.
    if made && !how.write {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(failed)?;
    }

    let file = OpenOptions::new()
        .read(how.read || !how.write)
        .write(how.write && !how.append)
        .append(how.append)
        .create(how.create && how.write)
        .create_new(how.create && how.exclusive && how.write)
        .truncate(how.truncate && how.write && !how.append)
        .open(path)
        .map_err(failed)?;

    if how.truncate && how.append {
        file.set_len(0).map_err(failed)?;
    }

    if made && mode & 0o200 == 0 {
        set_read_only(path).map_err(failed)?;
    }

    Ok(Some(file))
}

fn is_folder(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// Windows has no call that opens a name under an open folder, as `openat` does.
pub(super) fn open_under(_dir: super::Fd, _path: &Path, _how: Open, _mode: u32) -> Result<File> {
    Err(Failure::Refused)
}

pub(super) fn stat_under(
    _dir: super::Fd,
    _path: &Path,
    _follow: bool,
) -> Result<records::FileStat> {
    Err(Failure::Refused)
}

/// `metadata` of the file at `path` as `struct stat` holds it.
pub(super) fn file_stat(path: Option<&Path>, metadata: &Metadata) -> records::FileStat {
    let kind = metadata.file_type();
    let (mode, size) = if kind.is_symlink() {
        (records::S_IFLNK | 0o777, metadata.len())
    } else if kind.is_dir() {
        (records::S_IFDIR | 0o755, 4096)
    } else if metadata.permissions().readonly() {
        (records::S_IFREG | 0o444, metadata.len())
    } else {
        (records::S_IFREG | 0o644, metadata.len())
    };
    let since = |time: io::Result<SystemTime>| {
        let time = time
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .unwrap_or_default();

        (time.as_secs() as i64, time.subsec_nanos())
    };
    let modified = since(metadata.modified());
    let (inode, links) = path.map_or((0, 1), |path| identity(path, metadata.file_type()));

    records::FileStat {
        dev: 1,
        inode,
        mode,
        links,
        uid: 0,
        gid: 0,
        rdev: 0,
        size,
        blksize: 4096,
        blocks: size.div_ceil(512),
        times: [
            since(metadata.accessed()),
            modified,
            modified,
            since(metadata.created()),
        ],
    }
}

/// The file's number on its volume and how many names it has.
fn identity(path: &Path, kind: FileType) -> (u64, u64) {
    // Folders open only with the first flag; the second asks about a link, not its file.
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;

    if kind.is_symlink() {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }

    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags(flags)
        .open(path);
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open handle and a record of the type the call fills.
    let told = file.is_ok_and(|file| unsafe {
        GetFileInformationByHandle(file.as_raw_handle(), &raw mut information) != 0
    });

    if !told {
        return (0, 1);
    }

    (
        u64::from(information.nFileIndexHigh) << 32 | u64::from(information.nFileIndexLow),
        u64::from(information.nNumberOfLinks),
    )
}

pub(super) fn inode(_path: &Path) -> Option<u64> {
    None
}

/// A name that is not Unicode cannot be written to the program.
pub(super) fn entry_name(entry: &DirEntry) -> Result<Vec<u8>> {
    let name = entry.file_name().into_string().map_err(|_| Errno::INVAL)?;

    Ok(name.into_bytes())
}

/// A folder's listing numbers its entries by their places.
pub(super) fn entry_inode(_entry: &DirEntry, place: u64) -> u64 {
    place
}

pub(super) fn entry_kind(kind: FileType) -> u8 {
    if kind.is_symlink() {
        records::DT_LNK
    } else if kind.is_dir() {
        records::DT_DIR
    } else {
        records::DT_REG
    }
}

pub(super) fn make_directory(path: &Path, _mode: u32) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// Windows refuses to delete a read-only file; the program's system does not.
fn make_writable(path: &Path) -> io::Result<()> {
    let mut permissions = std::fs::symlink_metadata(path)?.permissions();

    if permissions.readonly() {
        #[allow(clippy::permissions_set_readonly_false, reason = "Windows only")]
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions)?;
    }

    Ok(())
}

fn set_read_only(path: &Path) -> io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();

    permissions.set_readonly(true);
    std::fs::set_permissions(path, permissions)
}

pub(super) fn unlink(path: &Path) -> io::Result<()> {
    make_writable(path)?;
    std::fs::remove_file(path)
}

pub(super) fn symbolic_link(target: &Path, link: &Path) -> io::Result<()> {
    let from = link.parent().unwrap_or(Path::new("")).join(target);

    if is_folder(&from) {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// Windows has one permission a program can set, whether a file is read-only: the modes `stat`
/// reports back are answered, and no others.
pub(super) fn set_mode(path: &Path, mode: u32) -> Result<()> {
    let failed = |error: io::Error| Failure::Errno(errno(&error));
    let folder = std::fs::metadata(path).map_err(failed)?.is_dir();

    match (folder, mode) {
        (true, 0o755) => Ok(()),
        (false, 0o644) => make_writable(path).map_err(failed),
        (false, 0o444) => set_read_only(path).map_err(failed),
        _ => Err(Failure::Refused),
    }
}

pub(super) fn set_descriptor_mode(_file: &File, _mode: u32) -> Result<()> {
    Err(Failure::Refused)
}

pub(super) fn open_for_times(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).open(path)
}

/// What Windows says of the volume holding `path`.
pub(super) fn volume(path: &Path) -> Result<records::VolumeStat> {
    const BLOCK: u64 = 4096;

    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut available, mut total, mut free) = (0, 0, 0);

    // SAFETY: a zero-terminated path and three counts.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &raw mut available,
            &raw mut total,
            &raw mut free,
        )
    } == 0
    {
        return Err(Errno::NOENT.into());
    }

    Ok(records::VolumeStat {
        block_size: BLOCK,
        blocks: total / BLOCK,
        free: free / BLOCK,
        available: available / BLOCK,
        // Windows counts no files.
        files: 0,
        files_free: 0,
        name_max: 255,
    })
}
