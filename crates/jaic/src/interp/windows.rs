//! Shared Win32 file, path, text and time calls for sandbox and native cross evaluation.
#![allow(
    clippy::disallowed_methods,
    reason = "Win32 records and wide strings are little-endian on every Windows target"
)]
use super::errno::{EBADF, EEXIST, EISDIR, ENOENT, ENOTDIR, ENOTEMPTY, EPERM};
use super::globals::ZeroedBlock;
use super::posix::Open;
use super::sandbox::guest::{fill, read_bytes, read_u8, write_u32, write_u64, write_units};
use super::sandbox::symbols::WinFn;
use super::sandbox::{absolute, join};
use super::windows_memory::VirtualMemory;
use crate::fxhash::HashMap;
use crate::interp::word_or_zero;

/// Host-neutral file details, with times already expressed as Windows FILETIME ticks.
pub(super) struct FileDetails {
    pub attributes: u32,
    pub size: u64,
    pub created: u64,
    pub accessed: u64,
    pub written: u64,
    pub identity: [u64; 3],
}

/// Backing operations use the interpreter's portable open flags and errno values.
pub(super) trait WindowsBackend {
    fn details(&self, path: &str) -> Option<FileDetails>;
    fn fd_details(&self, fd: i64) -> Option<FileDetails>;
    fn canonical(&self, fd: i64) -> Option<String>;
    fn contents(&self, fd: i64) -> Option<Vec<u8>>;
    fn flush(&mut self, fd: i64) -> Result<(), u64>;
    fn truncate_fd(&mut self, fd: i64, length: i64) -> Result<(), u64>;
    fn copy_file(&mut self, from: &str, to: &str) -> Result<(), u64>;
    fn hard_link(&mut self, from: &str, to: &str) -> Result<(), u64>;
    fn cwd(&self) -> String;
    fn set_cwd(&mut self, path: String) -> Result<(), u64>;
    fn is_dir(&self, path: &str) -> bool;
    fn exists_file(&self, path: &str) -> bool;
    fn list(&self, path: &str) -> Vec<(String, bool)>;
    fn create_dir(&mut self, path: &str) -> Result<(), u64>;
    fn remove_dir(&mut self, path: &str) -> Result<(), u64>;
    fn delete_file(&mut self, path: &str) -> Result<(), u64>;
    fn rename_file(&mut self, from: &str, to: &str) -> Result<(), u64>;
    fn open_file(&mut self, path: String, open: Open) -> Result<i64, u64>;
    fn has_fd(&self, fd: i64) -> bool;
    fn close_fd(&mut self, fd: i64);
    fn read_fd(&mut self, fd: i64, out: u64, count: usize) -> Option<usize>;
    fn write_fd(&mut self, fd: i64, bytes: &[u8]) -> Option<usize>;
    fn file_len(&self, fd: i64) -> Option<usize>;
    fn seek(&mut self, fd: i64, offset: i64, whence: u64) -> Option<i64>;
    fn write(&mut self, bytes: &[u8], stderr: bool);
    fn wall_ns(&mut self) -> u64;
    fn monotonic_ns(&mut self) -> u64;

    /// The program's environment variable `name`.
    fn variable(&mut self, name: &str) -> Option<String>;

    /// `len` bytes from a secure random source, when this backend has one.
    fn random(&mut self, len: usize) -> Option<Vec<u8>>;
}

#[derive(Default)]
pub(super) struct WindowsCalls {
    pub(super) last_error: u64,
    finds: HashMap<u64, Vec<(String, bool)>>,
    next_find: u64,
    mappings: HashMap<u64, Vec<u8>>,
    views: HashMap<u64, ZeroedBlock>,
    memory: VirtualMemory,
}

const HANDLE_BASE: u64 = 0x1_0000;
const INVALID_HANDLE_VALUE: u64 = u64::MAX;
const INVALID_FILE_ATTRIBUTES: u64 = 0xFFFF_FFFF;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const GENERIC_READ: u64 = 0x8000_0000;
const GENERIC_WRITE: u64 = 0x4000_0000;
const GENERIC_ALL: u64 = 0x1000_0000;
const FILE_READ_DATA: u64 = 1;
const FILE_WRITE_DATA: u64 = 2;
const FILE_APPEND_DATA: u64 = 4;
const ERROR_ENVVAR_NOT_FOUND: u64 = 203;
const ERROR_FILE_NOT_FOUND: u64 = 2;
const ERROR_PATH_NOT_FOUND: u64 = 3;
const ERROR_ACCESS_DENIED: u64 = 5;
const ERROR_INVALID_HANDLE: u64 = 6;
const ERROR_NO_MORE_FILES: u64 = 18;
const ERROR_HANDLE_EOF: u64 = 38;
const ERROR_FILE_EXISTS: u64 = 80;
const ERROR_INVALID_PARAMETER: u64 = 87;
const ERROR_INSUFFICIENT_BUFFER: u64 = 122;
const ERROR_DIR_NOT_EMPTY: u64 = 145;
const ERROR_ALREADY_EXISTS: u64 = 183;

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

/// The Windows error for a C library errno.
fn windows_error(errno: u64) -> u64 {
    match errno {
        ENOENT => ERROR_FILE_NOT_FOUND,
        EEXIST => ERROR_FILE_EXISTS,
        EBADF => ERROR_INVALID_HANDLE,
        ENOTEMPTY => ERROR_DIR_NOT_EMPTY,
        EISDIR | EPERM => ERROR_ACCESS_DENIED,
        ENOTDIR => ERROR_PATH_NOT_FOUND,
        _ => ERROR_INVALID_PARAMETER,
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
) -> Result<u64, u64> {
    if room == 0 {
        return Ok(units.len() as u64);
    }

    if out == 0 || room < 0 {
        return Err(ERROR_INVALID_PARAMETER);
    }

    if (room as usize) < units.len() {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }

    write_units(out, units);
    Ok(units.len() as u64)
}

/// Moves `fd` to the offset an `OVERLAPPED` at `overlapped` (0: none) names: where a file that is
/// not open for overlapped use reads or writes, and the position it goes on from. All ones is
/// the end of the file. What has no position (a pipe, the console) ignores the offset.
fn seek_overlapped(backend: &mut impl WindowsBackend, fd: i64, overlapped: u64) -> Result<(), u64> {
    if overlapped == 0 || backend.seek(fd, 0, 1).is_none() {
        return Ok(());
    }

    let offset = super::sandbox::guest::read_u64(overlapped + OVERLAPPED_OFFSET);
    let (offset, whence) = if offset == u64::MAX {
        (0, 2)
    } else {
        (offset as i64, 0)
    };

    if offset < 0 || backend.seek(fd, offset, whence).is_none() {
        return Err(ERROR_INVALID_PARAMETER);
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
    fn wide_path(&self, backend: &impl WindowsBackend, ptr: u64) -> String {
        let path = crate::paths::to_slash(&wide_string(ptr));
        absolute(&backend.cwd(), &path)
    }

    /// `GetEnvironmentVariable` of a value of `width`-byte units: its length once it is in
    /// `out`, or the room it needs, terminator included, when `capacity` is too small.
    fn put_variable(&mut self, value: Option<Vec<u8>>, out: u64, capacity: u64, width: u64) -> u64 {
        let Some(mut bytes) = value else {
            self.last_error = ERROR_ENVVAR_NOT_FOUND;
            return 0;
        };
        let length = bytes.len() as u64 / width;

        if out == 0 || capacity as u32 as u64 <= length {
            return length + 1;
        }

        bytes.resize(bytes.len() + width as usize, 0);
        super::sandbox::guest::write_bytes(out, &bytes);
        // An empty value also returns 0: the last error tells it from a missing one.
        self.last_error = 0;
        length
    }

    fn fail(&mut self, error: u64) -> u64 {
        self.last_error = error;
        0
    }

    /// `BOOL` for a result whose error is an errno.
    fn win_result(&mut self, result: Result<(), u64>) -> u64 {
        match result {
            Ok(()) => 1,
            Err(errno) => self.fail(windows_error(errno)),
        }
    }

    fn handle_fd(&self, backend: &impl WindowsBackend, handle: u64) -> Option<i64> {
        let fd = handle.checked_sub(HANDLE_BASE)? as i64;
        ((0..=2).contains(&fd) || backend.has_fd(fd)).then_some(fd)
    }

    /// Fill a `WIN32_FIND_DATAW` at `out` for `name` in `dir`.
    fn fill_find_data(
        &self,
        backend: &impl WindowsBackend,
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

        if let Some(details) = backend.details(&join(dir, name)) {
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
            WinFn::GetLastError => self.last_error,
            WinFn::SetLastError => {
                self.last_error = arg(0) as u32 as u64;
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
            // The sandbox's local time is UTC, so the conversions to and from it copy the record.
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
                None => self.fail(ERROR_INVALID_PARAMETER),
            },
            WinFn::SystemTimeToTzSpecificLocalTimeEx | WinFn::TzSpecificLocalTimeToSystemTimeEx => {
                match read_system_time(arg(1)) {
                    Some(ticks) => {
                        write_system_time(arg(2), ticks);
                        1
                    }
                    None => self.fail(ERROR_INVALID_PARAMETER),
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
                put_wide_path(&backend.cwd(), arg(1), arg(0) as u32 as u64)
            }
            WinFn::SetCurrentDirectoryW => {
                let path = self.wide_path(backend, arg(0));

                if !backend.is_dir(&path) {
                    return Some(self.fail(ERROR_PATH_NOT_FOUND));
                }

                let result = backend.set_cwd(path);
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

                if backend.details(&path).is_none() {
                    return Some(self.fail(ERROR_FILE_NOT_FOUND));
                }

                put_wide_path(&wide_string(arg(0)), arg(1), arg(2) as u32 as u64)
            }
            WinFn::GetFileAttributesW => {
                let path = self.wide_path(backend, arg(0));

                if let Some(details) = backend.details(&path) {
                    details.attributes as u64
                } else {
                    self.last_error = ERROR_FILE_NOT_FOUND;
                    INVALID_FILE_ATTRIBUTES
                }
            }
            WinFn::GetFileAttributesExW => {
                let path = self.wide_path(backend, arg(0));
                let Some(details) = backend.details(&path) else {
                    return Some(self.fail(ERROR_FILE_NOT_FOUND));
                };

                if arg(1) != 0 || arg(2) == 0 {
                    return Some(self.fail(ERROR_INVALID_PARAMETER));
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
                    if arg(2) != 0 && backend.exists_file(&second) {
                        return Some(self.fail(ERROR_FILE_EXISTS));
                    }

                    backend.copy_file(&first, &second)
                } else {
                    backend.hard_link(&second, &first)
                };

                self.win_result(result)
            }
            WinFn::CreateDirectoryW => {
                let path = self.wide_path(backend, arg(0));

                if backend.is_dir(&path) || backend.exists_file(&path) {
                    return Some(self.fail(ERROR_ALREADY_EXISTS));
                }

                let result = backend.create_dir(&path);
                self.win_result(result)
            }

            WinFn::RemoveDirectoryW => {
                let path = self.wide_path(backend, arg(0));
                let result = backend.remove_dir(&path);

                self.win_result(result)
            }
            WinFn::DeleteFileW => {
                let path = self.wide_path(backend, arg(0));
                let result = backend.delete_file(&path);

                self.win_result(result)
            }

            WinFn::MoveFileExW | WinFn::MoveFileW => {
                let (from, to) = (
                    self.wide_path(backend, arg(0)),
                    self.wide_path(backend, arg(1)),
                );

                // Without MOVEFILE_REPLACE_EXISTING an existing target stays.
                if (fun == WinFn::MoveFileW || arg(2) & 1 == 0) && backend.exists_file(&to) {
                    return Some(self.fail(ERROR_ALREADY_EXISTS));
                }

                let result = backend.rename_file(&from, &to);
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
                let Some(fd) = self.handle_fd(backend, arg(0)) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };
                let result = backend.flush(fd);

                self.win_result(result)
            }
            // Cuts or extends the file at the handle's current position.
            WinFn::SetEndOfFile => {
                let Some(fd) = self.handle_fd(backend, arg(0)) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };
                let result = match backend.seek(fd, 0, 1) {
                    Some(position) => backend.truncate_fd(fd, position),
                    None => Err(EBADF),
                };

                self.win_result(result)
            }
            WinFn::GetFinalPathNameByHandleW => {
                let Some(path) = self
                    .handle_fd(backend, arg(0))
                    .and_then(|fd| backend.canonical(fd))
                else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };
                put_wide_path(&path, arg(1), arg(2) as u32 as u64)
            }
            WinFn::GetFileInformationByHandleEx => {
                if arg(1) != 18 || arg(3) < 24 {
                    return Some(self.fail(ERROR_INVALID_PARAMETER));
                }

                let Some(details) = self
                    .handle_fd(backend, arg(0))
                    .and_then(|fd| backend.fd_details(fd))
                else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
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
                    self.last_error = ERROR_INVALID_PARAMETER;
                    return Some(INVALID_HANDLE_VALUE);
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

                match backend.open_file(path, open) {
                    Ok(fd) => fd as u64 + HANDLE_BASE,
                    Err(errno) => {
                        self.last_error = windows_error(errno);
                        INVALID_HANDLE_VALUE
                    }
                }
            }
            WinFn::GetStdHandle => match arg(0) as u32 {
                0xFFFF_FFF6 => HANDLE_BASE,     // STD_INPUT_HANDLE
                0xFFFF_FFF5 => HANDLE_BASE + 1, // STD_OUTPUT_HANDLE
                0xFFFF_FFF4 => HANDLE_BASE + 2, // STD_ERROR_HANDLE
                _ => INVALID_HANDLE_VALUE,
            },
            WinFn::CloseHandle => {
                if self.mappings.remove(&arg(0)).is_some() {
                    return Some(1);
                }

                if self.finds.remove(&arg(0)).is_some() {
                    return Some(1);
                }

                match self.handle_fd(backend, arg(0)) {
                    Some(fd) if fd > 2 => {
                        backend.close_fd(fd);
                        1
                    }
                    Some(_) => 1,
                    None => self.fail(ERROR_INVALID_HANDLE),
                }
            }
            WinFn::ReadFile => {
                let (count, overlapped) = (arg(2) as u32 as usize, arg(4));
                let Some(fd) = self.handle_fd(backend, arg(0)) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };

                if let Err(error) = seek_overlapped(backend, fd, overlapped) {
                    return Some(self.fail(error));
                }

                let Some(n) = backend.read_fd(fd, arg(1), count) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };

                if arg(3) != 0 {
                    write_u32(arg(3), n as u32);
                }

                if overlapped != 0 {
                    // Only a read at an offset takes the end of the file for an error.
                    if n == 0 && count != 0 {
                        write_units(overlapped, &[STATUS_END_OF_FILE, 0]);
                        return Some(self.fail(ERROR_HANDLE_EOF));
                    }

                    write_units(overlapped, &[0, n as u64]);
                }

                1
            }
            WinFn::WriteFile => {
                let len = arg(2) as u32 as usize;
                let bytes = counted(arg(1), len as i64, 1);
                let overlapped = arg(4);
                let written = match self.handle_fd(backend, arg(0)) {
                    Some(fd @ (1 | 2)) => {
                        backend.write(&bytes, fd == 2);
                        Some(len)
                    }
                    Some(fd) => {
                        if let Err(error) = seek_overlapped(backend, fd, overlapped) {
                            return Some(self.fail(error));
                        }

                        backend.write_fd(fd, &bytes)
                    }
                    None => None,
                };
                let Some(n) = written else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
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
                    .handle_fd(backend, arg(0))
                    .and_then(|fd| backend.file_len(fd))
                else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };

                write_u64(arg(1), len as u64);
                1
            }
            WinFn::SetFilePointerEx => {
                let Some(pos) = self
                    .handle_fd(backend, arg(0))
                    .and_then(|fd| backend.seek(fd, arg(1) as i64, arg(3)))
                else {
                    return Some(self.fail(ERROR_INVALID_PARAMETER));
                };

                if arg(2) != 0 {
                    write_u64(arg(2), pos as u64);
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

                    all.extend(backend.list(dir));
                    all
                } else {
                    let path = join(dir, name);

                    if backend.is_dir(&path) {
                        vec![(name.to_string(), true)]
                    } else if backend.exists_file(&path) {
                        vec![(name.to_string(), false)]
                    } else {
                        Vec::new()
                    }
                };

                if entries.is_empty() || !backend.is_dir(dir) {
                    self.last_error = ERROR_FILE_NOT_FOUND;
                    return Some(INVALID_HANDLE_VALUE);
                }

                let (first, is_dir) = entries.remove(0);

                self.fill_find_data(backend, dir, &first, is_dir, out);
                self.next_find += 1;
                let handle = 0x1_0000_0000 + self.next_find;
                let rest = entries
                    .into_iter()
                    .rev()
                    .map(|(n, d)| (join(dir, &n), d))
                    .collect();

                self.finds.insert(handle, rest);
                handle
            }
            WinFn::FindNextFileW => {
                let Some(next) = self.finds.get_mut(&arg(0)).map(Vec::pop) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };
                let Some((path, is_dir)) = next else {
                    return Some(self.fail(ERROR_NO_MORE_FILES));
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
                if self.finds.remove(&arg(0)).is_none() {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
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
            | WinFn::OpenFileMappingA => self.fail(ERROR_ACCESS_DENIED),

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
                    return Some(self.fail(ERROR_ACCESS_DENIED));
                }

                let Some(bytes) = self
                    .handle_fd(backend, arg(0))
                    .and_then(|fd| backend.contents(fd))
                else {
                    return Some(self.fail(ERROR_ACCESS_DENIED));
                };

                self.next_find += 1;
                let handle = 0x1_0000_0000 + self.next_find;

                self.mappings.insert(handle, bytes);
                handle
            }
            WinFn::MapViewOfFile => {
                let Some(bytes) = self.mappings.get(&arg(0)) else {
                    return Some(self.fail(ERROR_INVALID_HANDLE));
                };

                if arg(1) != 4 {
                    return Some(self.fail(ERROR_ACCESS_DENIED));
                }

                let offset = ((arg(2) as u32 as u64) << 32) | arg(3) as u32 as u64;
                let Some(rest) = usize::try_from(offset).ok().and_then(|n| bytes.get(n..)) else {
                    return Some(self.fail(ERROR_INVALID_PARAMETER));
                };
                let count = if arg(4) == 0 {
                    rest.len()
                } else {
                    arg(4) as usize
                };
                let Some(bytes) = rest.get(..count) else {
                    return Some(self.fail(ERROR_INVALID_PARAMETER));
                };
                let Some(block) = ZeroedBlock::new(count.max(1), 8) else {
                    return Some(self.fail(ERROR_ACCESS_DENIED));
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
                    self.fail(ERROR_INVALID_PARAMETER)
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
