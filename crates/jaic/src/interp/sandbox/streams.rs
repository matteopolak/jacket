//! `FILE*` streams.

use super::{EBADF, EINVAL, LibcFn, Open, SandboxHost, cstr, read_bytes};

impl SandboxHost {
    /// A `FILE*` for the open descriptor `fd`.
    fn add_stream(&mut self, fd: i64) -> u64 {
        let handle = self.alloc(256);

        self.streams.insert(handle, fd);
        handle
    }

    /// `FILE*` streams over the descriptors.
    pub(super) fn stream_call(&mut self, fun: LibcFn, arg: impl Fn(usize) -> u64) -> Option<u64> {
        Some(match fun {
            LibcFn::Fopen | LibcFn::Fopen64 => {
                let path = match self.path(arg(0)) {
                    Ok(path) => path,
                    Err(code) => {
                        self.set_errno(code);
                        return Some(0);
                    }
                };
                let mode = cstr(arg(1));
                let plus = mode.contains('+');
                let first = mode.chars().next();

                if !matches!(first, Some('r' | 'w' | 'a')) {
                    self.set_errno(EINVAL);
                    return Some(0);
                }

                let open = Open {
                    read: plus || !matches!(first, Some('w' | 'a')),
                    write: plus || matches!(first, Some('w' | 'a')),
                    create: matches!(first, Some('w' | 'a')),
                    exclusive: first != Some('r') && mode.contains('x'),
                    truncate: first == Some('w'),
                    append: first == Some('a'),
                    ..Open::default()
                };

                match self.open_file(path, open, 0o666) {
                    Ok(fd) => self.add_stream(fd),
                    Err(code) => {
                        self.set_errno(code);
                        0
                    }
                }
            }
            // The descriptor keeps the access it was opened with, whatever the mode says.
            LibcFn::Fdopen => {
                let fd = arg(0) as i32 as i64;

                if self.fds.contains_key(&fd) {
                    self.add_stream(fd)
                } else {
                    self.set_errno(EBADF);
                    0
                }
            }
            LibcFn::Fclose => match self.streams.remove(&arg(0)) {
                Some(fd) => {
                    self.fds.remove(&fd);
                    self.allocations.remove(&arg(0));
                    self.failed_streams.remove(&arg(0));
                    0
                }
                None => self.set_errno(EBADF),
            },
            LibcFn::Fflush => 0,
            LibcFn::Fread => {
                let (size, count) = (arg(1) as usize, arg(2) as usize);

                match self.streams.get(&arg(3)).copied() {
                    Some(fd) if size > 0 => {
                        match self.read_fd(fd, arg(0), size.saturating_mul(count)) {
                            Ok(n) => (n / size) as u64,
                            Err(code) => self.stream_error(arg(3), code),
                        }
                    }
                    _ => 0,
                }
            }
            LibcFn::Fwrite => {
                let (size, count) = (arg(1) as usize, arg(2) as usize);
                let total = size.saturating_mul(count);

                match self.streams.get(&arg(3)).copied() {
                    Some(fd) if total > 0 => {
                        let bytes = read_bytes(arg(0), total);

                        match self.write_fd(fd, &bytes) {
                            Some(n) => (n / size) as u64,
                            None => self.stream_error(arg(3), EBADF),
                        }
                    }
                    _ => 0,
                }
            }
            LibcFn::Fseek | LibcFn::Fseeko | LibcFn::Fseeko64 => {
                match self.streams.get(&arg(0)).copied() {
                    Some(fd) => match self.seek(fd, arg(1) as i64, arg(2) as u32 as u64) {
                        Ok(_) => 0,
                        Err(code) => self.set_errno(code),
                    },
                    None => self.set_errno(EBADF),
                }
            }
            LibcFn::Ftell | LibcFn::Ftello | LibcFn::Ftello64 => {
                match self.streams.get(&arg(0)).copied() {
                    Some(fd) => self.fds.get(&fd).map_or(u64::MAX, |f| f.pos as u64),
                    None => self.set_errno(EBADF),
                }
            }
            LibcFn::Rewind => {
                if let Some(fd) = self.streams.get(&arg(0)).copied() {
                    let _ = self.seek(fd, 0, 0);

                    self.failed_streams.remove(&arg(0));
                }

                0
            }
            LibcFn::Feof => match self.streams.get(&arg(0)).copied() {
                Some(fd) => u64::from(self.fds.get(&fd).is_some_and(|f| f.eof)),
                None => 0,
            },
            LibcFn::Ferror => u64::from(self.failed_streams.contains(&arg(0))),
            LibcFn::Fileno => self.streams.get(&arg(0)).map_or(u64::MAX, |fd| *fd as u64),
            _ => return None,
        })
    }

    /// Marks `stream` as failed, which `ferror` reports, and returns no items transferred.
    fn stream_error(&mut self, stream: u64, code: u64) -> u64 {
        self.failed_streams.insert(stream);
        self.set_errno(code);
        0
    }
}
