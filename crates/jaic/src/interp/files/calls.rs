//! The file, stream and directory calls of a POSIX C library, over any [`Files`].
//!
//! The table below describes each call once: the operation, the names the program's libraries
//! give it (Darwin's `$INODE64` ending is dropped before a name is looked up) and what it returns
//! when it fails. [`answer`] reads each one's arguments and performs it. What a call keeps above
//! the descriptors, `FILE` streams and open directory streams, is here too, in [`CLibrary`].
use super::super::posix::{Open, PosixAbi, StatSyscall, records};
use super::super::sandbox::guest::{read_bytes, read_u8, read_uint, write_bytes, write_uint};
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

macro_rules! file_calls {
    ($($call:ident = $($name:literal)|+ => $fails:ident,)+) => {
        /// A file procedure of a POSIX C library.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::interp) enum FileCall {
            $($call,)+
        }

        impl FileCall {
            pub(in crate::interp) fn from_name(symbol: &str) -> Option<FileCall> {
                let symbol = symbol.strip_suffix("$INODE64").unwrap_or(symbol);

                Some(match symbol {
                    $($($name)|+ => FileCall::$call,)+
                    _ => return None,
                })
            }

            fn fails(self) -> Fails {
                match self {
                    $(FileCall::$call => Fails::$fails,)+
                }
            }
        }
    };
}

file_calls! {
    StreamOpen = "fopen" | "fopen64" => Zero,
    StreamOverDescriptor = "fdopen" => Zero,
    StreamClose = "fclose" => MinusOne,
    StreamRead = "fread" => Zero,
    StreamWrite = "fwrite" => Zero,
    StreamFlush = "fflush" => MinusOne,
    StreamFailed = "ferror" => Zero,
    StreamAtEnd = "feof" => Zero,
    StreamSeek = "fseek" | "fseeko" | "fseeko64" => MinusOne,
    StreamTell = "ftell" | "ftello" | "ftello64" => MinusOne,
    StreamRewind = "rewind" => Zero,
    StreamDescriptor = "fileno" => MinusOne,
    Open = "open" | "open64" => MinusOne,
    OpenUnder = "openat" | "openat64" => MinusOne,
    Close = "close" => MinusOne,
    Read = "read" => MinusOne,
    Write = "write" => MinusOne,
    Seek = "lseek" | "lseek64" => MinusOne,
    Sync = "fsync" | "fdatasync" => MinusOne,
    Truncate = "ftruncate" | "ftruncate64" => MinusOne,
    Lock = "flock" => MinusOne,
    Stat = "stat" | "stat64" | "__stat64_time64" => MinusOne,
    LinkStat = "lstat" | "lstat64" | "__lstat64_time64" => MinusOne,
    StatUnder = "fstatat" | "fstatat64" | "__fstatat64_time64" => MinusOne,
    DescriptorStat = "fstat" | "fstat64" | "__fstat64_time64" => MinusOne,
    SystemCall = "syscall" => MinusOne,
    Access = "access" => MinusOne,
    MakeDirectory = "mkdir" => MinusOne,
    MakeTemporaryDirectory = "mkdtemp" => Zero,
    RemoveDirectory = "rmdir" => MinusOne,
    Unlink = "unlink" => MinusOne,
    Remove = "remove" => MinusOne,
    Rename = "rename" => MinusOne,
    Link = "link" => MinusOne,
    SymbolicLink = "symlink" => MinusOne,
    ReadLink = "readlink" => MinusOne,
    ChangeMode = "chmod" => MinusOne,
    ChangeDescriptorMode = "fchmod" => MinusOne,
    SetTimes = "utimensat" => MinusOne,
    ChangeDirectory = "chdir" => MinusOne,
    WorkingDirectory = "getcwd" => Zero,
    RealPath = "realpath" | "realpath$DARWIN_EXTSN" => Zero,
    OpenDirectory = "opendir" => Zero,
    ReadDirectory = "readdir" | "readdir64" => Zero,
    CloseDirectory = "closedir" => MinusOne,
    Volume = "statvfs" | "statvfs64" => MinusOne,
    DescriptorVolume = "fstatvfs" | "fstatvfs64" => MinusOne,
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

/// The arguments of one call, read as the C types its parameters have.
struct Args<'a>(&'a [u64]);

impl Args<'_> {
    fn word(&self, index: usize) -> u64 {
        self.0.get(index).copied().unwrap_or(0)
    }

    fn int(&self, index: usize) -> i32 {
        self.word(index) as u32 as i32
    }

    fn fd(&self, index: usize) -> Fd {
        Fd::from_arg(self.word(index))
    }

    fn mode(&self, index: usize) -> u32 {
        self.word(index) as u32 & 0o7777
    }

    /// A zero-terminated string; no system takes a null one.
    fn text(&self, index: usize) -> super::Result<Vec<u8>> {
        match self.word(index) {
            0 => Err(Errno::INVAL.into()),
            address => Ok(text_at(address)),
        }
    }
}

/// Whether the `*at` call's `path` is relative to the open folder `dir`, not to the working one.
fn under_directory(abi: PosixAbi, dir: i32, path: &[u8]) -> bool {
    !path.starts_with(b"/") && i64::from(dir) != abi.at_working_directory()
}

fn text_at(address: u64) -> Vec<u8> {
    let mut bytes = Vec::new();

    loop {
        match read_u8(address + bytes.len() as u64) {
            0 => break,
            byte => bytes.push(byte),
        }
    }

    bytes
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
    match perform(world, call, &Args(args)) {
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

/// The C library's streams, over the descriptors.
fn stream_call<W: World>(world: &mut W, call: FileCall, args: &Args) -> super::Result<u64> {
    let done = |result: super::Result<()>| result.map(|()| 0);

    match call {
        FileCall::StreamOpen => {
            let open = stream_mode(&args.text(1)?)?;
            let fd = world.files().open(&args.text(0)?, open, 0o666)?;

            new_stream(world, fd)
        }
        // The descriptor keeps the access it was opened with, whatever the mode says.
        FileCall::StreamOverDescriptor => {
            let fd = args.fd(0);

            if !world.files().is_open(fd) {
                return Err(Errno::BADF.into());
            }

            new_stream(world, fd)
        }
        FileCall::StreamClose => {
            let handle = args.word(0);
            let fd = descriptor_of(world, handle)?;

            world.library().streams.remove(&handle);
            world.release(handle);
            done(world.files().close(fd))
        }
        FileCall::StreamRead | FileCall::StreamWrite => {
            let (size, items, handle) = (args.word(1), args.word(2), args.word(3));
            let count = size.checked_mul(items).ok_or(Errno::INVAL)?;

            if count == 0 {
                return Ok(0);
            }

            let fd = descriptor_of(world, handle)?;
            let moved = if call == FileCall::StreamRead {
                read_to(world, fd, args.word(0), count)
            } else {
                write_from(world, fd, args.word(0), count)
            };
            let stream = stream(world, handle)?;

            match moved {
                Ok(moved) => {
                    stream.at_end |= call == FileCall::StreamRead && moved < count;
                    Ok(moved / size)
                }
                Err(failure) => {
                    stream.failed = true;
                    Err(failure)
                }
            }
        }
        // Writes go to the file at once.
        FileCall::StreamFlush => match args.word(0) {
            0 => Ok(0),
            handle => done(stream(world, handle).map(|_| ())),
        },
        FileCall::StreamFailed => Ok(u64::from(stream(world, args.word(0))?.failed)),
        FileCall::StreamAtEnd => Ok(u64::from(stream(world, args.word(0))?.at_end)),
        FileCall::StreamSeek => {
            let from = whence(args.int(2))?;

            done(seek_stream(world, args.word(0), args.word(1) as i64, from))
        }
        FileCall::StreamRewind => {
            let handle = args.word(0);

            seek_stream(world, handle, 0, Whence::Start)?;
            stream(world, handle)?.failed = false;
            Ok(0)
        }
        FileCall::StreamTell => {
            let fd = descriptor_of(world, args.word(0))?;

            world.files().seek(fd, 0, Whence::Current)
        }
        FileCall::StreamDescriptor => Ok(descriptor_of(world, args.word(0))?.0 as u64),
        _ => Err(Failure::Refused),
    }
}

fn perform<W: World>(world: &mut W, call: FileCall, args: &Args) -> super::Result<u64> {
    let done = |result: super::Result<()>| result.map(|()| 0);

    match call {
        FileCall::StreamOpen
        | FileCall::StreamOverDescriptor
        | FileCall::StreamClose
        | FileCall::StreamRead
        | FileCall::StreamWrite
        | FileCall::StreamFlush
        | FileCall::StreamFailed
        | FileCall::StreamAtEnd
        | FileCall::StreamSeek
        | FileCall::StreamRewind
        | FileCall::StreamTell
        | FileCall::StreamDescriptor => stream_call(world, call, args),
        FileCall::Open => {
            let (open, _) = world.abi().decode_open(u64::from(args.int(1) as u32));
            let fd = world.files().open(&args.text(0)?, open, args.mode(2))?;

            Ok(fd.0 as u64)
        }
        // `openat(dir, path, flags, mode)`: only a relative path depends on `dir`.
        FileCall::OpenUnder => {
            let rest = Args(args.0.get(1..).unwrap_or_default());
            let path = rest.text(0)?;

            if !under_directory(world.abi(), args.int(0), &path) {
                return perform(world, FileCall::Open, &rest);
            }

            let (open, _) = world.abi().decode_open(u64::from(rest.int(1) as u32));
            let fd = world
                .files()
                .open_under(args.fd(0), &path, open, rest.mode(2))?;

            Ok(fd.0 as u64)
        }
        FileCall::StatUnder => {
            let path = args.text(1)?;
            let follow = args.word(3) & world.abi().at_no_follow() == 0;
            let record = if under_directory(world.abi(), args.int(0), &path) {
                world.files().stat_under(args.fd(0), &path, follow)
            } else {
                world.files().stat(&path, follow)
            };

            fill_stat(world, record, args.word(2))
        }
        FileCall::Close => done(world.files().close(args.fd(0))),
        FileCall::Read => read_to(world, args.fd(0), args.word(1), args.word(2)),
        FileCall::Write => write_from(world, args.fd(0), args.word(1), args.word(2)),
        FileCall::Seek => {
            let from = whence(args.int(2))?;

            world.files().seek(args.fd(0), args.word(1) as i64, from)
        }
        FileCall::Sync => done(world.files().sync(args.fd(0))),
        FileCall::Truncate => done(world.files().set_length(args.fd(0), args.word(1) as i64)),
        // `LOCK_SH` 1, `LOCK_EX` 2, `LOCK_NB` 4 and `LOCK_UN` 8, on Linux and macOS alike.
        FileCall::Lock => {
            let operation = args.int(1);
            let lock = match operation & !4 {
                1 => Lock::Shared,
                2 => Lock::Exclusive,
                8 => Lock::Unlock,
                _ => return Err(Errno::INVAL.into()),
            };

            done(world.files().lock(args.fd(0), lock, operation & 4 == 0))
        }
        FileCall::Stat | FileCall::LinkStat => {
            let record = world.files().stat(&args.text(0)?, call == FileCall::Stat);

            fill_stat(world, record, args.word(1))
        }
        FileCall::DescriptorStat => {
            let record = world.files().descriptor_stat(args.fd(0));

            fill_stat(world, record, args.word(1))
        }
        // The stdlib reaches `struct stat` this way on arm64.
        FileCall::SystemCall => {
            let abi = world.abi();
            let stat = abi.stat_syscall(args.word(0)).ok_or(Failure::Refused)?;
            let rest = Args(args.0.get(1..).unwrap_or_default());

            match stat {
                StatSyscall::Stat => perform(world, FileCall::Stat, &rest),
                StatSyscall::Lstat => perform(world, FileCall::LinkStat, &rest),
                StatSyscall::Fstat => perform(world, FileCall::DescriptorStat, &rest),
                StatSyscall::Fstatat => perform(world, FileCall::StatUnder, &rest),
            }
        }
        // Every file the program can name it may also use.
        FileCall::Access => done(world.files().stat(&args.text(0)?, true).map(|_| ())),
        FileCall::MakeDirectory => done(world.files().make_directory(&args.text(0)?, args.mode(1))),
        FileCall::MakeTemporaryDirectory => {
            let template = args.text(0)?;
            let name = world.files().make_temporary_directory(&template)?;

            write_bytes(args.word(0) + (template.len() - name.len()) as u64, &name);
            Ok(args.word(0))
        }
        FileCall::RemoveDirectory => done(world.files().remove_directory(&args.text(0)?)),
        // Darwin forbids what Linux says is the wrong kind of file.
        FileCall::Unlink => match world.files().unlink(&args.text(0)?) {
            Err(Failure::Errno(Errno::ISDIR)) if world.abi().darwin() => Err(Errno::PERM.into()),
            result => done(result),
        },
        FileCall::Remove => {
            let path = args.text(0)?;
            let folder = world
                .files()
                .stat(&path, false)
                .is_ok_and(|record| record.mode & records::S_IFMT == records::S_IFDIR);

            done(if folder {
                world.files().remove_directory(&path)
            } else {
                world.files().unlink(&path)
            })
        }
        FileCall::Rename => done(world.files().rename(&args.text(0)?, &args.text(1)?)),
        FileCall::Link => done(world.files().hard_link(&args.text(0)?, &args.text(1)?)),
        FileCall::SymbolicLink => done(world.files().symbolic_link(&args.text(0)?, &args.text(1)?)),
        // The text cut to the buffer's size, with no terminator.
        FileCall::ReadLink => {
            let text = world.files().read_link(&args.text(0)?)?;
            let bytes = &text[..text.len().min(args.word(2) as usize)];

            write_bytes(args.word(1), bytes);
            Ok(bytes.len() as u64)
        }
        FileCall::ChangeMode => done(world.files().set_mode(&args.text(0)?, args.mode(1))),
        FileCall::ChangeDescriptorMode => {
            done(world.files().set_descriptor_mode(args.fd(0), args.mode(1)))
        }
        // Relative to the working directory, and following a link, only.
        FileCall::SetTimes => {
            let abi = world.abi();

            if i64::from(args.int(0)) != abi.at_working_directory() || args.int(3) != 0 {
                return Err(Failure::Refused);
            }

            let [accessed, modified] = stamps(abi, args.word(2))?;

            done(world.files().set_times(&args.text(1)?, accessed, modified))
        }
        FileCall::ChangeDirectory => done(world.files().set_working_directory(&args.text(0)?)),
        FileCall::WorkingDirectory => {
            let folder = world.files().working_directory()?;
            let (buffer, size) = (args.word(0), args.word(1));
            let length = folder.len() + 1;

            if buffer != 0 && size == 0 {
                return Err(Errno::INVAL.into());
            }

            if size != 0 && length as u64 > size {
                return Err(Errno::RANGE.into());
            }

            // With no buffer, the C library allocates one.
            let out = match buffer {
                0 => world.allocation(length).ok_or(Failure::Refused)?,
                buffer => buffer,
            };

            put_text(out, &folder);
            Ok(out)
        }
        FileCall::RealPath => {
            let full = world.files().real_path(&args.text(0)?)?;
            // The caller's buffer holds `PATH_MAX` bytes.
            let out = match args.word(1) {
                0 => world.allocation(full.len() + 1).ok_or(Failure::Refused)?,
                buffer => buffer,
            };

            put_text(out, &full);
            Ok(out)
        }
        FileCall::OpenDirectory => {
            let entries = world.files().read_directory(&args.text(0)?)?;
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
        FileCall::ReadDirectory => {
            let abi = world.abi();
            let directory = world
                .library()
                .directories
                .get_mut(&args.word(0))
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
        FileCall::CloseDirectory => {
            let handle = args.word(0);
            let directory = world
                .library()
                .directories
                .remove(&handle)
                .ok_or(Errno::BADF)?;

            world.release(directory.entry);
            world.release(handle);
            Ok(0)
        }
        FileCall::Volume => {
            let volume = world.files().volume(&args.text(0)?)?;

            records::fill_volume(world.abi(), args.word(1), &volume);
            Ok(0)
        }
        FileCall::DescriptorVolume => {
            let path = world.files().descriptor_path(args.fd(0))?;
            let volume = world.files().volume(&path)?;

            records::fill_volume(world.abi(), args.word(1), &volume);
            Ok(0)
        }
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
