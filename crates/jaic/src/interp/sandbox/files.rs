//! File descriptors and path operations over the virtual file system.

use super::{
    EBADF, EEXIST, EINVAL, EISDIR, ENOENT, ENOTDIR, ENOTEMPTY, EPERM, Host, LibcFn, SandboxHost,
    join, read_bytes, read_u64,
};

impl SandboxHost {
    /// File descriptors and paths: `open`, `read`, `write`, `stat`, `rename`, ...
    pub(super) fn file_call(&mut self, fun: LibcFn, arg: impl Fn(usize) -> u64) -> Option<u64> {
        Some(match fun {
            LibcFn::Write => {
                let (fd, ptr, len) = (arg(0) as i32 as i64, arg(1), arg(2) as usize);
                let bytes = read_bytes(ptr, len);

                if fd != 0 && self.is_standard(fd) {
                    self.write(&bytes, fd == 2);
                    len as u64
                } else {
                    match self.write_fd(fd, &bytes) {
                        Some(n) => n as u64,
                        None => self.set_errno(EBADF),
                    }
                }
            }
            LibcFn::Access => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.is_dir(&path) || self.fs.exists_file(&path) {
                    0
                } else {
                    self.set_errno(ENOENT)
                }
            }
            LibcFn::Chmod => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                self.set_mode(&path, arg(1))
            }
            // `utimensat(dirfd, path, times, flags)` with the working directory as `dirfd`: only
            // the modification time (`times[1]`) is kept, to the nanosecond.
            LibcFn::Utimensat => {
                let path = match self.path(arg(1)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                self.set_times(&path, arg(2))
            }
            LibcFn::Fchmod => match self
                .fds
                .get(&(arg(0) as i32 as i64))
                .map(|f| f.path.clone())
            {
                Some(path) => self.set_mode(&path, arg(1)),
                None => self.set_errno(EBADF),
            },
            LibcFn::Flock => {
                let result = self.flock(arg(0) as i32 as i64, arg(1) as u32).map(|()| 0);

                self.libc_result(result)
            }
            LibcFn::Statvfs | LibcFn::Statvfs64 => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                let result = self.fill_volume(&path, arg(1)).map(|()| 0);

                self.libc_result(result)
            }
            LibcFn::Fstatvfs | LibcFn::Fstatvfs64 => {
                match self
                    .fds
                    .get(&(arg(0) as i32 as i64))
                    .map(|f| f.path.clone())
                {
                    Some(path) => {
                        let result = self.fill_volume(&path, arg(1)).map(|()| 0);

                        self.libc_result(result)
                    }
                    None => self.set_errno(EBADF),
                }
            }
            LibcFn::Stat | LibcFn::Lstat | LibcFn::StatTime64 | LibcFn::LstatTime64 => {
                let follow = matches!(fun, LibcFn::Stat | LibcFn::StatTime64);
                let named = if follow {
                    self.path(arg(0))
                } else {
                    self.path_nofollow(arg(0))
                };
                let path = match named {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                let result = self.fill_stat(&path, arg(1)).map(|()| 0);

                self.libc_result(result)
            }
            LibcFn::Fstat | LibcFn::FstatTime64 => {
                let fd = arg(0) as i32 as i64;

                match self.fds.get(&fd).map(|f| f.path.clone()) {
                    Some(path) => {
                        let result = self.fill_stat(&path, arg(1)).map(|()| 0);
                        self.libc_result(result)
                    }
                    None if self.is_standard(fd) => {
                        self.fill_stream_stat(arg(1));
                        0
                    }
                    None => self.set_errno(EBADF),
                }
            }
            LibcFn::Open | LibcFn::Open64 => {
                // Flags the sandbox has no use for (`O_CLOEXEC`, `O_NONBLOCK`) change nothing.
                let (mut open, _) = self.abi().decode_open(arg(1) as u32 as u64);
                // Neither `O_NOFOLLOW` nor `O_EXCL` opens what a link names.
                let found = if open.no_follow || (open.create && open.exclusive) {
                    self.path_nofollow(arg(0))
                } else {
                    self.path(arg(0))
                };
                let path = match found {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                // Only a folder's name ends in a slash, and `open` makes none.
                if open.create && super::cstr(arg(0)).ends_with('/') {
                    return Some(self.set_errno(EISDIR));
                }

                // Truncation needs write access here; Windows truncates by creation disposition.
                open.truncate &= open.write;

                let mode = arg(2) as u32 & 0o7777;
                let result = self.open_file(path, open, mode).map(|fd| fd as u64);

                self.libc_result(result)
            }
            LibcFn::Close => {
                let result = self.close(arg(0) as i32 as i64).map(|()| 0);

                self.libc_result(result)
            }
            LibcFn::Read => {
                let result = self.read_fd(arg(0) as i32 as i64, arg(1), arg(2) as usize);

                self.libc_result(result.map(|n| n as u64))
            }
            // Nothing is buffered below the descriptors, so a sync only has to name an open one.
            LibcFn::Fsync | LibcFn::Fdatasync => {
                if self.fds.contains_key(&(arg(0) as i32 as i64)) {
                    0
                } else {
                    self.set_errno(EBADF)
                }
            }
            LibcFn::Ftruncate | LibcFn::Ftruncate64 => {
                let result = self
                    .truncate_fd(arg(0) as i32 as i64, arg(1) as i64)
                    .map(|()| 0);

                self.libc_result(result)
            }
            LibcFn::Lseek | LibcFn::Lseek64 => {
                let result = self.seek(arg(0) as i32 as i64, arg(1) as i64, arg(2));

                self.libc_result(result.map(|position| position as u64))
            }
            LibcFn::Unlink | LibcFn::Remove => {
                let path = match self.path_nofollow(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.symlinks.remove(&path).is_some() {
                    return Some(0);
                }

                if self.fs.is_dir(&path) {
                    return Some(match fun {
                        LibcFn::Remove => self.rmdir(&path),
                        // Darwin forbids what Linux says is the wrong kind of file.
                        _ if self.darwin_files => self.set_errno(EPERM),
                        _ => self.set_errno(EISDIR),
                    });
                }

                if self.fs.exists_file(&path) {
                    self.fs.files.remove(&path);
                    self.fs.forget(&path);
                    self.fs.removed.insert(path);
                    0
                } else {
                    self.set_errno(ENOENT)
                }
            }
            LibcFn::Rename => {
                let from = match self.path_nofollow(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                let to = match self.path_nofollow(arg(1)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                let result = self.rename_file(&from, &to).map(|()| 0);

                self.libc_result(result)
            }
            // `symlink(text, path)`: the text is kept as given, and need not name anything.
            LibcFn::Symlink => {
                let text = super::cstr(arg(0));
                let path = match self.path_nofollow(arg(1)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.symlinks.contains_key(&path)
                    || self.fs.is_dir(&path)
                    || self.fs.exists_file(&path)
                {
                    self.set_errno(EEXIST)
                } else if !self.parent_exists(&path) {
                    self.set_errno(ENOENT)
                } else {
                    self.fs.symlinks.insert(path, text);
                    0
                }
            }
            // `readlink(path, buffer, size)`: the text cut to `size`, with no terminator.
            LibcFn::Readlink => {
                let path = match self.path_nofollow(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                match self.fs.symlinks.get(&path) {
                    Some(text) => {
                        let bytes = &text.as_bytes()[..text.len().min(arg(2) as usize)];

                        super::write_bytes(arg(1), bytes);
                        bytes.len() as u64
                    }
                    None if self.fs.is_dir(&path) || self.fs.exists_file(&path) => {
                        self.set_errno(EINVAL)
                    }
                    None => self.set_errno(ENOENT),
                }
            }
            LibcFn::Link => {
                let from = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                let to = match self.path(arg(1)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.is_dir(&from) {
                    self.set_errno(EPERM)
                } else if !self.fs.exists_file(&from) {
                    self.set_errno(ENOENT)
                } else if self.fs.exists_file(&to) {
                    self.set_errno(EEXIST)
                } else {
                    // A second name for the same file: writes through either show in both.
                    self.fs.load(&from);
                    let data = self.fs.files.get(&from).cloned().unwrap_or_default();
                    let inode = self.fs.inode(&from);

                    self.fs.inodes.insert(from.clone(), inode);
                    self.fs.inodes.insert(to.clone(), inode);
                    let stamp = self.fs.mtimes.get(&from).copied();

                    if let Some(stamp) = stamp {
                        self.fs.mtimes.insert(to.clone(), stamp);
                    }

                    if let Some(mode) = self.fs.modes.get(&from).copied() {
                        self.fs.modes.insert(to.clone(), mode);
                    }

                    self.fs.removed.remove(&to);
                    self.fs.files.insert(to, data);
                    0
                }
            }
            _ => return None,
        })
    }

    /// Sets the modification time of `path` from the `struct timespec times[2]` at `times` (the
    /// current virtual time when it is null, `UTIME_NOW`, and no change for `UTIME_OMIT`).
    fn set_times(&mut self, path: &str, times: u64) -> u64 {
        let (now, omit) = self.abi().utime_now_and_omit();

        if !self.fs.is_dir(path) && !self.fs.exists_file(path) {
            return self.set_errno(ENOENT);
        }

        let (seconds, nanos) = if times == 0 {
            (0, now)
        } else {
            (read_u64(times + 16), read_u64(times + 24) as i64)
        };

        if nanos == omit {
            return 0;
        }

        if nanos == now {
            self.fs.changed(path);
        } else if (0..1_000_000_000).contains(&nanos) {
            self.fs.mtimes.insert(path.to_string(), seconds);
            self.fs.mtime_nanos.insert(path.to_string(), nanos as u32);
        } else {
            return self.set_errno(EINVAL);
        }

        0
    }

    /// Gives an existing path the permission bits `mode` (the type bits are not changeable).
    fn set_mode(&mut self, path: &str, mode: u64) -> u64 {
        if !self.fs.is_dir(path) && !self.fs.exists_file(path) {
            return self.set_errno(ENOENT);
        }

        self.fs.modes.insert(path.to_string(), mode as u32 & 0o7777);
        0
    }

    /// Move a file to `to`, replacing what is there; the error is an errno.
    pub(super) fn rename_file(&mut self, from: &str, to: &str) -> Result<(), u64> {
        if let Some(text) = self.fs.symlinks.remove(from) {
            self.fs.symlinks.insert(to.to_string(), text);
            return Ok(());
        }

        if self.fs.is_dir(from) {
            return self.rename_dir(from, to);
        }

        if !self.fs.exists_file(from) {
            return Err(ENOENT);
        }

        // A file does not replace a directory.
        if self.fs.is_dir(to) {
            return Err(EISDIR);
        }

        self.fs.load(from);
        let data = self.fs.files.remove(from).unwrap_or_default();
        // The file keeps its identity and time under the new name.
        let inode = self.fs.inode(from);
        let stamp = self.fs.mtimes.get(from).copied();
        let mode = self.fs.modes.get(from).copied();
        let nanos = self.fs.mtime_nanos.get(from).copied();

        self.fs.forget(from);
        self.fs.forget(to);
        self.fs.inodes.insert(to.to_string(), inode);

        if let Some(mode) = mode {
            self.fs.modes.insert(to.to_string(), mode);
        }

        if let Some(nanos) = nanos {
            self.fs.mtime_nanos.insert(to.to_string(), nanos);
        }

        if let Some(stamp) = stamp {
            self.fs.mtimes.insert(to.to_string(), stamp);
        }

        self.fs.removed.insert(from.to_string());
        self.fs.removed.remove(to);
        self.fs.files.insert(to.to_string(), data);
        Ok(())
    }

    /// Moves the directory `from`, and what is in it, to `to`, which must not exist or be empty.
    fn rename_dir(&mut self, from: &str, to: &str) -> Result<(), u64> {
        if from == to {
            return Ok(());
        }

        if to.starts_with(&format!("{}/", from.trim_end_matches('/'))) {
            return Err(EINVAL);
        }

        if self.fs.exists_file(to) {
            return Err(ENOTDIR);
        }

        if self.fs.is_dir(to) && !self.fs.list(to).is_empty() {
            return Err(ENOTEMPTY);
        }

        if !self.parent_exists(to) {
            return Err(ENOENT);
        }

        self.fs.removed.remove(to);
        self.fs.dirs.insert(to.to_string());

        for (name, is_dir) in self.fs.list(from) {
            let (source, target) = (join(from, &name), join(to, &name));

            if is_dir {
                self.rename_dir(&source, &target)?;
            } else {
                self.rename_file(&source, &target)?;
            }
        }

        if let Some(mode) = self.fs.modes.remove(from) {
            self.fs.modes.insert(to.to_string(), mode);
        }

        self.fs.dirs.remove(from);
        self.fs.removed.insert(from.to_string());
        Ok(())
    }
}
