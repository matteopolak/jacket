//! The file, stream and directory calls of a POSIX C library over the machine's own files, for a
//! host whose C library has no such calls (Windows). The stdlib's Linux and macOS file code makes
//! them: `File`, `File_Utilities` and `Extensions/File`.
//!
//! The program sees its own system: descriptors and `FILE *` handles, `errno` in Linux's numbers
//! (the caller renumbers them), `struct stat` and `struct dirent` of its ABI, `/` separators and
//! no translation of line ends. A drive's files are `/C:/...`, as the sandbox names them; `C:/...`
//! names them too.
use std::fs::{File, FileTimes, Metadata, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::fxhash::HashMap;
use crate::interp::errno::{EBADF, EEXIST, EINVAL, EISDIR, ENOENT, ENOTDIR, ENOTEMPTY, EPERM};
use crate::interp::foreign::reach::FileCall;
use crate::interp::globals::ZeroedBlock;
use crate::interp::posix::{PosixAbi, StatSyscall, records};
use crate::interp::sandbox::guest::{read_bytes, read_u8, read_uint, write_bytes, write_uint};
use crate::interp::sandbox::{from_windows, host_path};
use crate::interp::window::Window;

/// Errors, by Linux's numbers, beyond those `errno` names.
const EIO: u64 = 5;
const ELOOP: u64 = 40;
const EAGAIN: u64 = 11;
const EACCES: u64 = 13;
const EXDEV: u64 = 18;
const ENOSPC: u64 = 28;
const EROFS: u64 = 30;
const ERANGE: u64 = 34;

const S_IFDIR: u32 = 0o040_000;
const S_IFREG: u32 = 0o100_000;
const S_IFLNK: u32 = 0o120_000;

/// Not an `errno`: what was asked cannot be done faithfully here, so there is no answer and
/// the call is refused by name.
const REFUSED: u64 = u64::MAX;

/// How a call failed: what it returns, and `errno`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Failure {
    pub returns: u64,
    pub errno: u64,
}

type Outcome = Result<u64, Failure>;

/// The failure of a call that returns -1.
fn minus_one(errno: u64) -> Failure {
    Failure {
        returns: u64::MAX,
        errno,
    }
}

/// The failure of a call that returns a null pointer or a count of nothing.
fn zero(errno: u64) -> Failure {
    Failure {
        returns: 0,
        errno,
    }
}

fn errno_of(error: &io::Error) -> u64 {
    match error.kind() {
        ErrorKind::NotFound => ENOENT,
        ErrorKind::PermissionDenied => EACCES,
        ErrorKind::AlreadyExists => EEXIST,
        ErrorKind::DirectoryNotEmpty => ENOTEMPTY,
        ErrorKind::NotADirectory => ENOTDIR,
        ErrorKind::IsADirectory => EISDIR,
        ErrorKind::InvalidInput | ErrorKind::InvalidFilename => EINVAL,
        ErrorKind::CrossesDevices => EXDEV,
        ErrorKind::StorageFull => ENOSPC,
        ErrorKind::ReadOnlyFilesystem => EROFS,
        _ => EIO,
    }
}

/// One open file or folder: what a descriptor names, with a stream's state when it has one.
#[derive(Default)]
struct Descriptor {
    /// `None` for a folder, which can be opened to read but has no bytes.
    file: Option<File>,
    path: PathBuf,
    at_end: bool,
    failed: bool,
    /// The `FILE` handle over this descriptor, whose address is the block's.
    stream: Option<ZeroedBlock>,
}

struct Directory {
    entries: Vec<(String, u8)>,
    next: usize,
    /// The `dirent` `readdir` hands out.
    entry: ZeroedBlock,
}

#[derive(Default)]
pub(super) struct HostFiles {
    descriptors: HashMap<u64, Descriptor>,
    /// `FILE` handle address -> descriptor.
    streams: HashMap<u64, u64>,
    directories: HashMap<u64, (ZeroedBlock, Directory)>,
}

/// The zero-terminated text at `address`.
fn text(address: u64) -> Result<String, u64> {
    if address == 0 {
        return Err(EINVAL);
    }

    let mut bytes = Vec::new();
    let mut at = address;

    loop {
        match read_u8(at) {
            0 => break,
            byte => bytes.push(byte),
        }

        at += 1;
    }

    String::from_utf8(bytes).map_err(|_| EINVAL)
}

/// The machine's name for the path the program of `abi` wrote at `address`, which the call
/// makes a new file or folder of when `creates`.
fn path(abi: PosixAbi, address: u64, creates: bool) -> Result<PathBuf, u64> {
    let text = text(address)?;

    if text.is_empty() {
        return Err(ENOENT);
    }

    // `\` is a letter of a name to the program's system, and a separator to Windows.
    if cfg!(windows) && text.contains('\\') {
        return Err(REFUSED);
    }

    let path = host_path(&text).into_owned();

    check_path(abi, &path, creates)?;

    if text.ends_with('/') && path.is_file() {
        return Err(ENOTDIR);
    }

    Ok(path)
}

/// Refuses what the program's system and the machine would read differently in `path`: a name
/// under a file is `ENOTDIR`, a Linux name matches only in its own case, and a name Windows
/// gives another meaning has no answer.
fn check_path(abi: PosixAbi, path: &Path, creates: bool) -> Result<(), u64> {
    let mut so_far = PathBuf::new();
    let mut parts = path.components().peekable();

    while let Some(part) = parts.next() {
        so_far.push(part);

        let Component::Normal(name) = part else {
            continue;
        };
        let name = name.to_str().ok_or(EINVAL)?;

        if cfg!(windows) && is_windows_name(name) {
            return Err(REFUSED);
        }

        let Ok(metadata) = std::fs::metadata(&so_far) else {
            continue;
        };
        let last = parts.peek().is_none();

        // macOS volumes take a name in any case, as Windows does.
        if cfg!(windows) && !abi.darwin() && other_case(&so_far, name) {
            return Err(if creates && last {
                REFUSED
            } else {
                ENOENT
            });
        }

        if !last && !metadata.is_dir() {
            return Err(ENOTDIR);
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
fn program_path(path: &Path) -> Result<String, u64> {
    let text = path.to_str().ok_or(EINVAL)?;

    Ok(from_windows(text).unwrap_or_else(|| text.to_string()))
}

/// Zero-terminated `text` in memory the program releases with `free`: at `buffer`, which holds
/// `size` bytes, or in a block of its own when `buffer` is null.
fn give_text(text: &str, buffer: u64, size: u64) -> Result<u64, u64> {
    let length = text.len() as u64 + 1;
    let out = if buffer == 0 {
        c_allocate(length as usize)
    } else if size < length {
        return Err(ERANGE);
    } else {
        buffer
    };

    if out == 0 {
        return Err(ENOSPC);
    }

    write_bytes(out, text.as_bytes());
    write_uint(out + text.len() as u64, 1, 0);
    Ok(out)
}

/// A block of the C library, which the program's `free` releases; 0 when there is none.
#[allow(unsafe_code, reason = "calls the C library's allocator")]
fn c_allocate(size: usize) -> u64 {
    unsafe extern "C" {
        fn malloc(size: usize) -> *mut std::ffi::c_void;
    }

    // SAFETY: a new block of any size.
    unsafe { malloc(size) as u64 }
}

/// `metadata` of the file at `path` as `struct stat` holds it.
fn file_stat(path: &Path, metadata: &Metadata) -> records::FileStat {
    let kind = metadata.file_type();
    let (mode, size) = if kind.is_symlink() {
        (S_IFLNK | 0o777, metadata.len())
    } else if kind.is_dir() {
        (S_IFDIR | 0o755, 4096)
    } else if metadata.permissions().readonly() {
        (S_IFREG | 0o444, metadata.len())
    } else {
        (S_IFREG | 0o644, metadata.len())
    };
    let since = |time: io::Result<SystemTime>| {
        let time = time
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .unwrap_or_default();

        (time.as_secs() as i64, time.subsec_nanos())
    };
    let modified = since(metadata.modified());
    let (inode, links) = identity(path, metadata);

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
#[cfg(windows)]
#[allow(unsafe_code, reason = "asks Windows for the file's index")]
fn identity(path: &Path, metadata: &Metadata) -> (u64, u64) {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle,
    };

    // Folders open only with the first flag; the second asks about a link, not its file.
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;

    if metadata.file_type().is_symlink() {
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

#[cfg(not(windows))]
fn identity(_path: &Path, metadata: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;

    (metadata.ino(), metadata.nlink())
}

fn is_folder(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// Windows refuses to delete a read-only file; the program's system does not.
fn make_writable(path: &Path) -> io::Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }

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

fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        let from = link.parent().unwrap_or(Path::new("")).join(target);

        if is_folder(&from) {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link)
}

impl HostFiles {
    /// The open file of descriptor `number`, which `mmap` copies.
    #[cfg(windows)]
    pub(super) fn file(&self, number: u64) -> Option<&File> {
        self.descriptors.get(&number)?.file.as_ref()
    }

    fn add(&mut self, file: Option<File>, path: &Path) -> u64 {
        // 0 to 2 are the standard streams.
        let mut number = 3;

        while self.descriptors.contains_key(&number) {
            number += 1;
        }

        self.descriptors.insert(
            number,
            Descriptor {
                file,
                path: path.to_path_buf(),
                ..Descriptor::default()
            },
        );
        number
    }

    fn descriptor(&mut self, number: u64) -> Result<&mut Descriptor, u64> {
        self.descriptors.get_mut(&number).ok_or(EBADF)
    }

    fn stream(&mut self, handle: u64) -> Result<&mut Descriptor, u64> {
        let number = *self.streams.get(&handle).ok_or(EBADF)?;

        self.descriptor(number)
    }

    fn open_stream_over(&mut self, number: u64, window: Option<&Arc<Window>>) -> Result<u64, u64> {
        let block = ZeroedBlock::in_window(window, 16, 8).ok_or(ENOSPC)?;
        let handle = block.addr();

        self.descriptor(number)?.stream = Some(block);
        self.streams.insert(handle, number);
        Ok(handle)
    }

    fn close(&mut self, number: u64) -> Result<(), u64> {
        let descriptor = self.descriptors.remove(&number).ok_or(EBADF)?;

        if let Some(stream) = descriptor.stream {
            self.streams.remove(&stream.addr());
        }

        Ok(())
    }

    /// Open `path`; a folder opens only to be read, and has no bytes.
    fn open(&mut self, path: &Path, options: &OpenOptions, writes: bool) -> Result<u64, u64> {
        if is_folder(path) {
            return if writes {
                Err(EISDIR)
            } else {
                Ok(self.add(None, path))
            };
        }

        let file = options.open(path).map_err(|e| errno_of(&e))?;

        Ok(self.add(Some(file), path))
    }

    /// `fopen`'s modes: `r`, `w` or `a`, then `+`, `b`, `x` and `e`.
    fn fopen(&mut self, path: &Path, mode: &str) -> Result<u64, u64> {
        let update = mode.contains('+');
        let mut options = OpenOptions::new();

        match mode.chars().next() {
            Some('r') => options.read(true).write(update),
            Some('w') => options.write(true).read(update).create(true).truncate(true),
            Some('a') => options.append(true).read(update).create(true),
            _ => return Err(EINVAL),
        };

        if mode.contains('x') {
            options.create_new(true);
        }

        self.open(path, &options, update || !mode.starts_with('r'))
    }

    /// The bytes `count` asks for of descriptor `number`, written at `out`: fewer at the end.
    fn read(&mut self, number: u64, out: u64, count: u64) -> Result<u64, u64> {
        let descriptor = self.descriptor(number)?;
        let Some(file) = &mut descriptor.file else {
            descriptor.failed = true;
            return Err(EISDIR);
        };
        let mut done = 0;
        let mut chunk = [0u8; 16 * 1024];

        while done < count {
            let want = chunk.len().min((count - done) as usize);

            match file.read(&mut chunk[..want]) {
                Ok(0) => {
                    descriptor.at_end = true;
                    break;
                }
                Ok(got) => {
                    write_bytes(out + done, &chunk[..got]);
                    done += got as u64;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    descriptor.failed = true;
                    // Reading a file opened only to write.
                    return Err(match error.kind() {
                        ErrorKind::PermissionDenied => EBADF,
                        _ => errno_of(&error),
                    });
                }
            }
        }

        Ok(done)
    }

    pub(super) fn write(&mut self, number: u64, from: u64, count: u64) -> Result<u64, u64> {
        let descriptor = self.descriptor(number)?;
        let Some(file) = &mut descriptor.file else {
            descriptor.failed = true;
            return Err(EBADF);
        };
        let bytes = read_bytes(from, count as usize);

        if let Err(error) = file.write_all(&bytes) {
            descriptor.failed = true;
            return Err(match error.kind() {
                ErrorKind::PermissionDenied => EBADF,
                _ => errno_of(&error),
            });
        }

        Ok(count)
    }

    fn seek(&mut self, number: u64, offset: u64, whence: u64) -> Result<u64, u64> {
        let descriptor = self.descriptor(number)?;
        let offset = offset as i64;
        let to = match whence as u32 {
            0 => SeekFrom::Start(u64::try_from(offset).map_err(|_| EINVAL)?),
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => return Err(EINVAL),
        };
        let file = descriptor.file.as_mut().ok_or(EISDIR)?;
        let position = file.seek(to).map_err(|e| errno_of(&e))?;

        descriptor.at_end = false;
        Ok(position)
    }

    fn stat(abi: PosixAbi, path: &Path, follow: bool, out: u64) -> Result<u64, u64> {
        let metadata = if follow {
            std::fs::metadata(path)
        } else {
            std::fs::symlink_metadata(path)
        }
        .map_err(|e| errno_of(&e))?;

        records::fill_stat(abi, out, &file_stat(path, &metadata));
        Ok(0)
    }

    fn fstat(&mut self, abi: PosixAbi, number: u64, out: u64) -> Result<u64, u64> {
        let descriptor = self.descriptor(number)?;
        let metadata = match &descriptor.file {
            Some(file) => file.metadata().map_err(|e| errno_of(&e))?,
            None => return Err(EBADF),
        };

        records::fill_stat(abi, out, &file_stat(&descriptor.path, &metadata));
        Ok(0)
    }

    fn open_directory(&mut self, path: &Path, window: Option<&Arc<Window>>) -> Result<u64, u64> {
        let list = std::fs::read_dir(path).map_err(|e| errno_of(&e))?;
        let mut entries = vec![
            (".".to_string(), records::DT_DIR),
            ("..".to_string(), records::DT_DIR),
        ];

        for entry in list {
            let entry = entry.map_err(|e| errno_of(&e))?;
            let kind = entry.file_type().map_err(|e| errno_of(&e))?;
            // `DT_LNK`; a name that is not Unicode cannot be written to the program.
            let kind = if kind.is_symlink() {
                10
            } else if kind.is_dir() {
                records::DT_DIR
            } else {
                records::DT_REG
            };

            entries.push((entry.file_name().into_string().map_err(|_| EINVAL)?, kind));
        }

        let handle = ZeroedBlock::in_window(window, 16, 8).ok_or(ENOSPC)?;
        let entry = ZeroedBlock::in_window(window, 1048, 8).ok_or(ENOSPC)?;
        let address = handle.addr();

        self.directories.insert(
            address,
            (
                handle,
                Directory {
                    entries,
                    next: 0,
                    entry,
                },
            ),
        );
        Ok(address)
    }

    fn read_directory(&mut self, abi: PosixAbi, handle: u64) -> Result<u64, u64> {
        let (_, directory) = self.directories.get_mut(&handle).ok_or(EBADF)?;
        let Some((name, kind)) = directory.entries.get(directory.next) else {
            return Ok(0);
        };

        directory.next += 1;

        let entry = directory.entry.addr();

        records::fill_dirent(
            abi,
            entry,
            &records::DirEntry {
                inode: directory.next as u64,
                next: directory.next as u64,
                kind: *kind,
                name: name.as_bytes(),
            },
        );
        Ok(entry)
    }

    /// `utimensat`: the access and modification times of the two `struct timespec`s at `times`,
    /// or now.
    fn set_times(abi: PosixAbi, path: &Path, times: u64) -> Result<u64, u64> {
        let (now_mark, omit) = abi.utime_now_and_omit();
        let now = SystemTime::now();
        let time = |index: u64| -> Result<Option<SystemTime>, u64> {
            if times == 0 {
                return Ok(Some(now));
            }

            let seconds = read_uint(times + 16 * index, 8);
            let nanos = read_uint(times + 16 * index + 8, 8) as i64;

            if nanos == now_mark {
                return Ok(Some(now));
            }

            if nanos == omit {
                return Ok(None);
            }

            let nanos = u32::try_from(nanos)
                .ok()
                .filter(|&nanos| nanos < 1_000_000_000)
                .ok_or(EINVAL)?;

            Ok(Some(UNIX_EPOCH + Duration::new(seconds, nanos)))
        };
        let mut set = FileTimes::new();

        if let Some(accessed) = time(0)? {
            set = set.set_accessed(accessed);
        }

        if let Some(modified) = time(1)? {
            set = set.set_modified(modified);
        }

        OpenOptions::new()
            .write(true)
            .open(path)
            .and_then(|file| file.set_times(set))
            .map_err(|e| errno_of(&e))?;
        Ok(0)
    }

    /// `flock`: `LOCK_SH`, `LOCK_EX` or `LOCK_UN`, with `LOCK_NB` not to wait.
    fn lock(&mut self, number: u64, operation: u64) -> Result<u64, u64> {
        let file = self.descriptor(number)?.file.as_ref().ok_or(EBADF)?;
        let wait = operation & 4 == 0;
        let tried = |result: Result<(), TryLockError>| match result {
            Ok(()) => Ok(()),
            Err(TryLockError::WouldBlock) => Err(EAGAIN),
            Err(TryLockError::Error(error)) => Err(errno_of(&error)),
        };

        match operation & !4 {
            1 if wait => file.lock_shared().map_err(|e| errno_of(&e))?,
            2 if wait => file.lock().map_err(|e| errno_of(&e))?,
            1 => tried(file.try_lock_shared())?,
            2 => tried(file.try_lock())?,
            // Unlocking a file that holds no lock is no error on the program's system.
            8 => {
                let _ = file.unlock();
            }
            _ => return Err(EINVAL),
        }

        Ok(0)
    }

    /// Answer `call` of a program of `abi` with the arguments `args`, its memory reached through
    /// `guest`. `None` when there is no answer for these arguments.
    pub(super) fn answer(
        &mut self,
        abi: PosixAbi,
        window: Option<&Arc<Window>>,
        call: FileCall,
        args: &[u64],
    ) -> Option<Outcome> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let done = |result: Result<(), u64>| result.map(|()| 0).map_err(minus_one);

        // A block `give_text` makes is the C library's own, outside a program's 32-bit window.
        if window.is_some() && matches!(call, FileCall::RealPath | FileCall::WorkingDirectory) {
            return None;
        }

        let outcome = match call {
            FileCall::StreamOpen => text(arg(1))
                .and_then(|mode| {
                    let path = path(abi, arg(0), !mode.starts_with('r'))?;

                    self.fopen(&path, &mode)
                })
                .and_then(|number| self.open_stream_over(number, window))
                .map_err(zero),
            FileCall::StreamOverDescriptor => self.open_stream_over(arg(0), window).map_err(zero),
            FileCall::StreamClose => {
                let number = self.streams.get(&arg(0)).copied();

                done(number.ok_or(EBADF).and_then(|number| self.close(number)))
            }
            FileCall::StreamRead | FileCall::StreamWrite => {
                let (size, items) = (arg(1), arg(2));
                let number = self.streams.get(&arg(3)).copied().ok_or(EBADF);
                let Some(bytes) = size.checked_mul(items) else {
                    return Some(Err(zero(EINVAL)));
                };

                number
                    .and_then(|number| {
                        if call == FileCall::StreamRead {
                            self.read(number, arg(0), bytes)
                        } else {
                            self.write(number, arg(0), bytes)
                        }
                    })
                    .map(|moved| moved.checked_div(size).unwrap_or(0))
                    .map_err(zero)
            }
            // Writes go to the file at once.
            FileCall::StreamFlush => {
                if arg(0) == 0 {
                    Ok(0)
                } else {
                    done(self.stream(arg(0)).map(|_| ()))
                }
            }
            FileCall::StreamFailed => self
                .stream(arg(0))
                .map(|stream| u64::from(stream.failed))
                .map_err(zero),
            FileCall::StreamAtEnd => self
                .stream(arg(0))
                .map(|stream| u64::from(stream.at_end))
                .map_err(zero),
            FileCall::StreamSeek => {
                let number = self.streams.get(&arg(0)).copied().ok_or(EBADF);

                done(number.and_then(|number| self.seek(number, arg(1), arg(2)).map(|_| ())))
            }
            FileCall::StreamTell => {
                let number = self.streams.get(&arg(0)).copied().ok_or(EBADF);

                number
                    .and_then(|number| self.seek(number, 0, 1))
                    .map_err(minus_one)
            }
            FileCall::StreamDescriptor => self
                .streams
                .get(&arg(0))
                .copied()
                .ok_or_else(|| minus_one(EBADF)),
            FileCall::Open => {
                let (open, rest) = abi.decode_open(arg(1));

                if rest != 0 {
                    return None;
                }

                path(abi, arg(0), open.create)
                    .and_then(|path| {
                        if open.no_follow && path.is_symlink() {
                            return Err(ELOOP);
                        }

                        if open.directory && !is_folder(&path) {
                            return Err(if path.exists() {
                                ENOTDIR
                            } else {
                                ENOENT
                            });
                        }

                        let made = open.create && !path.exists();
                        let mut options = OpenOptions::new();

                        options
                            .read(open.read)
                            .write(open.write)
                            .append(open.append)
                            .truncate(open.truncate)
                            .create(open.create)
                            .create_new(open.create && open.exclusive);

                        let number = self.open(&path, &options, open.write)?;

                        // A file made without the owner's write bit is read-only from now on.
                        if made && arg(2) & 0o200 == 0 {
                            set_read_only(&path).map_err(|e| errno_of(&e))?;
                        }

                        Ok(number)
                    })
                    .map_err(minus_one)
            }
            FileCall::Close => done(self.close(arg(0))),
            FileCall::Read => self.read(arg(0), arg(1), arg(2)).map_err(minus_one),
            FileCall::Seek => self.seek(arg(0), arg(1), arg(2)).map_err(minus_one),
            FileCall::Sync => done(
                self.descriptor(arg(0))
                    .and_then(|d| d.file.as_ref().ok_or(EINVAL))
                    .and_then(|file| file.sync_all().map_err(|e| errno_of(&e))),
            ),
            FileCall::Truncate => done(
                self.descriptor(arg(0))
                    .and_then(|d| d.file.as_ref().ok_or(EINVAL))
                    .and_then(|file| file.set_len(arg(1)).map_err(|e| errno_of(&e))),
            ),
            FileCall::Lock => self.lock(arg(0), arg(1)).map_err(minus_one),
            FileCall::Stat => path(abi, arg(0), false)
                .and_then(|path| Self::stat(abi, &path, true, arg(1)))
                .map_err(minus_one),
            FileCall::LinkStat => path(abi, arg(0), false)
                .and_then(|path| Self::stat(abi, &path, false, arg(1)))
                .map_err(minus_one),
            FileCall::DescriptorStat => self.fstat(abi, arg(0), arg(1)).map_err(minus_one),
            // The stdlib reaches `struct stat` this way on arm64.
            FileCall::SystemCall => {
                let (stat, rest) = (abi.stat_syscall(arg(0))?, [arg(1), arg(2), arg(3), arg(4)]);
                let working_directory =
                    |directory: u64| directory as i32 == abi.at_working_directory() as i32;

                match stat {
                    StatSyscall::Stat => self.answer(abi, window, FileCall::Stat, &rest)?,
                    StatSyscall::Lstat => self.answer(abi, window, FileCall::LinkStat, &rest)?,
                    StatSyscall::Fstat => {
                        self.answer(abi, window, FileCall::DescriptorStat, &rest)?
                    }
                    StatSyscall::Fstatat if working_directory(rest[0]) => {
                        let follow = rest[3] & abi.at_no_follow() == 0;

                        path(abi, rest[1], false)
                            .and_then(|path| Self::stat(abi, &path, follow, rest[2]))
                            .map_err(minus_one)
                    }
                    StatSyscall::Fstatat => return None,
                }
            }
            FileCall::MakeDirectory => done(
                path(abi, arg(0), true)
                    .and_then(|path| std::fs::create_dir(path).map_err(|e| errno_of(&e))),
            ),
            FileCall::RemoveDirectory => done(path(abi, arg(0), false).and_then(|path| {
                let metadata = std::fs::symlink_metadata(&path).map_err(|e| errno_of(&e))?;

                if !metadata.is_dir() {
                    return Err(ENOTDIR);
                }

                std::fs::remove_dir(&path).map_err(|e| errno_of(&e))
            })),
            FileCall::Unlink => done(path(abi, arg(0), false).and_then(|path| {
                let metadata = std::fs::symlink_metadata(&path).map_err(|e| errno_of(&e))?;

                if metadata.is_dir() {
                    return Err(if abi.darwin() {
                        EPERM
                    } else {
                        EISDIR
                    });
                }

                make_writable(&path)
                    .and_then(|()| std::fs::remove_file(&path))
                    .map_err(|e| errno_of(&e))
            })),
            FileCall::Remove => {
                let folder = path(abi, arg(0), false).is_ok_and(|p| {
                    std::fs::symlink_metadata(p).is_ok_and(|metadata| metadata.is_dir())
                });
                let call = if folder {
                    FileCall::RemoveDirectory
                } else {
                    FileCall::Unlink
                };

                self.answer(abi, window, call, args)?
            }
            FileCall::Rename => done(path(abi, arg(0), false).and_then(|from| {
                std::fs::rename(from, path(abi, arg(1), true)?).map_err(|e| errno_of(&e))
            })),
            FileCall::Link => done(path(abi, arg(0), false).and_then(|from| {
                std::fs::hard_link(from, path(abi, arg(1), true)?).map_err(|e| errno_of(&e))
            })),
            // The link holds the text as written, so its target is not looked up.
            FileCall::SymbolicLink => done(text(arg(0)).and_then(|target| {
                symlink(&host_path(&target), &path(abi, arg(1), true)?).map_err(|e| errno_of(&e))
            })),
            FileCall::ReadLink => path(abi, arg(0), false)
                .and_then(|link| {
                    let target = std::fs::read_link(&link).map_err(|e| match e.kind() {
                        ErrorKind::NotFound => ENOENT,
                        _ => EINVAL,
                    })?;
                    let target = target.to_str().ok_or(EINVAL)?.replace('\\', "/");
                    let length = target.len().min(arg(2) as usize);

                    write_bytes(arg(1), &target.as_bytes()[..length]);
                    Ok(length as u64)
                })
                .map_err(minus_one),
            // Windows has one permission a program can set, whether a file is read-only: the
            // modes `stat` reports back are answered, and no others.
            FileCall::ChangeMode => done(path(abi, arg(0), false).and_then(|path| {
                let folder = std::fs::metadata(&path).map_err(|e| errno_of(&e))?.is_dir();

                match (folder, arg(1) & 0o7777) {
                    (true, 0o755) => Ok(()),
                    (false, 0o644) => make_writable(&path).map_err(|e| errno_of(&e)),
                    (false, 0o444) => set_read_only(&path).map_err(|e| errno_of(&e)),
                    _ => Err(REFUSED),
                }
            })),
            FileCall::SetTimes => {
                if arg(0) as i32 != abi.at_working_directory() as i32 || arg(3) != 0 {
                    return None;
                }

                path(abi, arg(1), false)
                    .and_then(|path| Self::set_times(abi, &path, arg(2)))
                    .map_err(minus_one)
            }
            FileCall::ChangeDirectory => done(
                path(abi, arg(0), false)
                    .and_then(|path| std::env::set_current_dir(path).map_err(|e| errno_of(&e))),
            ),
            FileCall::WorkingDirectory => std::env::current_dir()
                .map_err(|e| errno_of(&e))
                .and_then(|folder| program_path(&folder))
                .and_then(|folder| give_text(&folder, arg(0), arg(1)))
                .map_err(zero),
            FileCall::RealPath => path(abi, arg(0), false)
                .and_then(|path| std::fs::canonicalize(path).map_err(|e| errno_of(&e)))
                .and_then(|full| program_path(&full))
                // The caller's buffer holds `PATH_MAX` bytes.
                .and_then(|full| give_text(&full, arg(1), 4096))
                .map_err(zero),
            FileCall::OpenDirectory => path(abi, arg(0), false)
                .and_then(|path| self.open_directory(&path, window))
                .map_err(zero),
            FileCall::ReadDirectory => self.read_directory(abi, arg(0)).map_err(zero),
            FileCall::CloseDirectory => {
                done(self.directories.remove(&arg(0)).map(|_| ()).ok_or(EBADF))
            }
        };

        match outcome {
            Err(Failure {
                errno: REFUSED, ..
            }) => None,
            outcome => Some(outcome),
        }
    }
}

#[cfg(test)]
mod tests;
