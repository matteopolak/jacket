//! The file, stream and directory calls of a POSIX C library, over any [`Files`].
//!
//! The table below describes each call once: the operation, its parameters, the names the
//! program's libraries give it and what it returns when it fails. [`answer`] turns the arguments
//! into the row's typed request and performs it. What a call keeps above
//! the descriptors, `FILE` streams and open directory streams, is here too, in [`CLibrary`].
use super::super::params::{AtFolder, GuestAddr, Mode, OpenFlags, Text, calls};
use super::super::posix::{Open, PosixAbi, StatSyscall, records};
use super::super::sandbox::guest::{read_bytes, read_uint, write_bytes, write_uint};
use super::{Errno, Failure, Fd, Files, Lock, Stamp, Standard, Whence};
use crate::fxhash::HashMap;

/// What a failed call returns, beside setting `errno`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fails {
    /// -1.
    MinusOne,
    /// A null pointer, or a count of nothing.
    Zero,
}

calls! {
    /// A file procedure of a POSIX C library.
    pub(in crate::interp) enum FileCall => FileRequest, fails: Fails;
    StreamOpen(path: Text, mode: Text) = "fopen" | "fopen64" => Fails::Zero,
    StreamOverDescriptor(fd: Fd) = "fdopen" => Fails::Zero,
    StreamClose(stream: GuestAddr) = "fclose" => Fails::MinusOne,
    StreamRead(out: GuestAddr, size: u64, items: u64, stream: GuestAddr) = "fread" => Fails::Zero,
    StreamWrite(from: GuestAddr, size: u64, items: u64, stream: GuestAddr) = "fwrite" => Fails::Zero,
    StreamFlush(stream: GuestAddr) = "fflush" => Fails::MinusOne,
    StreamFailed(stream: GuestAddr) = "ferror" => Fails::Zero,
    StreamAtEnd(stream: GuestAddr) = "feof" => Fails::Zero,
    StreamSeek(stream: GuestAddr, offset: i64, whence: i32) = "fseek" | "fseeko" | "fseeko64" => Fails::MinusOne,
    StreamTell(stream: GuestAddr) = "ftell" | "ftello" | "ftello64" => Fails::MinusOne,
    StreamRewind(stream: GuestAddr) = "rewind" => Fails::Zero,
    StreamDescriptor(stream: GuestAddr) = "fileno" => Fails::MinusOne,
    Open(path: Text, flags: OpenFlags, mode: Mode) = "open" | "open64" => Fails::MinusOne,
    OpenUnder(folder: AtFolder, path: Text, flags: OpenFlags, mode: Mode) = "openat" | "openat64" => Fails::MinusOne,
    Close(fd: Fd) = "close" => Fails::MinusOne,
    Read(fd: Fd, out: GuestAddr, count: u64) = "read" => Fails::MinusOne,
    Write(fd: Fd, from: GuestAddr, count: u64) = "write" => Fails::MinusOne,
    Seek(fd: Fd, offset: i64, whence: i32) = "lseek" | "lseek64" => Fails::MinusOne,
    Sync(fd: Fd) = "fsync" | "fdatasync" => Fails::MinusOne,
    Truncate(fd: Fd, length: i64) = "ftruncate" | "ftruncate64" => Fails::MinusOne,
    Lock(fd: Fd, operation: i32) = "flock" => Fails::MinusOne,
    Stat(path: Text, out: GuestAddr) = "stat" | "stat64" | "__stat64_time64" => Fails::MinusOne,
    LinkStat(path: Text, out: GuestAddr) = "lstat" | "lstat64" | "__lstat64_time64" => Fails::MinusOne,
    StatUnder(folder: AtFolder, path: Text, out: GuestAddr, flags: u64) = "fstatat" | "fstatat64" | "__fstatat64_time64" => Fails::MinusOne,
    DescriptorStat(fd: Fd, out: GuestAddr) = "fstat" | "fstat64" | "__fstat64_time64" => Fails::MinusOne,
    // The one call whose arguments do not follow from its row: the number picks the row the
    // rest belong to (`FileCall::read`).
    SystemCall() = "syscall" => Fails::MinusOne,
    Access(path: Text) = "access" => Fails::MinusOne,
    MakeDirectory(path: Text, mode: Mode) = "mkdir" => Fails::MinusOne,
    MakeTemporaryDirectory(template: Text) = "mkdtemp" => Fails::Zero,
    RemoveDirectory(path: Text) = "rmdir" => Fails::MinusOne,
    Unlink(path: Text) = "unlink" => Fails::MinusOne,
    Remove(path: Text) = "remove" => Fails::MinusOne,
    Rename(from: Text, to: Text) = "rename" => Fails::MinusOne,
    Link(from: Text, to: Text) = "link" => Fails::MinusOne,
    SymbolicLink(target: Text, path: Text) = "symlink" => Fails::MinusOne,
    ReadLink(path: Text, out: GuestAddr, size: u64) = "readlink" => Fails::MinusOne,
    ChangeMode(path: Text, mode: Mode) = "chmod" => Fails::MinusOne,
    ChangeDescriptorMode(fd: Fd, mode: Mode) = "fchmod" => Fails::MinusOne,
    SetTimes(folder: AtFolder, path: Text, times: GuestAddr, flags: i32) = "utimensat" => Fails::MinusOne,
    ChangeDirectory(path: Text) = "chdir" => Fails::MinusOne,
    WorkingDirectory(buffer: GuestAddr, size: u64) = "getcwd" => Fails::Zero,
    RealPath(path: Text, buffer: GuestAddr) = "realpath" | "realpath$DARWIN_EXTSN" => Fails::Zero,
    OpenDirectory(path: Text) = "opendir" => Fails::Zero,
    ReadDirectory(directory: GuestAddr) = "readdir" | "readdir64" => Fails::Zero,
    CloseDirectory(directory: GuestAddr) = "closedir" => Fails::MinusOne,
    Volume(path: Text, out: GuestAddr) = "statvfs" | "statvfs64" => Fails::MinusOne,
    DescriptorVolume(fd: Fd, out: GuestAddr) = "fstatvfs" | "fstatvfs64" => Fails::MinusOne,
}

impl FileCall {
    /// The request `args` make of this call. `None` for a `syscall` number that is not a file
    /// call.
    pub(in crate::interp) fn read(self, abi: PosixAbi, args: &[u64]) -> Option<FileRequest> {
        if self != FileCall::SystemCall {
            return Some(self.request(args));
        }

        // The stdlib reaches `struct stat` this way on arm64.
        let (&number, rest) = args.split_first()?;
        let call = match abi.stat_syscall(number)? {
            StatSyscall::Stat => FileCall::Stat,
            StatSyscall::Lstat => FileCall::LinkStat,
            StatSyscall::Fstat => FileCall::DescriptorStat,
            StatSyscall::Fstatat => FileCall::StatUnder,
        };

        Some(call.request(rest))
    }
}

/// A failed call: what it returns, and the `errno` the program then reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct Failed {
    pub returns: u64,
    pub errno: Errno,
}

/// A `FILE`: a descriptor and what the last reads and writes found.
#[derive(Debug)]
struct Stream {
    fd: Fd,
    at_end: bool,
    failed: bool,
}

#[derive(Debug)]
struct Directory {
    entries: Vec<super::Entry>,
    next: usize,
    /// The `struct dirent` each `readdir` fills.
    entry: u64,
}

/// What the C library keeps above the descriptors, by the address the program holds.
#[derive(Default)]
pub(in crate::interp) struct CLibrary {
    streams: HashMap<u64, Stream>,
    directories: HashMap<u64, Directory>,
}

impl CLibrary {
    /// Makes `handle` a stream over `fd`.
    pub(in crate::interp) fn add_stream(&mut self, handle: u64, fd: Fd) {
        self.streams.insert(
            handle,
            Stream {
                fd,
                at_end: false,
                failed: false,
            },
        );
    }
}

/// Who runs the program: its files, and the memory its C library hands it.
pub(in crate::interp) trait World {
    type Files: Files;

    fn files(&mut self) -> &mut Self::Files;
    fn library(&mut self) -> &mut CLibrary;

    /// The program's C library.
    fn abi(&self) -> PosixAbi;

    /// A zeroed block of the program's memory, until [`World::release`].
    fn block(&mut self, size: usize) -> Option<u64>;

    fn release(&mut self, address: u64);

    /// A block the program's own `free` releases; `None` where there is none to give.
    fn allocation(&mut self, size: usize) -> Option<u64>;

    /// Bytes for the standard output or, when `error`, the standard error.
    fn output(&mut self, bytes: &[u8], error: bool);
}

/// The string at `text`; no system takes a null one.
fn path(text: Text) -> super::Result<Vec<u8>> {
    text.bytes().ok_or_else(|| Errno::INVAL.into())
}

/// Whether the `*at` call's `path` is relative to the open folder `dir`, not to the working one.
fn under_directory(abi: PosixAbi, folder: AtFolder, path: &[u8]) -> bool {
    !path.starts_with(b"/") && i64::from(folder.0) != abi.at_working_directory()
}

/// Writes `text` and its terminator at `address`.
fn put_text(address: u64, text: &[u8]) {
    write_bytes(address, text);
    write_uint(address + text.len() as u64, 1, 0);
}

const CHUNK: usize = 16 * 1024;

/// Reads at most `count` bytes of `fd` into the program's memory at `out`.
fn read_to<W: World>(world: &mut W, fd: Fd, out: u64, count: u64) -> super::Result<u64> {
    // No larger than the read asks for: a program reads a few bytes far more often than many.
    let (mut small, mut large) = ([0u8; 256], Vec::new());
    let chunk: &mut [u8] = if count <= small.len() as u64 {
        &mut small[..count as usize]
    } else {
        large.resize(count.min(CHUNK as u64) as usize, 0);
        &mut large
    };
    let mut done = 0;

    loop {
        let want = chunk.len().min((count - done) as usize);
        let got = world.files().read(fd, &mut chunk[..want])?;

        write_bytes(out + done, &chunk[..got]);
        done += got as u64;

        // A short read is all there is for now: a pipe or a terminal would wait for more.
        if got < want || done == count {
            return Ok(done);
        }
    }
}

/// Writes the program's `count` bytes at `from` to `fd`.
fn write_from<W: World>(world: &mut W, fd: Fd, from: u64, count: u64) -> super::Result<u64> {
    let bytes = read_bytes(from, count as usize);

    match world.files().standard(fd) {
        Some(stream @ (Standard::Output | Standard::Error)) => {
            world.output(&bytes, stream == Standard::Error);
            Ok(count)
        }
        _ => Ok(world.files().write(fd, &bytes)? as u64),
    }
}

/// `fopen`'s modes: `r`, `w` or `a`, then `+`, `b`, `x` and `e`.
fn stream_mode(mode: &[u8]) -> super::Result<Open> {
    let update = mode.contains(&b'+');
    let first = mode.first().copied();

    if !matches!(first, Some(b'r' | b'w' | b'a')) {
        return Err(Errno::INVAL.into());
    }

    let writes = first != Some(b'r');

    Ok(Open {
        read: update || !writes,
        write: update || writes,
        create: writes,
        exclusive: writes && mode.contains(&b'x'),
        truncate: first == Some(b'w'),
        append: first == Some(b'a'),
        ..Open::default()
    })
}

/// A new `FILE` over `fd`.
fn new_stream<W: World>(world: &mut W, fd: Fd) -> super::Result<u64> {
    let handle = world.block(256).ok_or(Errno::NOSPC)?;

    world.library().add_stream(handle, fd);
    Ok(handle)
}

fn stream<W: World>(world: &mut W, handle: u64) -> super::Result<&mut Stream> {
    Ok(world
        .library()
        .streams
        .get_mut(&handle)
        .ok_or(Errno::BADF)?)
}

/// The descriptor of the stream at `handle`.
fn descriptor_of<W: World>(world: &mut W, handle: u64) -> super::Result<Fd> {
    Ok(stream(world, handle)?.fd)
}

/// Moves the stream at `handle`, which is then not at its end.
fn seek_stream<W: World>(
    world: &mut W,
    handle: u64,
    offset: i64,
    whence: Whence,
) -> super::Result<()> {
    let fd = descriptor_of(world, handle)?;

    world.files().seek(fd, offset, whence)?;
    stream(world, handle)?.at_end = false;
    Ok(())
}

fn whence(number: i32) -> super::Result<Whence> {
    match number {
        0 => Ok(Whence::Start),
        1 => Ok(Whence::Current),
        2 => Ok(Whence::End),
        _ => Err(Errno::INVAL.into()),
    }
}

fn fill_stat<W: World>(
    world: &mut W,
    record: super::Result<records::FileStat>,
    out: u64,
) -> super::Result<u64> {
    records::fill_stat(world.abi(), out, &record?);
    Ok(0)
}

/// `utimensat`'s two `struct timespec`s at `times`, or now for both when it is null.
fn stamps(abi: PosixAbi, times: u64) -> super::Result<[Stamp; 2]> {
    let (now, omit) = abi.utime_now_and_omit();

    if times == 0 {
        return Ok([Stamp::Now; 2]);
    }

    let stamp = |index: u64| {
        let seconds = read_uint(times + 16 * index, 8);
        let nanos = read_uint(times + 16 * index + 8, 8) as i64;

        if nanos == now {
            Ok(Stamp::Now)
        } else if nanos == omit {
            Ok(Stamp::Keep)
        } else {
            u32::try_from(nanos)
                .ok()
                .filter(|&nanos| nanos < 1_000_000_000)
                .map(|nanos| Stamp::At(seconds, nanos))
                .ok_or(Failure::Errno(Errno::INVAL))
        }
    };

    Ok([stamp(0)?, stamp(1)?])
}

/// Answers `call` with the arguments `args`, reaching the program's memory through `guest`.
/// `None` when this world has no answer for these arguments.
pub(in crate::interp) fn answer<W: World>(
    world: &mut W,
    call: FileCall,
    args: &[u64],
) -> Option<std::result::Result<u64, Failed>> {
    let request = call.read(world.abi(), args)?;

    serve(world, call, request)
}

/// Performs `request`, read from the arguments of `call`.
pub(in crate::interp) fn serve<W: World>(
    world: &mut W,
    call: FileCall,
    request: FileRequest,
) -> Option<std::result::Result<u64, Failed>> {
    match perform(world, request) {
        Ok(value) => Some(Ok(value)),
        Err(Failure::Errno(errno)) => Some(Err(Failed {
            returns: match call.fails() {
                Fails::MinusOne => u64::MAX,
                Fails::Zero => 0,
            },
            errno,
        })),
        Err(Failure::Refused) => None,
    }
}

fn done(result: super::Result<()>) -> super::Result<u64> {
    result.map(|()| 0)
}

/// `fread` or `fwrite`: `size * items` bytes between the program's memory and the stream.
fn transfer<W: World>(
    world: &mut W,
    reading: bool,
    memory: GuestAddr,
    size: u64,
    items: u64,
    handle: GuestAddr,
) -> super::Result<u64> {
    let count = size.checked_mul(items).ok_or(Errno::INVAL)?;

    if count == 0 {
        return Ok(0);
    }

    let fd = descriptor_of(world, handle.0)?;
    let moved = if reading {
        read_to(world, fd, memory.0, count)
    } else {
        write_from(world, fd, memory.0, count)
    };
    let stream = stream(world, handle.0)?;

    match moved {
        Ok(moved) => {
            stream.at_end |= reading && moved < count;
            Ok(moved / size)
        }
        Err(failure) => {
            stream.failed = true;
            Err(failure)
        }
    }
}

/// The C library's streams, over the descriptors.
fn stream_call<W: World>(world: &mut W, request: FileRequest) -> super::Result<u64> {
    use FileRequest as R;

    match request {
        R::StreamOpen {
            path: name,
            mode,
        } => {
            let open = stream_mode(&path(mode)?)?;
            let fd = world.files().open(&path(name)?, open, 0o666)?;

            new_stream(world, fd)
        }
        // The descriptor keeps the access it was opened with, whatever the mode says.
        R::StreamOverDescriptor {
            fd,
        } => {
            if !world.files().is_open(fd) {
                return Err(Errno::BADF.into());
            }

            new_stream(world, fd)
        }
        R::StreamClose {
            stream: handle,
        } => {
            let fd = descriptor_of(world, handle.0)?;

            world.library().streams.remove(&handle.0);
            world.release(handle.0);
            done(world.files().close(fd))
        }
        R::StreamRead {
            out,
            size,
            items,
            stream,
        } => transfer(world, true, out, size, items, stream),
        R::StreamWrite {
            from,
            size,
            items,
            stream,
        } => transfer(world, false, from, size, items, stream),
        // Writes go to the file at once.
        R::StreamFlush {
            stream: handle,
        } => match handle.0 {
            0 => Ok(0),
            handle => done(stream(world, handle).map(|_| ())),
        },
        R::StreamFailed {
            stream: handle,
        } => Ok(u64::from(stream(world, handle.0)?.failed)),
        R::StreamAtEnd {
            stream: handle,
        } => Ok(u64::from(stream(world, handle.0)?.at_end)),
        R::StreamSeek {
            stream,
            offset,
            whence: from,
        } => done(seek_stream(world, stream.0, offset, whence(from)?)),
        R::StreamRewind {
            stream: handle,
        } => {
            seek_stream(world, handle.0, 0, Whence::Start)?;
            stream(world, handle.0)?.failed = false;
            Ok(0)
        }
        R::StreamTell {
            stream,
        } => {
            let fd = descriptor_of(world, stream.0)?;

            world.files().seek(fd, 0, Whence::Current)
        }
        R::StreamDescriptor {
            stream,
        } => Ok(descriptor_of(world, stream.0)?.0 as u64),
        _ => Err(Failure::Refused),
    }
}

fn open_file<W: World>(
    world: &mut W,
    name: &[u8],
    flags: OpenFlags,
    mode: Mode,
) -> super::Result<u64> {
    let (open, _) = world.abi().decode_open(u64::from(flags.0));
    let fd = world.files().open(name, open, mode.0)?;

    Ok(fd.0 as u64)
}

fn stat_path<W: World>(
    world: &mut W,
    name: Text,
    follow: bool,
    out: GuestAddr,
) -> super::Result<u64> {
    let record = world.files().stat(&path(name)?, follow);

    fill_stat(world, record, out.0)
}

/// The working folder, folder listings and volumes.
fn folder_call<W: World>(world: &mut W, request: FileRequest) -> super::Result<u64> {
    use FileRequest as R;

    match request {
        R::ChangeDirectory {
            path: name,
        } => done(world.files().set_working_directory(&path(name)?)),
        R::WorkingDirectory {
            buffer,
            size,
        } => {
            let folder = world.files().working_directory()?;
            let length = folder.len() + 1;

            if buffer.0 != 0 && size == 0 {
                return Err(Errno::INVAL.into());
            }

            if size != 0 && length as u64 > size {
                return Err(Errno::RANGE.into());
            }

            // With no buffer, the C library allocates one.
            let out = match buffer.0 {
                0 => world.allocation(length).ok_or(Failure::Refused)?,
                buffer => buffer,
            };

            put_text(out, &folder);
            Ok(out)
        }
        R::RealPath {
            path: name,
            buffer,
        } => {
            let full = world.files().real_path(&path(name)?)?;
            // The caller's buffer holds `PATH_MAX` bytes.
            let out = match buffer.0 {
                0 => world.allocation(full.len() + 1).ok_or(Failure::Refused)?,
                buffer => buffer,
            };

            put_text(out, &full);
            Ok(out)
        }
        R::OpenDirectory {
            path: name,
        } => {
            let entries = world.files().read_directory(&path(name)?)?;
            let handle = world.block(16).ok_or(Errno::NOSPC)?;
            let size = records::dirent_size(world.abi());
            let entry = world.block(size).ok_or(Errno::NOSPC)?;

            world.library().directories.insert(
                handle,
                Directory {
                    entries,
                    next: 0,
                    entry,
                },
            );
            Ok(handle)
        }
        R::ReadDirectory {
            directory: handle,
        } => {
            let abi = world.abi();
            let directory = world
                .library()
                .directories
                .get_mut(&handle.0)
                .ok_or(Errno::BADF)?;
            let Some(entry) = directory.entries.get(directory.next) else {
                return Ok(0);
            };

            directory.next += 1;
            records::fill_dirent(
                abi,
                directory.entry,
                &records::DirEntry {
                    inode: entry.inode,
                    next: directory.next as u64,
                    kind: entry.kind,
                    name: &entry.name,
                },
            );
            Ok(directory.entry)
        }
        R::CloseDirectory {
            directory: handle,
        } => {
            let directory = world
                .library()
                .directories
                .remove(&handle.0)
                .ok_or(Errno::BADF)?;

            world.release(directory.entry);
            world.release(handle.0);
            Ok(0)
        }
        R::Volume {
            path: name,
            out,
        } => {
            let volume = world.files().volume(&path(name)?)?;

            records::fill_volume(world.abi(), out.0, &volume);
            Ok(0)
        }
        R::DescriptorVolume {
            fd,
            out,
        } => {
            let path = world.files().descriptor_path(fd)?;
            let volume = world.files().volume(&path)?;

            records::fill_volume(world.abi(), out.0, &volume);
            Ok(0)
        }
        _ => Err(Failure::Refused),
    }
}

fn perform<W: World>(world: &mut W, request: FileRequest) -> super::Result<u64> {
    use FileRequest as R;

    match request {
        R::StreamOpen {
            ..
        }
        | R::StreamOverDescriptor {
            ..
        }
        | R::StreamClose {
            ..
        }
        | R::StreamRead {
            ..
        }
        | R::StreamWrite {
            ..
        }
        | R::StreamFlush {
            ..
        }
        | R::StreamFailed {
            ..
        }
        | R::StreamAtEnd {
            ..
        }
        | R::StreamSeek {
            ..
        }
        | R::StreamRewind {
            ..
        }
        | R::StreamTell {
            ..
        }
        | R::StreamDescriptor {
            ..
        } => stream_call(world, request),
        R::Open {
            path: name,
            flags,
            mode,
        } => open_file(world, &path(name)?, flags, mode),
        // Only a relative path depends on the folder.
        R::OpenUnder {
            folder,
            path: name,
            flags,
            mode,
        } => {
            let name = path(name)?;

            if !under_directory(world.abi(), folder, &name) {
                return open_file(world, &name, flags, mode);
            }

            let (open, _) = world.abi().decode_open(u64::from(flags.0));
            let folder = Fd(folder.0);
            let fd = world.files().open_under(folder, &name, open, mode.0)?;

            Ok(fd.0 as u64)
        }
        R::StatUnder {
            folder,
            path: name,
            out,
            flags,
        } => {
            let name = path(name)?;
            let follow = flags & world.abi().at_no_follow() == 0;
            let record = if under_directory(world.abi(), folder, &name) {
                world.files().stat_under(Fd(folder.0), &name, follow)
            } else {
                world.files().stat(&name, follow)
            };

            fill_stat(world, record, out.0)
        }
        R::Close {
            fd,
        } => done(world.files().close(fd)),
        R::Read {
            fd,
            out,
            count,
        } => read_to(world, fd, out.0, count),
        R::Write {
            fd,
            from,
            count,
        } => write_from(world, fd, from.0, count),
        R::Seek {
            fd,
            offset,
            whence: from,
        } => {
            let from = whence(from)?;

            world.files().seek(fd, offset, from)
        }
        R::Sync {
            fd,
        } => done(world.files().sync(fd)),
        R::Truncate {
            fd,
            length,
        } => done(world.files().set_length(fd, length)),
        // `LOCK_SH` 1, `LOCK_EX` 2, `LOCK_NB` 4 and `LOCK_UN` 8, on Linux and macOS alike.
        R::Lock {
            fd,
            operation,
        } => {
            let lock = match operation & !4 {
                1 => Lock::Shared,
                2 => Lock::Exclusive,
                8 => Lock::Unlock,
                _ => return Err(Errno::INVAL.into()),
            };

            done(world.files().lock(fd, lock, operation & 4 == 0))
        }
        R::Stat {
            path,
            out,
        } => stat_path(world, path, true, out),
        R::LinkStat {
            path,
            out,
        } => stat_path(world, path, false, out),
        R::DescriptorStat {
            fd,
            out,
        } => {
            let record = world.files().descriptor_stat(fd);

            fill_stat(world, record, out.0)
        }
        // `FileCall::read` made it the call its number names.
        R::SystemCall {} => Err(Failure::Refused),
        // Every file the program can name it may also use.
        R::Access {
            path: name,
        } => done(world.files().stat(&path(name)?, true).map(|_| ())),
        R::MakeDirectory {
            path: name,
            mode,
        } => done(world.files().make_directory(&path(name)?, mode.0)),
        R::MakeTemporaryDirectory {
            template,
        } => {
            let text = path(template)?;
            let name = world.files().make_temporary_directory(&text)?;
            let GuestAddr(at) = template.0;

            write_bytes(at + (text.len() - name.len()) as u64, &name);
            Ok(at)
        }
        R::RemoveDirectory {
            path: name,
        } => done(world.files().remove_directory(&path(name)?)),
        // Darwin forbids what Linux says is the wrong kind of file.
        R::Unlink {
            path: name,
        } => match world.files().unlink(&path(name)?) {
            Err(Failure::Errno(Errno::ISDIR)) if world.abi().darwin() => Err(Errno::PERM.into()),
            result => done(result),
        },
        R::Remove {
            path: name,
        } => {
            let name = path(name)?;
            let folder = world
                .files()
                .stat(&name, false)
                .is_ok_and(|record| record.mode & records::S_IFMT == records::S_IFDIR);

            done(if folder {
                world.files().remove_directory(&name)
            } else {
                world.files().unlink(&name)
            })
        }
        R::Rename {
            from,
            to,
        } => done(world.files().rename(&path(from)?, &path(to)?)),
        R::Link {
            from,
            to,
        } => done(world.files().hard_link(&path(from)?, &path(to)?)),
        R::SymbolicLink {
            target,
            path: name,
        } => done(world.files().symbolic_link(&path(target)?, &path(name)?)),
        // The text cut to the buffer's size, with no terminator.
        R::ReadLink {
            path: name,
            out,
            size,
        } => {
            let text = world.files().read_link(&path(name)?)?;
            let bytes = &text[..text.len().min(size as usize)];

            write_bytes(out.0, bytes);
            Ok(bytes.len() as u64)
        }
        R::ChangeMode {
            path: name,
            mode,
        } => done(world.files().set_mode(&path(name)?, mode.0)),
        R::ChangeDescriptorMode {
            fd,
            mode,
        } => done(world.files().set_descriptor_mode(fd, mode.0)),
        // Relative to the working directory, and following a link, only.
        R::SetTimes {
            folder,
            path: name,
            times,
            flags,
        } => {
            let abi = world.abi();

            if i64::from(folder.0) != abi.at_working_directory() || flags != 0 {
                return Err(Failure::Refused);
            }

            let [accessed, modified] = stamps(abi, times.0)?;

            done(world.files().set_times(&path(name)?, accessed, modified))
        }
        R::ChangeDirectory {
            ..
        }
        | R::WorkingDirectory {
            ..
        }
        | R::RealPath {
            ..
        }
        | R::OpenDirectory {
            ..
        }
        | R::ReadDirectory {
            ..
        }
        | R::CloseDirectory {
            ..
        }
        | R::Volume {
            ..
        }
        | R::DescriptorVolume {
            ..
        } => folder_call(world, request),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwins_x86_64_names_are_answered() {
        for symbol in ["stat", "lstat", "fstat", "opendir", "readdir"] {
            let darwin = format!("{symbol}$INODE64");

            assert_eq!(FileCall::from_name(&darwin), FileCall::from_name(symbol));
            assert!(FileCall::from_name(&darwin).is_some(), "{darwin}");
        }
    }
}
