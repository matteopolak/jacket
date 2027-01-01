//! Shared Win32 file, path, text and time calls for sandbox and native cross evaluation.
#![allow(
    clippy::disallowed_methods,
    reason = "Win32 records and wide strings are little-endian on every Windows target"
)]
use super::files::{self, Errno, Failure, Fd, Files, Whence};
use super::globals::ZeroedBlock;
use super::posix::{Open, records};
use super::sandbox::guest::{
    fill, read_bytes, read_u8, write_bytes, write_u32, write_u64, write_units,
};
use super::sandbox::symbols::WinFn;
use super::sandbox::{absolute, join};
use super::windows_memory::VirtualMemory;
use crate::fxhash::HashMap;
use crate::interp::windows_types::{Handle, WinError};
use crate::interp::word_or_zero;

/// What a Win32 call needs of the machine or sandbox it is answered by.
pub(super) trait WindowsBackend {
    type Files: Files;

    fn files(&mut self) -> &mut Self::Files;
    fn write(&mut self, bytes: &[u8], stderr: bool);
    fn wall_ns(&mut self) -> u64;
    fn monotonic_ns(&mut self) -> u64;

    /// How many seconds local time is ahead of UTC at `seconds` since 1970.
    fn utc_offset(&mut self, seconds: i64) -> i64;

    /// The program's environment variable `name`.
    fn variable(&mut self, name: &str) -> Option<String>;

    /// `len` bytes from a secure random source, when this backend has one.
    fn random(&mut self, len: usize) -> Option<Vec<u8>>;
}

/// A file's attributes, size and times as Win32 records hold them: times in 100 ns since 1601.
struct FileDetails {
    attributes: u32,
    size: u64,
    created: u64,
    accessed: u64,
    written: u64,
    identity: [u64; 3],
}

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

impl From<&records::FileStat> for FileDetails {
    fn from(file: &records::FileStat) -> FileDetails {
        let folder = file.mode & records::S_IFMT == records::S_IFDIR;
        let ticks = |(seconds, nanos): (i64, u32)| {
            (seconds as u64)
                .saturating_mul(10_000_000)
                .saturating_add(u64::from(nanos / 100))
                .saturating_add(116_444_736_000_000_000)
        };
        let [accessed, written, _, created] = file.times;
        // A system with no time of creation reports the time of the last write.
        let created = if created == (0, 0) {
            written
        } else {
            created
        };

        FileDetails {
            attributes: if folder {
                FILE_ATTRIBUTE_DIRECTORY
            } else {
                FILE_ATTRIBUTE_NORMAL
            },
            size: if folder {
                0
            } else {
                file.size
            },
            created: ticks(created),
            accessed: ticks(accessed),
            written: ticks(written),
            identity: [file.dev, file.inode, 0],
        }
    }
}

/// `SetEndOfFile`: the file ends where the next write would go.
fn cut_at_position(files: &mut impl Files, fd: Fd) -> files::Result<()> {
    let position = files.seek(fd, 0, Whence::Current)?;

    files.set_length(fd, position as i64)
}

/// The full name of the file open as `fd`, with every link followed.
fn final_path(files: &mut impl Files, fd: Fd) -> Option<String> {
    let path = files.descriptor_path(fd).ok()?;
    let real = files.real_path(&path).ok()?;

    Some(String::from_utf8_lossy(&real).into_owned())
}

fn details(files: &mut impl Files, path: &str) -> Option<FileDetails> {
    let mut details = FileDetails::from(&files.stat(path.as_bytes(), true).ok()?);
    let named = files.stat(path.as_bytes(), false).ok()?;

    if named.mode & records::S_IFMT == records::S_IFLNK {
        details.attributes |= FILE_ATTRIBUTE_REPARSE_POINT;
    }

    Some(details)
}

fn is_dir(files: &mut impl Files, path: &str) -> bool {
    files
        .stat(path.as_bytes(), true)
        .is_ok_and(|file| file.mode & records::S_IFMT == records::S_IFDIR)
}

fn exists_file(files: &mut impl Files, path: &str) -> bool {
    files
        .stat(path.as_bytes(), true)
        .is_ok_and(|file| file.mode & records::S_IFMT == records::S_IFREG)
}

/// The working directory, or the root where there is none.
fn cwd(files: &mut impl Files) -> String {
    files.working_directory().map_or_else(
        |_| "/".into(),
        |path| String::from_utf8_lossy(&path).into_owned(),
    )
}

/// The names in the directory `path`, in order, and whether each is a directory's.
fn list(files: &mut impl Files, path: &str) -> Vec<(String, bool)> {
    let mut entries: Vec<(String, bool)> = files
        .read_directory(path.as_bytes())
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.name != b"." && entry.name != b"..")
        .map(|entry| {
            let name = String::from_utf8_lossy(&entry.name).into_owned();
            let folder = match entry.kind {
                records::DT_LNK => is_dir(files, &join(path, &name)),
                kind => kind == records::DT_DIR,
            };

            (name, folder)
        })
        .collect();

    entries.sort();
    entries
}

/// Every byte of the file open as `fd`, whose position stays.
fn contents(files: &mut impl Files, fd: Fd) -> Option<Vec<u8>> {
    let length = usize::try_from(files.descriptor_stat(fd).ok()?.size).ok()?;
    let position = files.seek(fd, 0, Whence::Current).ok()?;

    files.seek(fd, 0, Whence::Start).ok()?;

    let mut bytes = vec![0; length];
    let mut done = 0;

    while done < length {
        match files.read(fd, &mut bytes[done..]).ok()? {
            0 => break,
            got => done += got,
        }
    }

    files.seek(fd, position as i64, Whence::Start).ok()?;
    bytes.truncate(done);
    Some(bytes)
}

/// Copies the file `from` over `to`.
fn copy_file(files: &mut impl Files, from: &str, to: &str) -> files::Result<()> {
    let open = Open {
        read: true,
        ..Open::default()
    };
    let source = files.open(from.as_bytes(), open, 0)?;
    let bytes = contents(files, source);

    files.close(source)?;

    let bytes = bytes.ok_or(Errno::IO)?;
    let open = Open {
        write: true,
        create: true,
        truncate: true,
        ..Open::default()
    };
    let target = files.open(to.as_bytes(), open, 0o666)?;
    let written = files.write(target, &bytes);

    files.close(target)?;
    written.map(|_| ())
}

#[derive(Default)]
pub(super) struct WindowsCalls {
    pub(super) last_error: WinError,
    finds: HashMap<Handle, Vec<(String, bool)>>,
    next_find: u64,
    mappings: HashMap<Handle, Vec<u8>>,
    views: HashMap<u64, ZeroedBlock>,
    memory: VirtualMemory,
}

/// The handle of file descriptor 0; the others follow.
const FILE_HANDLES: u64 = 0x1_0000;
/// Where searches and mappings are numbered from.
const OBJECT_HANDLES: u64 = 0x1_0000_0000;
const INVALID_FILE_ATTRIBUTES: u64 = 0xFFFF_FFFF;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const GENERIC_READ: u64 = 0x8000_0000;
const GENERIC_WRITE: u64 = 0x4000_0000;
const GENERIC_ALL: u64 = 0x1000_0000;
const FILE_READ_DATA: u64 = 1;
const FILE_WRITE_DATA: u64 = 2;
const FILE_APPEND_DATA: u64 = 4;

/// Where `OVERLAPPED` holds the 64-bit offset, after `Internal` (the operation's status) and
/// `InternalHigh` (the bytes it moved).
const OVERLAPPED_OFFSET: u64 = 16;
/// The status of a read that starts at the end of the file.
const STATUS_END_OF_FILE: u64 = 0xC000_0011;

/// `WIN32_FIND_DATAW`: attributes, three times, size, two reserved words, then the name.
const FIND_DATA_SIZE: usize = 592;

const FIND_DATA_NAME: u64 = 44;

/// `QueryPerformanceFrequency`: ticks of 100 ns, like the system's own.
const PERFORMANCE_FREQUENCY: u64 = 10_000_000;

/// The Windows error for a failed file operation.
fn windows_error(failure: Failure) -> WinError {
    let Failure::Errno(errno) = failure else {
        return WinError::INVALID_PARAMETER;
    };

    match errno {
        Errno::NOENT => WinError::FILE_NOT_FOUND,
        Errno::EXIST => WinError::FILE_EXISTS,
        Errno::BADF => WinError::INVALID_HANDLE,
        Errno::NOTEMPTY => WinError::DIR_NOT_EMPTY,
        Errno::ISDIR | Errno::PERM | Errno::ACCES => WinError::ACCESS_DENIED,
        Errno::NOTDIR => WinError::PATH_NOT_FOUND,
        _ => WinError::INVALID_PARAMETER,
    }
}

/// The bytes of `count` units of `size` bytes at `ptr`; a count of -1 reads up to and
/// including a zero unit.
fn counted(ptr: u64, count: i64, size: usize) -> Vec<u8> {
    if ptr == 0 {
        return Vec::new();
    }

    let units = if count >= 0 {
        count as usize
    } else {
        let mut n = 0;

        while (0..size as u64).any(|i| read_u8(ptr + (n * size) as u64 + i) != 0) {
            n += 1;
        }

        n + 1
    };
    read_bytes(ptr, units * size)
}

/// Write `units` to `out` (room for `room` of them) the Windows way: a room of 0 asks for
/// the count only, and too little room writes nothing and is an error.
fn put_counted<T: crate::program_memory::Unit>(
    units: &[T],
    out: u64,
    room: i64,
) -> Result<u64, WinError> {
    if room == 0 {
        return Ok(units.len() as u64);
    }

    if out == 0 || room < 0 {
        return Err(WinError::INVALID_PARAMETER);
    }

    if (room as usize) < units.len() {
        return Err(WinError::INSUFFICIENT_BUFFER);
    }

    write_units(out, units);
    Ok(units.len() as u64)
}

/// Moves `fd` to the offset an `OVERLAPPED` at `overlapped` (0: none) names: where a file that is
/// not open for overlapped use reads or writes, and the position it goes on from. All ones is
/// the end of the file. What has no position (a pipe, the console) ignores the offset.
fn seek_overlapped(files: &mut impl Files, fd: Fd, overlapped: u64) -> Result<(), WinError> {
    if overlapped == 0 || files.seek(fd, 0, Whence::Current).is_err() {
        return Ok(());
    }

    let offset = super::sandbox::guest::read_u64(overlapped + OVERLAPPED_OFFSET);
    let (offset, whence) = if offset == u64::MAX {
        (0, Whence::End)
    } else {
        (offset as i64, Whence::Start)
    };

    if offset < 0 || files.seek(fd, offset, whence).is_err() {
        return Err(WinError::INVALID_PARAMETER);
    }

    Ok(())
}

/// The UTF-16 text at `ptr` up to its terminator.
fn wide_string(ptr: u64) -> String {
    let wide = counted(ptr, -1, 2);
    let units: Vec<u16> = wide
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();

    String::from_utf16_lossy(&units)
}

/// Write `text` and a terminator to `out` (room for `room` units) the way
/// `GetCurrentDirectoryW` does: the length without the terminator, or the room it needs. A
/// sandbox path is written the way the host names it (`super::sandbox::host_path`).
fn put_wide_path(text: &str, out: u64, room: u64) -> u64 {
    let host = super::sandbox::host_path(text);
    let text = host.to_string_lossy();
    let mut wide: Vec<u16> = text.encode_utf16().collect();

    if out == 0 || room as usize <= wide.len() {
        return (wide.len() + 1) as u64;
    }

    let n = wide.len() as u64;

    wide.push(0);
    write_units(out, &wide);
    n
}

impl WindowsCalls {
    /// A Windows path argument, resolved like the C library's.
    fn wide_path(&self, backend: &mut impl WindowsBackend, ptr: u64) -> String {
        let path = crate::paths::to_slash(&wide_string(ptr));

        absolute(&cwd(backend.files()), &path)
    }

    /// `GetEnvironmentVariable` of a value of `width`-byte units: its length once it is in
    /// `out`, or the room it needs, terminator included, when `capacity` is too small.
    fn put_variable(&mut self, value: Option<Vec<u8>>, out: u64, capacity: u64, width: u64) -> u64 {
        let Some(mut bytes) = value else {
            self.last_error = WinError::ENVVAR_NOT_FOUND;
            return 0;
        };
        let length = bytes.len() as u64 / width;

        if out == 0 || capacity as u32 as u64 <= length {
            return length + 1;
        }

        bytes.resize(bytes.len() + width as usize, 0);
        super::sandbox::guest::write_bytes(out, &bytes);
        // An empty value also returns 0: the last error tells it from a missing one.
        self.last_error = WinError::NONE;
        length
    }

    fn fail(&mut self, error: WinError) -> u64 {
        self.last_error = error;
        0
    }

    /// `BOOL` for what a file operation did.
    fn win_result(&mut self, result: files::Result<()>) -> u64 {
        match result {
            Ok(()) => 1,
            Err(failure) => self.fail(windows_error(failure)),
        }
    }

    /// The descriptor behind `handle`; the standard handles are 0 to 2.
    fn handle_fd(&self, backend: &mut impl WindowsBackend, handle: Handle) -> Option<Fd> {
        let fd = Fd(i32::try_from(handle.0.checked_sub(FILE_HANDLES)?).ok()?);

        ((0..=2).contains(&fd.0) || backend.files().is_open(fd)).then_some(fd)
    }

    /// Fill a `WIN32_FIND_DATAW` at `out` for `name` in `dir`.
    fn fill_find_data(
        &self,
        backend: &mut impl WindowsBackend,
        dir: &str,
        name: &str,
        is_dir: bool,
        out: u64,
    ) {
        fill(out, 0, FIND_DATA_SIZE);
        let attributes = if is_dir {
            FILE_ATTRIBUTE_DIRECTORY
        } else {
            FILE_ATTRIBUTE_NORMAL
        };

        write_u32(out, attributes);

        if let Some(details) = details(backend.files(), &join(dir, name)) {
            write_u32(out, details.attributes);

            if details.attributes & 0x400 != 0 {
                write_u32(out + 36, 0xa000_000c);
            }

            write_u64(out + 4, details.created);
            write_u64(out + 12, details.accessed);
            write_u64(out + 20, details.written);
            let size = details.size;

            write_u32(out + 28, (size >> 32) as u32);
            write_u32(out + 32, size as u32);
        }

        let mut wide: Vec<u16> = name.encode_utf16().take(259).collect();

        wide.push(0);
        write_units(out + FIND_DATA_NAME, &wide);
    }

    /// The Windows calls; `None` for any other symbol.
    pub(super) fn foreign(
        &mut self,
        backend: &mut impl WindowsBackend,
        fun: WinFn,
        args: &[u64],
        sig: &crate::ir::Sig,
    ) -> Option<u64> {
        // Aggregate C arguments live at addresses in interpreter IR. LARGE_INTEGER is
        // a union, although the native ABI passes its eight bytes in a register.
        let mut unpacked;
        let args = if fun == WinFn::SetFilePointerEx
            && sig
                .c_abi
                .as_ref()
                .and_then(|abi| abi.params.get(1))
                .is_some_and(Option::is_some)
        {
            unpacked = args.to_vec();
            unpacked[1] = super::sandbox::guest::read_u64(unpacked[1]);
            &unpacked
        } else {
            args
        };

        self.windows_text_and_time(backend, fun, args)
            .or_else(|| self.windows_paths(backend, fun, args))
            .or_else(|| self.windows_handles(backend, fun, args))
            .or_else(|| self.windows_mappings(backend, fun, args))
            .or_else(|| self.windows_memory(fun, args))
    }

    /// Error codes, code page conversion and the clocks.
    fn windows_text_and_time(
        &mut self,
        backend: &mut impl WindowsBackend,
        fun: WinFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| word_or_zero(args, i);

        Some(match fun {
            WinFn::GetLastError => u64::from(self.last_error.0),
            WinFn::SetLastError => {
                self.last_error = WinError(arg(0) as u32);
                0
            }
            // Unanswered where this machine's generator cannot be read.
            WinFn::BCryptGenRandom => {
                let bytes = backend.random(arg(2) as u32 as usize)?;

                super::sandbox::guest::write_bytes(arg(1), &bytes);
                0
            }
            WinFn::GetEnvironmentVariableA => {
                let name = counted(arg(0), -1, 1);
                let name = String::from_utf8_lossy(&name);
                let value = backend.variable(name.trim_end_matches('\0'));

                self.put_variable(value.map(String::into_bytes), arg(1), arg(2), 1)
            }
            WinFn::GetEnvironmentVariableW => {
                let value = backend.variable(&wide_string(arg(0)));
                let units = value.map(|v| v.encode_utf16().flat_map(u16::to_le_bytes).collect());

                self.put_variable(units, arg(1), arg(2), 2)
            }
            // Every code page is taken as UTF-8.
            WinFn::MultiByteToWideChar => {
                let text = counted(arg(2), arg(3) as i32 as i64, 1);
                let wide: Vec<u16> = String::from_utf8_lossy(&text).encode_utf16().collect();

                put_counted(&wide, arg(4), arg(5) as i32 as i64)
                    .unwrap_or_else(|error| self.fail(error))
            }
            WinFn::WideCharToMultiByte => {
                let wide = counted(arg(2), arg(3) as i32 as i64, 2);
                let units: Vec<u16> = wide
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                let text = String::from_utf16_lossy(&units).into_bytes();

                put_counted(&text, arg(4), arg(5) as i32 as i64)
                    .unwrap_or_else(|error| self.fail(error))
            }
            WinFn::GetSystemTimeAsFileTime | WinFn::GetSystemTimePreciseAsFileTime => {
                // FILETIME: 100 ns ticks since 1601.
                let ns = backend.wall_ns();

                write_u64(arg(0), ns / 100 + 116_444_736_000_000_000);
                0
            }
            WinFn::FileTimeToSystemTime => {
                let ticks = super::sandbox::guest::read_u64(arg(0));

                write_system_time(arg(1), ticks);
                1
            }
            WinFn::SystemTimeToFileTime => match read_system_time(arg(0)) {
                Some(ticks) => {
                    write_u64(arg(1), ticks);
                    1
                }
                None => self.fail(WinError::INVALID_PARAMETER),
            },
            // The zone argument is not read: a program passes null, for the machine's own.
            WinFn::SystemTimeToTzSpecificLocalTimeEx | WinFn::TzSpecificLocalTimeToSystemTimeEx => {
                match read_system_time(arg(1)) {
                    Some(ticks) => {
                        let seconds = (ticks / 10_000_000) as i64 - DAYS_TO_UNIX_EPOCH * 86_400;
                        let offset = if fun == WinFn::SystemTimeToTzSpecificLocalTimeEx {
                            backend.utc_offset(seconds)
                        } else {
                            // The offset at the instant this local time names.
                            let near = backend.utc_offset(seconds);

                            -backend.utc_offset(seconds - near)
                        };

                        write_system_time(arg(2), ticks.saturating_add_signed(offset * 10_000_000));
                        1
                    }
                    None => self.fail(WinError::INVALID_PARAMETER),
                }
            }
            WinFn::QueryPerformanceCounter => {
                write_u64(arg(0), backend.monotonic_ns() / 100);
                1
            }
            WinFn::QueryPerformanceFrequency => {
                write_u64(arg(0), PERFORMANCE_FREQUENCY);
                1
            }
            _ => return None,
        })
    }

    /// Directories and file names.
    fn windows_paths(
        &mut self,
        backend: &mut impl WindowsBackend,
        fun: WinFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| word_or_zero(args, i);

        Some(match fun {
            WinFn::GetCurrentDirectoryW => {
                put_wide_path(&cwd(backend.files()), arg(1), arg(0) as u32 as u64)
            }
            WinFn::SetCurrentDirectoryW => {
                let path = self.wide_path(backend, arg(0));

                if !is_dir(backend.files(), &path) {
                    return Some(self.fail(WinError::PATH_NOT_FOUND));
                }

                let result = backend.files().set_working_directory(path.as_bytes());
                self.win_result(result)
            }
            WinFn::GetFullPathNameW => {
                let path = self.wide_path(backend, arg(0));

                if arg(3) != 0 {
                    write_u64(arg(3), 0);
                }

                put_wide_path(&path, arg(2), arg(1) as u32 as u64)
            }
            // No path here has a short name, so an existing one is its own long one.
            WinFn::GetLongPathNameW => {
                let path = self.wide_path(backend, arg(0));

                if details(backend.files(), &path).is_none() {
                    return Some(self.fail(WinError::FILE_NOT_FOUND));
                }

                put_wide_path(&wide_string(arg(0)), arg(1), arg(2) as u32 as u64)
            }
            WinFn::GetFileAttributesW => {
                let path = self.wide_path(backend, arg(0));

                if let Some(details) = details(backend.files(), &path) {
                    details.attributes as u64
                } else {
                    self.last_error = WinError::FILE_NOT_FOUND;
                    INVALID_FILE_ATTRIBUTES
                }
            }
            WinFn::GetFileAttributesExW => {
                let path = self.wide_path(backend, arg(0));
                let Some(details) = details(backend.files(), &path) else {
                    return Some(self.fail(WinError::FILE_NOT_FOUND));
                };

                if arg(1) != 0 || arg(2) == 0 {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                }

                let out = arg(2);

                write_u32(out, details.attributes);
                write_u64(out + 4, details.created);
                write_u64(out + 12, details.accessed);
                write_u64(out + 20, details.written);
                write_u32(out + 28, (details.size >> 32) as u32);
                write_u32(out + 32, details.size as u32);
                1
            }
            WinFn::CopyFileW | WinFn::CreateHardLinkW => {
                let first = self.wide_path(backend, arg(0));
                let second = self.wide_path(backend, arg(1));
                let result = if fun == WinFn::CopyFileW {
                    if arg(2) != 0 && exists_file(backend.files(), &second) {
                        return Some(self.fail(WinError::FILE_EXISTS));
                    }

                    copy_file(backend.files(), &first, &second)
                } else {
                    backend
                        .files()
                        .hard_link(second.as_bytes(), first.as_bytes())
                };

                self.win_result(result)
            }
            WinFn::CreateDirectoryW => {
                let path = self.wide_path(backend, arg(0));

                if is_dir(backend.files(), &path) || exists_file(backend.files(), &path) {
                    return Some(self.fail(WinError::ALREADY_EXISTS));
                }

                let result = backend.files().make_directory(path.as_bytes(), 0o777);
                self.win_result(result)
            }

            WinFn::RemoveDirectoryW => {
                let path = self.wide_path(backend, arg(0));
                let result = backend.files().remove_directory(path.as_bytes());

                self.win_result(result)
            }
            WinFn::DeleteFileW => {
                let path = self.wide_path(backend, arg(0));
                let result = backend.files().unlink(path.as_bytes());

                self.win_result(result)
            }

            WinFn::MoveFileExW | WinFn::MoveFileW => {
                let (from, to) = (
                    self.wide_path(backend, arg(0)),
                    self.wide_path(backend, arg(1)),
                );

                // Without MOVEFILE_REPLACE_EXISTING an existing target stays.
                if (fun == WinFn::MoveFileW || arg(2) & 1 == 0) && exists_file(backend.files(), &to)
                {
                    return Some(self.fail(WinError::ALREADY_EXISTS));
                }

                let result = backend.files().rename(from.as_bytes(), to.as_bytes());
                self.win_result(result)
            }
            _ => return None,
        })
    }

    /// File handles, the standard handles, directory searches, and what the sandbox refuses.
    fn windows_handles(
        &mut self,
        backend: &mut impl WindowsBackend,
        fun: WinFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| word_or_zero(args, i);

        Some(match fun {
            WinFn::FlushFileBuffers => {
                let Some(fd) = self.handle_fd(backend, Handle(arg(0))) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                let result = backend.files().sync(fd);

                self.win_result(result)
            }
            // Cuts or extends the file at the handle's current position.
            WinFn::SetEndOfFile => {
                let Some(fd) = self.handle_fd(backend, Handle(arg(0))) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                let result = cut_at_position(backend.files(), fd);

                self.win_result(result)
            }
            WinFn::GetFinalPathNameByHandleW => {
                let Some(path) = self
                    .handle_fd(backend, Handle(arg(0)))
                    .and_then(|fd| final_path(backend.files(), fd))
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                put_wide_path(&path, arg(1), arg(2) as u32 as u64)
            }
            WinFn::GetFileInformationByHandleEx => {
                if arg(1) != 18 || arg(3) < 24 {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                }

                let Some(details) = self
                    .handle_fd(backend, Handle(arg(0)))
                    .and_then(|fd| backend.files().descriptor_stat(fd).ok())
                    .map(|file| FileDetails::from(&file))
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                write_units(arg(2), &details.identity);
                1
            }
            WinFn::CreateFileW => {
                let path = self.wide_path(backend, arg(0));
                let access = arg(1);
                let write = access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA) != 0;
                // The right to append alone writes at the end, wherever the position is.
                let append = !write && access & FILE_APPEND_DATA != 0;
                let read = access & (GENERIC_READ | GENERIC_ALL | FILE_READ_DATA) != 0;
                let (create, exclusive, truncate) = match arg(4) {
                    1 => (true, true, false),   // CREATE_NEW
                    2 => (true, false, true),   // CREATE_ALWAYS
                    4 => (true, false, false),  // OPEN_ALWAYS
                    5 => (false, false, true),  // TRUNCATE_EXISTING
                    _ => (false, false, false), // OPEN_EXISTING
                };

                // Windows cuts an existing file only for a handle that may write to it.
                if truncate && !create && !write {
                    self.last_error = WinError::INVALID_PARAMETER;
                    return Some(Handle::INVALID.0);
                }

                let open = Open {
                    // A handle with neither right asks about the file.
                    read: read || !(write || append),
                    write: write || append,
                    create,
                    exclusive,
                    truncate,
                    append,
                    ..Open::default()
                };

                match backend.files().open(path.as_bytes(), open, 0o666) {
                    Ok(fd) => fd.0 as u64 + FILE_HANDLES,
                    Err(failure) => {
                        self.last_error = windows_error(failure);
                        Handle::INVALID.0
                    }
                }
            }
            WinFn::GetStdHandle => match arg(0) as u32 {
                0xFFFF_FFF6 => FILE_HANDLES,     // STD_INPUT_HANDLE
                0xFFFF_FFF5 => FILE_HANDLES + 1, // STD_OUTPUT_HANDLE
                0xFFFF_FFF4 => FILE_HANDLES + 2, // STD_ERROR_HANDLE
                _ => Handle::INVALID.0,
            },
            WinFn::CloseHandle => {
                if self.mappings.remove(&Handle(arg(0))).is_some() {
                    return Some(1);
                }

                if self.finds.remove(&Handle(arg(0))).is_some() {
                    return Some(1);
                }

                match self.handle_fd(backend, Handle(arg(0))) {
                    Some(fd) if fd.0 > 2 => {
                        let result = backend.files().close(fd);

                        self.win_result(result)
                    }
                    Some(_) => 1,
                    None => self.fail(WinError::INVALID_HANDLE),
                }
            }
            WinFn::ReadFile => {
                let (count, overlapped) = (arg(2) as u32 as usize, arg(4));
                let Some(fd) = self.handle_fd(backend, Handle(arg(0))) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                if let Err(error) = seek_overlapped(backend.files(), fd, overlapped) {
                    return Some(self.fail(error));
                }

                let mut bytes = vec![0; count];
                let Ok(n) = backend.files().read(fd, &mut bytes) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                write_bytes(arg(1), &bytes[..n]);

                if arg(3) != 0 {
                    write_u32(arg(3), n as u32);
                }

                if overlapped != 0 {
                    // Only a read at an offset takes the end of the file for an error.
                    if n == 0 && count != 0 {
                        write_units(overlapped, &[STATUS_END_OF_FILE, 0]);
                        return Some(self.fail(WinError::HANDLE_EOF));
                    }

                    write_units(overlapped, &[0, n as u64]);
                }

                1
            }
            WinFn::WriteFile => {
                let len = arg(2) as u32 as usize;
                let bytes = counted(arg(1), len as i64, 1);
                let overlapped = arg(4);
                let written = match self.handle_fd(backend, Handle(arg(0))) {
                    Some(fd @ Fd(1 | 2)) => {
                        backend.write(&bytes, fd.0 == 2);
                        Some(len)
                    }
                    Some(fd) => {
                        if let Err(error) = seek_overlapped(backend.files(), fd, overlapped) {
                            return Some(self.fail(error));
                        }

                        backend.files().write(fd, &bytes).ok()
                    }
                    None => None,
                };
                let Some(n) = written else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                if arg(3) != 0 {
                    write_u32(arg(3), n as u32);
                }

                if overlapped != 0 {
                    write_units(overlapped, &[0, n as u64]);
                }

                1
            }
            WinFn::GetFileSizeEx => {
                let Some(len) = self
                    .handle_fd(backend, Handle(arg(0)))
                    .and_then(|fd| backend.files().descriptor_stat(fd).ok())
                    .map(|file| file.size)
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                write_u64(arg(1), len);
                1
            }
            WinFn::SetFilePointerEx => {
                let Some(pos) = self.handle_fd(backend, Handle(arg(0))).and_then(|fd| {
                    let whence = match arg(3) {
                        0 => Whence::Start,
                        1 => Whence::Current,
                        2 => Whence::End,
                        _ => return None,
                    };

                    backend.files().seek(fd, arg(1) as i64, whence).ok()
                }) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };

                if arg(2) != 0 {
                    write_u64(arg(2), pos);
                }

                1
            }
            WinFn::FindFirstFileW | WinFn::FindFirstFileExW => {
                // `dir/*`, `dir/*.*` or one exact name.
                let pattern = self.wide_path(backend, arg(0));
                let out = if fun == WinFn::FindFirstFileExW {
                    arg(2)
                } else {
                    arg(1)
                };
                let (dir, name) = pattern.rsplit_once('/').unwrap_or(("/", &pattern));
                let dir = if dir.is_empty() {
                    "/"
                } else {
                    dir
                };
                let mut entries: Vec<(String, bool)> = if name == "*" || name == "*.*" {
                    let mut all = vec![(".".to_string(), true), ("..".to_string(), true)];

                    all.extend(list(backend.files(), dir));
                    all
                } else {
                    let path = join(dir, name);

                    if is_dir(backend.files(), &path) {
                        vec![(name.to_string(), true)]
                    } else if exists_file(backend.files(), &path) {
                        vec![(name.to_string(), false)]
                    } else {
                        Vec::new()
                    }
                };

                if entries.is_empty() || !is_dir(backend.files(), dir) {
                    self.last_error = WinError::FILE_NOT_FOUND;
                    return Some(Handle::INVALID.0);
                }

                let (first, is_dir) = entries.remove(0);

                self.fill_find_data(backend, dir, &first, is_dir, out);
                self.next_find += 1;
                let handle = Handle(OBJECT_HANDLES + self.next_find);
                let rest = entries
                    .into_iter()
                    .rev()
                    .map(|(n, d)| (join(dir, &n), d))
                    .collect();

                self.finds.insert(handle, rest);
                handle.0
            }
            WinFn::FindNextFileW => {
                let Some(next) = self.finds.get_mut(&Handle(arg(0))).map(Vec::pop) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                let Some((path, is_dir)) = next else {
                    return Some(self.fail(WinError::NO_MORE_FILES));
                };
                let (dir, name) = path.rsplit_once('/').unwrap_or(("/", &path));
                let dir = if dir.is_empty() {
                    "/"
                } else {
                    dir
                };

                self.fill_find_data(backend, dir, name, is_dir, arg(1));
                1
            }
            WinFn::FindClose => {
                if self.finds.remove(&Handle(arg(0))).is_none() {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                }

                1
            }
            // Nothing a sandboxed program runs may start another process or share memory
            // with one (see `pipe` and `shm_open`).
            WinFn::CreatePipe
            | WinFn::CreateProcessW
            | WinFn::CreateProcessA
            | WinFn::CreateFileMappingA
            | WinFn::OpenFileMappingW
            | WinFn::OpenFileMappingA => self.fail(WinError::ACCESS_DENIED),

            _ => return None,
        })
    }

    /// Read-only views of files; no process-shared or anonymous mappings.
    fn windows_mappings(
        &mut self,
        backend: &mut impl WindowsBackend,
        fun: WinFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| word_or_zero(args, i);

        Some(match fun {
            // Only unnamed, read-only file mappings are supported. Anonymous or shared
            // mappings retain the sandbox's refusal; views own a snapshot until unmapped.
            WinFn::CreateFileMappingW => {
                if arg(2) != 2 || arg(3) != 0 || arg(4) != 0 || arg(5) != 0 {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                }

                let Some(bytes) = self
                    .handle_fd(backend, Handle(arg(0)))
                    .and_then(|fd| contents(backend.files(), fd))
                else {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                };

                self.next_find += 1;
                let handle = Handle(OBJECT_HANDLES + self.next_find);

                self.mappings.insert(handle, bytes);
                handle.0
            }
            WinFn::MapViewOfFile => {
                let Some(bytes) = self.mappings.get(&Handle(arg(0))) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                if arg(1) != 4 {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                }

                let offset = ((arg(2) as u32 as u64) << 32) | arg(3) as u32 as u64;
                let Some(rest) = usize::try_from(offset).ok().and_then(|n| bytes.get(n..)) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };
                let count = if arg(4) == 0 {
                    rest.len()
                } else {
                    arg(4) as usize
                };
                let Some(bytes) = rest.get(..count) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };
                let Some(block) = ZeroedBlock::new(count.max(1), 8) else {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                };
                let address = block.addr();

                super::sandbox::guest::write_bytes(address, bytes);
                self.views.insert(address, block);
                address
            }
            WinFn::UnmapViewOfFile => {
                if self.views.remove(&arg(0)).is_some() {
                    1
                } else {
                    self.fail(WinError::INVALID_PARAMETER)
                }
            }
            _ => return None,
        })
    }

    /// Address space: reservations, committed pages and their protection.
    fn windows_memory(&mut self, fun: WinFn, args: &[u64]) -> Option<u64> {
        let arg = |i: usize| word_or_zero(args, i);
        let dword = |i: usize| arg(i) as u32 as u64;
        let result = match fun {
            WinFn::GetSystemInfo => {
                VirtualMemory::system_info(arg(0));
                return Some(0);
            }
            WinFn::VirtualAlloc => self.memory.alloc(arg(0), arg(1), dword(2), dword(3)),
            WinFn::VirtualProtect => self.memory.protect(arg(0), arg(1), dword(2), arg(3)),
            WinFn::VirtualFree => self.memory.free(arg(0), arg(1), dword(2)),
            _ => return None,
        };

        Some(result.unwrap_or_else(|error| self.fail(error)))
    }
}

/// The days from 1601-01-01 to 1970-01-01.
const DAYS_TO_UNIX_EPOCH: i64 = 134_774;

/// The `SYSTEMTIME` at `at` for `ticks` of 100 ns since 1601.
fn write_system_time(at: u64, ticks: u64) {
    let seconds = ticks / 10_000_000;
    let (days, second) = (
        (seconds / 86_400) as i64 - DAYS_TO_UNIX_EPOCH,
        seconds % 86_400,
    );
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let weekday = (days + 4).rem_euclid(7);
    let fields = [
        year as u16,
        month as u16,
        weekday as u16,
        day as u16,
        (second / 3_600) as u16,
        (second % 3_600 / 60) as u16,
        (second % 60) as u16,
        (ticks / 10_000 % 1_000) as u16,
    ];

    for (i, field) in fields.iter().enumerate() {
        super::sandbox::guest::write_bytes(at + 2 * i as u64, &field.to_le_bytes());
    }
}

/// The ticks of 100 ns since 1601 of the `SYSTEMTIME` at `at`, if it names a day.
fn read_system_time(at: u64) -> Option<u64> {
    let bytes = read_bytes(at, 16);
    let field = |i: usize| i64::from(u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]));
    let (year, month, day) = (field(0), field(1), field(3));

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1601 {
        return None;
    }

    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let shifted = if month > 2 {
        month - 3
    } else {
        month + 9
    };
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468 + DAYS_TO_UNIX_EPOCH;
    let seconds = days * 86_400 + field(4) * 3_600 + field(5) * 60 + field(6);

    u64::try_from(seconds * 1_000 + field(7))
        .ok()
        .map(|ms| ms * 10_000)
}
