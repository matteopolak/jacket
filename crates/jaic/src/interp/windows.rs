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
use super::sandbox::symbols::{WinFn, WinRequest};
use super::sandbox::{absolute, join};
use super::windows_memory::VirtualMemory;
use crate::fxhash::HashMap;
use crate::interp::calendar::{DateTime, SECONDS_PER_DAY};
use crate::interp::clock::{Clock, ClockKind};
use crate::interp::environment::Environment;
use crate::interp::windows_types::{Handle, WinError};

mod on_files;

/// What a Win32 call needs of the machine or sandbox it is answered by.
pub(super) trait WindowsBackend: Environment {
    type Files: Files;

    fn files(&mut self) -> &mut Self::Files;
    fn write(&mut self, bytes: &[u8], stderr: bool);

    /// The time of this world.
    fn clock(&mut self) -> &mut impl Clock;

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

/// 1970-01-01 as a `FILETIME`.
const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;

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

        let request = fun.read(args);

        self.windows_text_and_time(backend, &request)
            .or_else(|| self.windows_paths(backend, &request))
            .or_else(|| self.windows_handles(backend, &request))
            .or_else(|| self.windows_mappings(backend, &request))
            .or_else(|| self.windows_memory(&request))
    }

    /// Error codes, code page conversion and the clocks.
    fn windows_text_and_time(
        &mut self,
        backend: &mut impl WindowsBackend,
        request: &WinRequest,
    ) -> Option<u64> {
        use WinRequest as R;


        Some(match *request {
            R::GetLastError {} => u64::from(self.last_error.0),
            // No text for an error code: the standard library then reports the code alone.
            R::FormatMessageW {} => 0,
            R::SetLastError {
                code,
            } => {
                self.last_error = WinError(code);
                0
            }
            // Unanswered where this machine's generator cannot be read.
            R::BCryptGenRandom {
                algorithm: _,
                buffer_at,
                wanted,
                flags: _,
            } => {
                let bytes = backend.random(wanted as usize)?;

                super::sandbox::guest::write_bytes(buffer_at.0, &bytes);
                0
            }
            R::GetEnvironmentVariableA {
                name_at,
                buffer_at,
                capacity,
            } => {
                let name = counted(name_at.0, -1, 1);
                let name = String::from_utf8_lossy(&name);
                let value = backend.variable(name.trim_end_matches('\0'));

                self.put_variable(value, buffer_at.0, u64::from(capacity), 1)
            }
            R::GetEnvironmentVariableW {
                name_at,
                buffer_at,
                capacity,
            } => {
                let value = backend.variable(&wide_string(name_at.0));
                let units = value.map(|v| {
                    let text = String::from_utf8_lossy(&v);

                    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
                });

                self.put_variable(units, buffer_at.0, u64::from(capacity), 2)
            }
            // Every code page is taken as UTF-8.
            R::MultiByteToWideChar {
                code_page: _,
                flags: _,
                text_at,
                text_length,
                wide_at,
                wide_length,
            } => {
                let text = counted(text_at.0, i64::from(text_length), 1);
                let wide: Vec<u16> = String::from_utf8_lossy(&text).encode_utf16().collect();

                put_counted(&wide, wide_at.0, i64::from(wide_length))
                    .unwrap_or_else(|error| self.fail(error))
            }
            R::WideCharToMultiByte {
                code_page: _,
                flags: _,
                wide_at,
                wide_length,
                text_at,
                text_length,
                default_at: _,
                used_at: _,
            } => {
                let wide = counted(wide_at.0, i64::from(wide_length), 2);
                let units: Vec<u16> = wide
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                let text = String::from_utf16_lossy(&units).into_bytes();

                put_counted(&text, text_at.0, i64::from(text_length))
                    .unwrap_or_else(|error| self.fail(error))
            }
            R::GetSystemTimeAsFileTime {
                time_at,
            }
            | R::GetSystemTimePreciseAsFileTime {
                time_at,
            } => {
                // FILETIME: 100 ns ticks since 1601.
                let now = backend.clock().read(ClockKind::Realtime)?;

                write_u64(time_at.0, now.as_nanos() as u64 / 100 + FILETIME_UNIX_EPOCH);
                0
            }
            R::FileTimeToSystemTime {
                time_at,
                system_at,
            } => {
                let ticks = super::sandbox::guest::read_u64(time_at.0);

                write_system_time(system_at.0, ticks);
                1
            }
            R::SystemTimeToFileTime {
                system_at,
                time_at,
            } => match read_system_time(system_at.0) {
                Some(ticks) => {
                    write_u64(time_at.0, ticks);
                    1
                }
                None => self.fail(WinError::INVALID_PARAMETER),
            },
            // The zone argument is not read: a program passes null, for the machine's own.
            R::SystemTimeToTzSpecificLocalTimeEx {
                zone_at: _,
                from_at,
                to_at,
            }
            | R::TzSpecificLocalTimeToSystemTimeEx {
                zone_at: _,
                from_at,
                to_at,
            } => {
                let Some(ticks) = read_system_time(from_at.0) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };
                let seconds = (ticks / 10_000_000) as i64 - DAYS_TO_UNIX_EPOCH * SECONDS_PER_DAY;
                let clock = backend.clock();
                let mut offset = |at| clock.zone(at).map(|zone| zone.offset);
                let shift = if matches!(request, R::SystemTimeToTzSpecificLocalTimeEx { .. }) {
                    offset(seconds)
                } else {
                    // The offset at the instant this local time names.
                    offset(seconds)
                        .and_then(|near| offset(seconds - near))
                        .map(|ahead| -ahead)
                };
                let Some(shift) = shift else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };

                write_system_time(to_at.0, ticks.saturating_add_signed(shift * 10_000_000));
                1
            }
            R::QueryPerformanceCounter {
                count_at,
            } => {
                let now = backend.clock().read(ClockKind::Monotonic)?;

                write_u64(count_at.0, now.as_nanos() as u64 / 100);
                1
            }
            R::QueryPerformanceFrequency {
                frequency_at,
            } => {
                write_u64(frequency_at.0, PERFORMANCE_FREQUENCY);
                1
            }
            _ => return None,
        })
    }

    /// Address space: reservations, committed pages and their protection.
    fn windows_memory(&mut self, request: &WinRequest) -> Option<u64> {
        use WinRequest as R;

        let result = match *request {
            R::GetSystemInfo {
                info_at,
            } => {
                VirtualMemory::system_info(info_at.0);
                return Some(0);
            }
            R::VirtualAlloc {
                address,
                size,
                kind,
                protection,
            } => self
                .memory
                .alloc(address.0, size, u64::from(kind), u64::from(protection)),
            R::VirtualProtect {
                address,
                size,
                protection,
                old_at,
            } => self
                .memory
                .protect(address.0, size, u64::from(protection), old_at.0),
            R::VirtualFree {
                address,
                size,
                kind,
            } => self.memory.free(address.0, size, u64::from(kind)),
            _ => return None,
        };

        Some(result.unwrap_or_else(|error| self.fail(error)))
    }
}

/// The days from 1601-01-01 to 1970-01-01.
const DAYS_TO_UNIX_EPOCH: i64 = 134_774;

/// Writes the `SYSTEMTIME` at `at` for `ticks` of 100 ns since 1601.
fn write_system_time(at: u64, ticks: u64) {
    let seconds = (ticks / 10_000_000) as i64 - DAYS_TO_UNIX_EPOCH * SECONDS_PER_DAY;
    let time = DateTime::at(seconds);
    let fields = [
        time.year,
        time.month,
        time.weekday(),
        time.day,
        time.hour,
        time.minute,
        time.second,
        (ticks / 10_000 % 1_000) as i64,
    ];

    for (i, field) in fields.iter().enumerate() {
        super::sandbox::guest::write_bytes(at + 2 * i as u64, &(*field as u16).to_le_bytes());
    }
}

/// The ticks of 100 ns since 1601 of the `SYSTEMTIME` at `at`, if it names a day.
fn read_system_time(at: u64) -> Option<u64> {
    let bytes = read_bytes(at, 16);
    let field = |i: usize| i64::from(u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]));
    let time = DateTime {
        year: field(0),
        month: field(1),
        day: field(3),
        hour: field(4),
        minute: field(5),
        second: field(6),
    };

    if !(1..=12).contains(&time.month) || !(1..=31).contains(&time.day) || time.year < 1601 {
        return None;
    }

    let seconds = time.seconds() + DAYS_TO_UNIX_EPOCH * SECONDS_PER_DAY;

    u64::try_from(seconds * 1_000 + field(7))
        .ok()
        .map(|ms| ms * 10_000)
}
