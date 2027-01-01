//! The machine's own files.
//!
//! This is the real [`Files`]: what a program that is not sandboxed reads and writes at compile
//! time when the calls cannot go to the host's C library as they are (a program for another
//! system, or a Windows machine, whose C library has none of them). What the machine and the
//! program's system do differently is in `platform`, one module per kind of machine.
use std::fs::{File, FileTimes, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg_attr(windows, path = "host_files/windows.rs")]
#[cfg_attr(not(windows), path = "host_files/unix.rs")]
mod platform;

use std::sync::Arc;

use super::super::globals::ZeroedBlock;
use super::super::posix::{Open, PosixAbi, records};
use super::super::window::Window;
use super::super::{Host, NativeHost};
use super::calls::{CLibrary, World};
use super::{Entry, Errno, Failure, Fd, Files, Lock, Stamp, Standard, Whence};
use crate::fxhash::HashMap;

/// One open file or folder.
struct Opened {
    /// `None` for a folder the machine cannot open: it has a name and no bytes.
    file: Option<File>,
    path: PathBuf,
}

#[derive(Default)]
pub(in crate::interp) struct HostFiles {
    open: HashMap<i32, Opened>,
    /// Which of the standard streams the program has closed; the machine's stay open.
    closed_standard: [bool; 3],
    /// Whether the program's system tells names apart by their case.
    pub(in crate::interp) case_sensitive: bool,
}

/// The error of a failed operation of the machine.
fn failure(error: &io::Error) -> Failure {
    platform::errno(error).into()
}

/// A descriptor opened without the right a read or write needs is a bad one for it.
fn transfer_failure(error: &io::Error) -> Failure {
    match platform::errno(error) {
        Errno::ACCES => Errno::BADF.into(),
        errno => errno.into(),
    }
}

impl HostFiles {
    /// The machine's name for the program's `path`, which the call makes a new file or folder
    /// of when `creates`.
    fn name(&self, path: &[u8], creates: bool) -> super::Result<PathBuf> {
        platform::name(path, self.case_sensitive, creates)
    }

    /// The open file of descriptor `fd`, which `mmap` copies. A descriptor the program opened
    /// through the host's C library is the machine's own, where that library is used.
    pub(in crate::interp) fn file(&self, fd: Fd) -> Option<platform::Borrowed<'_>> {
        match self.open.get(&fd.0) {
            Some(opened) => opened.file.as_ref().map(platform::Borrowed::Ours),
            None => platform::borrow(fd.0),
        }
    }

    fn opened(&self, fd: Fd) -> super::Result<&Opened> {
        Ok(self.open.get(&fd.0).ok_or(Errno::BADF)?)
    }

    /// A new directory of one name `template`'s last six bytes are replaced in.
    fn try_directory(&mut self, name: &[u8]) -> super::Result<()> {
        platform::make_directory(&self.name(name, true)?, 0o700).map_err(|e| failure(&e))
    }
}

impl Files for HostFiles {
    fn open(&mut self, path: &[u8], how: Open, mode: u32) -> super::Result<Fd> {
        let path = self.name(path, how.create)?;
        let file = platform::open(&path, how, mode)?;
        let mut number = 3;

        while self.open.contains_key(&number) {
            number += 1;
        }

        let number = file
            .as_ref()
            .map_or(number, |file| platform::number(file, number));

        self.open.insert(
            number,
            Opened {
                file,
                path,
            },
        );
        Ok(Fd(number))
    }

    #[cfg(unix)]
    fn open_under(&mut self, dir: Fd, path: &[u8], how: Open, mode: u32) -> super::Result<Fd> {
        let path = self.name(path, how.create)?;
        let file = platform::open_under(dir, &path, how, mode)?;
        let number = platform::number(&file, 0);

        self.open.insert(
            number,
            Opened {
                file: Some(file),
                path,
            },
        );
        Ok(Fd(number))
    }

    #[cfg(unix)]
    fn stat_under(
        &mut self,
        dir: Fd,
        path: &[u8],
        follow: bool,
    ) -> super::Result<records::FileStat> {
        platform::stat_under(dir, &self.name(path, false)?, follow)
    }

    fn close(&mut self, fd: Fd) -> super::Result<()> {
        if self.standard(fd).is_some() {
            self.closed_standard[fd.0 as usize] = true;
            return Ok(());
        }

        self.open.remove(&fd.0).ok_or(Errno::BADF)?;
        Ok(())
    }

    fn standard(&self, fd: Fd) -> Option<Standard> {
        let closed = self.closed_standard.get(usize::try_from(fd.0).ok()?)?;

        (!closed).then_some(match fd.0 {
            0 => Standard::Input,
            1 => Standard::Output,
            _ => Standard::Error,
        })
    }

    fn is_open(&self, fd: Fd) -> bool {
        self.standard(fd).is_some() || self.file(fd).is_some() || self.open.contains_key(&fd.0)
    }

    fn read(&mut self, fd: Fd, into: &mut [u8]) -> super::Result<usize> {
        loop {
            let read = if self.standard(fd) == Some(Standard::Input) {
                io::stdin().read(into)
            } else {
                match self.file(fd) {
                    Some(file) => (&*file).read(into),
                    None if self.open.contains_key(&fd.0) => return Err(Errno::ISDIR.into()),
                    None => return Err(Errno::BADF.into()),
                }
            };

            match read {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                read => return read.map_err(|e| transfer_failure(&e)),
            }
        }
    }

    fn write(&mut self, fd: Fd, bytes: &[u8]) -> super::Result<usize> {
        let file = self.file(fd).ok_or(Errno::BADF)?;

        (&*file)
            .write_all(bytes)
            .map_err(|e| transfer_failure(&e))?;
        Ok(bytes.len())
    }

    fn seek(&mut self, fd: Fd, offset: i64, whence: Whence) -> super::Result<u64> {
        let to = match whence {
            Whence::Start => SeekFrom::Start(u64::try_from(offset).map_err(|_| Errno::INVAL)?),
            Whence::Current => SeekFrom::Current(offset),
            Whence::End => SeekFrom::End(offset),
        };
        let file = self.file(fd).ok_or(Errno::BADF)?;

        (&*file).seek(to).map_err(|e| failure(&e))
    }

    fn stat(&mut self, path: &[u8], follow: bool) -> super::Result<records::FileStat> {
        let path = self.name(path, false)?;
        let metadata = if follow {
            std::fs::metadata(&path)
        } else {
            std::fs::symlink_metadata(&path)
        }
        .map_err(|e| failure(&e))?;

        Ok(platform::file_stat(Some(&path), &metadata))
    }

    fn descriptor_stat(&mut self, fd: Fd) -> super::Result<records::FileStat> {
        if let Some(file) = self.file(fd) {
            let metadata = file.metadata().map_err(|e| failure(&e))?;
            let path = self.open.get(&fd.0).map(|opened| opened.path.as_path());

            return Ok(platform::file_stat(path, &metadata));
        }

        let path = &self.opened(fd)?.path;
        let metadata = std::fs::metadata(path).map_err(|e| failure(&e))?;

        Ok(platform::file_stat(Some(path), &metadata))
    }

    fn set_length(&mut self, fd: Fd, length: i64) -> super::Result<()> {
        let length = u64::try_from(length).map_err(|_| Errno::INVAL)?;
        let file = self.file(fd).ok_or(Errno::INVAL)?;

        // Like Linux: a descriptor that cannot be written is invalid.
        file.set_len(length).map_err(|error| match failure(&error) {
            Failure::Errno(Errno::ACCES) => Errno::INVAL.into(),
            other => other,
        })
    }

    fn sync(&mut self, fd: Fd) -> super::Result<()> {
        if !self.is_open(fd) {
            return Err(Errno::BADF.into());
        }

        match self.file(fd) {
            Some(file) => file.sync_all().map_err(|e| failure(&e)),
            None => Err(Errno::INVAL.into()),
        }
    }

    fn lock(&mut self, fd: Fd, lock: Lock, wait: bool) -> super::Result<()> {
        let file = self.file(fd).ok_or(Errno::BADF)?;
        let tried = |result: Result<(), TryLockError>| match result {
            Ok(()) => Ok(()),
            Err(TryLockError::WouldBlock) => Err(Errno::AGAIN.into()),
            Err(TryLockError::Error(error)) => Err(failure(&error)),
        };

        match lock {
            Lock::Shared if wait => file.lock_shared().map_err(|e| failure(&e)),
            Lock::Exclusive if wait => file.lock().map_err(|e| failure(&e)),
            Lock::Shared => tried(file.try_lock_shared()),
            Lock::Exclusive => tried(file.try_lock()),
            // Unlocking a file that holds no lock is no error on the program's system.
            Lock::Unlock => {
                let _ = file.unlock();
                Ok(())
            }
        }
    }

    fn make_directory(&mut self, path: &[u8], mode: u32) -> super::Result<()> {
        platform::make_directory(&self.name(path, true)?, mode).map_err(|e| failure(&e))
    }

    fn make_temporary_directory(&mut self, template: &[u8]) -> super::Result<[u8; 6]> {
        let stem = template.strip_suffix(b"XXXXXX").ok_or(Errno::INVAL)?;
        let digits = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let first = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;

        // Names already taken are passed over.
        for number in first..first.saturating_add(100_000) {
            let suffix: [u8; 6] = std::array::from_fn(|place| {
                digits[(number / 36u64.pow(place as u32) % 36) as usize]
            });

            match self.try_directory(&[stem, suffix.as_slice()].concat()) {
                Err(Failure::Errno(Errno::EXIST)) => {}
                result => return result.map(|()| suffix),
            }
        }

        Err(Errno::EXIST.into())
    }

    fn remove_directory(&mut self, path: &[u8]) -> super::Result<()> {
        let path = self.name(path, false)?;
        let metadata = std::fs::symlink_metadata(&path).map_err(|e| failure(&e))?;

        if !metadata.is_dir() {
            return Err(Errno::NOTDIR.into());
        }

        std::fs::remove_dir(&path).map_err(|e| failure(&e))
    }

    fn unlink(&mut self, path: &[u8]) -> super::Result<()> {
        let path = self.name(path, false)?;
        let metadata = std::fs::symlink_metadata(&path).map_err(|e| failure(&e))?;

        if metadata.is_dir() {
            return Err(Errno::ISDIR.into());
        }

        platform::unlink(&path).map_err(|e| failure(&e))
    }

    fn rename(&mut self, from: &[u8], to: &[u8]) -> super::Result<()> {
        let from = self.name(from, false)?;

        std::fs::rename(from, self.name(to, true)?).map_err(|e| failure(&e))
    }

    fn hard_link(&mut self, from: &[u8], to: &[u8]) -> super::Result<()> {
        let from = self.name(from, false)?;

        std::fs::hard_link(from, self.name(to, true)?).map_err(|e| failure(&e))
    }

    // The link holds the text as written, so its target is not looked up.
    fn symbolic_link(&mut self, target: &[u8], link: &[u8]) -> super::Result<()> {
        let target = platform::link_target(target)?;

        platform::symbolic_link(&target, &self.name(link, true)?).map_err(|e| failure(&e))
    }

    fn read_link(&mut self, path: &[u8]) -> super::Result<Vec<u8>> {
        let link = self.name(path, false)?;
        let target = std::fs::read_link(&link).map_err(|error| match error.kind() {
            ErrorKind::NotFound => Errno::NOENT,
            _ => Errno::INVAL,
        })?;

        platform::link_text(&target)
    }

    fn set_mode(&mut self, path: &[u8], mode: u32) -> super::Result<()> {
        platform::set_mode(&self.name(path, false)?, mode)
    }

    fn set_descriptor_mode(&mut self, fd: Fd, mode: u32) -> super::Result<()> {
        let file = self.file(fd).ok_or(Errno::BADF)?;

        platform::set_descriptor_mode(&file, mode)
    }

    fn set_times(&mut self, path: &[u8], accessed: Stamp, modified: Stamp) -> super::Result<()> {
        let path = self.name(path, false)?;
        let now = SystemTime::now();
        let time = |stamp| match stamp {
            Stamp::Keep => None,
            Stamp::Now => Some(now),
            Stamp::At(seconds, nanos) => Some(UNIX_EPOCH + Duration::new(seconds, nanos)),
        };
        let mut times = FileTimes::new();

        if let Some(accessed) = time(accessed) {
            times = times.set_accessed(accessed);
        }

        if let Some(modified) = time(modified) {
            times = times.set_modified(modified);
        }

        platform::open_for_times(&path)
            .and_then(|file| file.set_times(times))
            .map_err(|e| failure(&e))
    }

    fn real_path(&mut self, path: &[u8]) -> super::Result<Vec<u8>> {
        let full = std::fs::canonicalize(self.name(path, false)?).map_err(|e| failure(&e))?;

        platform::program_path(&full)
    }

    fn descriptor_path(&mut self, fd: Fd) -> super::Result<Vec<u8>> {
        platform::program_path(&self.opened(fd)?.path)
    }

    fn read_directory(&mut self, path: &[u8]) -> super::Result<Vec<Entry>> {
        let path = self.name(path, false)?;
        let listing = std::fs::read_dir(&path).map_err(|e| failure(&e))?;
        let dot = |name: &str, of: &std::path::Path, place: u64| Entry {
            name: name.as_bytes().to_vec(),
            inode: platform::inode(of).unwrap_or(place),
            kind: records::DT_DIR,
        };
        let mut entries = vec![dot(".", &path, 1), dot("..", &path.join(".."), 2)];

        for entry in listing {
            let entry = entry.map_err(|e| failure(&e))?;
            let kind = entry.file_type().map_err(|e| failure(&e))?;

            entries.push(Entry {
                name: platform::entry_name(&entry)?,
                inode: platform::entry_inode(&entry, entries.len() as u64 + 1),
                kind: platform::entry_kind(kind),
            });
        }

        Ok(entries)
    }

    fn working_directory(&mut self) -> super::Result<Vec<u8>> {
        let folder = std::env::current_dir().map_err(|e| failure(&e))?;

        platform::program_path(&folder)
    }

    fn set_working_directory(&mut self, path: &[u8]) -> super::Result<()> {
        std::env::set_current_dir(self.name(path, false)?).map_err(|e| failure(&e))
    }

    fn volume(&mut self, path: &[u8]) -> super::Result<records::VolumeStat> {
        platform::volume(&self.name(path, false)?)
    }
}

/// The machine's files with what a C library of the program's system keeps above them.
#[derive(Default)]
pub(in crate::interp) struct HostLibrary {
    pub(in crate::interp) files: HostFiles,
    library: CLibrary,
    /// The streams, folders and entries the library handed out.
    blocks: HashMap<u64, ZeroedBlock>,
}

/// One call's view of a [`HostLibrary`]: the C library asking, and the program's window.
pub(in crate::interp) struct HostWorld<'a> {
    state: &'a mut HostLibrary,
    abi: PosixAbi,
    window: Option<&'a Arc<Window>>,
}

impl<'a> HostWorld<'a> {
    pub(in crate::interp) fn new(
        state: &'a mut HostLibrary,
        abi: PosixAbi,
        window: Option<&'a Arc<Window>>,
    ) -> HostWorld<'a> {
        state.files.case_sensitive = !abi.darwin();
        HostWorld {
            state,
            abi,
            window,
        }
    }
}

impl World for HostWorld<'_> {
    type Files = HostFiles;

    fn files(&mut self) -> &mut HostFiles {
        &mut self.state.files
    }

    fn library(&mut self) -> &mut CLibrary {
        &mut self.state.library
    }

    fn abi(&self) -> PosixAbi {
        self.abi
    }

    fn block(&mut self, size: usize) -> Option<u64> {
        let block = ZeroedBlock::in_window(self.window, size, 16)?;
        let address = block.addr();

        self.state.blocks.insert(address, block);
        Some(address)
    }

    fn release(&mut self, address: u64) {
        self.state.blocks.remove(&address);
    }

    /// A block of the host's C library is outside a 32-bit program's window.
    #[allow(unsafe_code, reason = "calls the C library's allocator")]
    fn allocation(&mut self, size: usize) -> Option<u64> {
        unsafe extern "C" {
            fn malloc(size: usize) -> *mut std::ffi::c_void;
        }

        if self.window.is_some() {
            return None;
        }

        // SAFETY: a new block of any size.
        let address = unsafe { malloc(size) as u64 };

        (address != 0).then_some(address)
    }

    fn output(&mut self, bytes: &[u8], error: bool) {
        Host::write(&mut NativeHost, bytes, error);
    }
}

#[cfg(test)]
mod tests;
