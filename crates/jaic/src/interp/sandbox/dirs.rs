//! The working directory and directory streams.

use super::{
    DirStream, EBADF, EEXIST, EINVAL, ENOENT, ENOTDIR, ENOTEMPTY, LibcFn, SandboxHost, UMASK,
    records, write_bytes, write_u8,
};

impl SandboxHost {
    /// The working directory and directories: `getcwd`, `mkdir`, `opendir`, ...
    pub(super) fn dir_call(&mut self, fun: LibcFn, arg: impl Fn(usize) -> u64) -> Option<u64> {
        Some(match fun {
            LibcFn::Getcwd => {
                let cwd = if self.cwd.is_empty() {
                    "/".to_string()
                } else {
                    self.cwd.clone()
                };

                let (buffer, size) = (arg(0), arg(1));

                if buffer != 0 && size == 0 {
                    self.set_errno(EINVAL);
                    0
                } else if size != 0 && (cwd.len() as u64) + 1 > size {
                    self.set_errno(34); // ERANGE
                    0
                } else {
                    // With no buffer, the C library allocates one.
                    let out = if buffer != 0 {
                        buffer
                    } else {
                        self.alloc(cwd.len() + 1)
                    };

                    write_bytes(out, cwd.as_bytes());
                    write_u8(out + cwd.len() as u64, 0);
                    out
                }
            }
            LibcFn::Chdir => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.is_dir(&path) {
                    self.cwd = path;
                    0
                } else if self.fs.exists_file(&path) {
                    self.set_errno(ENOTDIR)
                } else {
                    self.set_errno(ENOENT)
                }
            }
            LibcFn::Realpath | LibcFn::RealpathDarwin => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => {
                        self.set_errno(code);
                        return Some(0);
                    }
                };

                if !self.fs.is_dir(&path) && !self.fs.exists_file(&path) {
                    self.set_errno(ENOENT);
                    0
                } else {
                    let out = if arg(1) != 0 {
                        arg(1)
                    } else {
                        self.alloc(path.len() + 1)
                    };

                    write_bytes(out, path.as_bytes());
                    write_u8(out + path.len() as u64, 0);
                    out
                }
            }
            LibcFn::Mkdir => {
                let path = match self.path_nofollow(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };

                if self.fs.is_dir(&path)
                    || self.fs.exists_file(&path)
                    || self.fs.symlinks.contains_key(&path)
                {
                    self.set_errno(EEXIST)
                } else if !self.parent_exists(&path) {
                    self.set_errno(ENOENT)
                } else {
                    self.fs.removed.remove(&path);
                    let mode = arg(1) as u32 & 0o1777 & !UMASK;

                    self.fs.modes.insert(path.clone(), mode);
                    self.fs.dirs.insert(path);
                    0
                }
            }
            LibcFn::Mkdtemp => {
                let template = super::cstr(arg(0));

                if !template.ends_with("XXXXXX") {
                    self.set_errno(EINVAL);
                    return Some(0);
                }

                // The folder to make it in is looked up like any other path.
                if let Err(code) = self.path_nofollow(arg(0)) {
                    self.set_errno(code);
                    return Some(0);
                }

                let stem = template.len() - 6;
                let cwd = if self.cwd.is_empty() {
                    "/".to_string()
                } else {
                    self.cwd.clone()
                };
                let digits = b"abcdefghijklmnopqrstuvwxyz0123456789";
                let Some(name) = (0..36u64.pow(6))
                    .map(|n| {
                        let suffix = (0..6)
                            .map(|place| digits[(n / 36u64.pow(place) % 36) as usize] as char)
                            .collect::<String>();

                        format!("{}{suffix}", &template[..stem])
                    })
                    .find(|name| {
                        let path = super::absolute(&cwd, name);

                        !self.fs.is_dir(&path) && !self.fs.exists_file(&path)
                    })
                else {
                    self.set_errno(EEXIST);
                    return Some(0);
                };
                let path = super::absolute(&cwd, &name);

                if !self.parent_exists(&path) {
                    self.set_errno(ENOENT);
                    return Some(0);
                }

                self.fs.removed.remove(&path);
                self.fs.modes.insert(path.clone(), 0o700);
                self.fs.dirs.insert(path);
                write_bytes(arg(0) + stem as u64, &name.as_bytes()[stem..]);
                arg(0)
            }
            LibcFn::Rmdir => {
                let path = match self.path_nofollow(arg(0)) {
                    Ok(path) => path,
                    Err(code) => return Some(self.set_errno(code)),
                };
                return Some(self.rmdir(&path));
            }
            LibcFn::Opendir => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => {
                        self.set_errno(code);
                        return Some(0);
                    }
                };

                if self.fs.is_dir(&path) {
                    let parent = super::absolute(&path, "..");
                    let mut entries = vec![
                        (".".to_string(), records::DT_DIR, self.fs.inode(&path)),
                        ("..".to_string(), records::DT_DIR, self.fs.inode(&parent)),
                    ];

                    for (name, dir) in self.fs.list(&path) {
                        let child = super::join(&path, &name);
                        let kind = if self.fs.symlinks.contains_key(&child) {
                            records::DT_LNK
                        } else if dir {
                            records::DT_DIR
                        } else {
                            records::DT_REG
                        };

                        entries.push((name, kind, self.fs.inode(&child)));
                    }

                    let handle = self.alloc(16);
                    let abi = self.abi();
                    let entry = self.alloc(records::dirent_size(abi));

                    self.dirs.insert(
                        handle,
                        DirStream {
                            abi,
                            entries,
                            next: 0,
                            entry,
                        },
                    );
                    handle
                } else {
                    self.set_errno(if self.fs.exists_file(&path) {
                        ENOTDIR
                    } else {
                        ENOENT
                    });
                    0
                }
            }
            LibcFn::Readdir | LibcFn::Readdir64 => match self.dirs.get_mut(&arg(0)) {
                Some(stream) if stream.next < stream.entries.len() => {
                    let (name, kind, inode) = stream.entries[stream.next].clone();

                    stream.next += 1;
                    let entry = stream.entry;
                    let record = records::DirEntry {
                        inode,
                        next: stream.next as u64,
                        kind,
                        name: name.as_bytes(),
                    };

                    records::fill_dirent(stream.abi, entry, &record);
                    entry
                }
                _ => 0,
            },
            LibcFn::Closedir => match self.dirs.remove(&arg(0)) {
                Some(stream) => {
                    self.allocations.remove(&stream.entry);
                    self.allocations.remove(&arg(0));
                    0
                }
                None => self.set_errno(EBADF),
            },
            _ => return None,
        })
    }

    /// `rmdir`: `0`, or `-1` with `errno` set.
    pub(super) fn rmdir(&mut self, path: &str) -> u64 {
        let result = self.remove_dir(path).map(|()| 0);
        self.libc_result(result)
    }

    /// Remove an empty directory; the error is an errno.
    pub(super) fn remove_dir(&mut self, path: &str) -> Result<(), u64> {
        if !self.fs.is_dir(path) {
            return Err(if self.fs.exists_file(path) {
                ENOTDIR
            } else {
                ENOENT
            });
        }

        if !self.fs.list(path).is_empty() {
            return Err(ENOTEMPTY);
        }

        self.fs.dirs.remove(path);
        self.fs.modes.remove(path);
        self.fs.removed.insert(path.to_string());
        Ok(())
    }
}
