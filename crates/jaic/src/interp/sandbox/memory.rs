//! Heap memory, byte and C string procedures.

use super::{LibcFn, SandboxHost, copy, cstr, fill, read_bytes, read_u8, write_bytes};
use crate::interp::errno::Errno;

impl SandboxHost {
    /// Heap memory, byte and C string procedures, and `errno`.
    pub(super) fn memory_call(&mut self, fun: LibcFn, arg: impl Fn(usize) -> u64) -> Option<u64> {
        Some(match fun {
            LibcFn::Malloc => self.alloc(arg(0) as usize),
            LibcFn::Calloc => (arg(0) as usize)
                .checked_mul(arg(1) as usize)
                .map_or(0, |size| self.alloc(size)),
            LibcFn::Realloc => {
                let (old, size) = (arg(0), arg(1) as usize);
                let new = self.alloc(size);

                if new == 0 {
                    // The old block stays valid when growing fails.
                    return Some(0);
                }

                if let Some((_, old_size)) = self.allocations.get(&old) {
                    copy(new, old, (*old_size).min(size));
                    self.allocations.remove(&old);
                }

                new
            }
            LibcFn::Free => {
                self.allocations.remove(&arg(0));
                0
            }
            LibcFn::Memcpy | LibcFn::Memmove => {
                self.work = self.work.saturating_add(arg(2));
                copy(arg(0), arg(1), arg(2) as usize);
                arg(0)
            }
            LibcFn::Memset => {
                self.work = self.work.saturating_add(arg(2));
                fill(arg(0), arg(1) as u8, arg(2) as usize);
                arg(0)
            }
            LibcFn::Memcmp => {
                let (a, b) = (
                    read_bytes(arg(0), arg(2) as usize),
                    read_bytes(arg(1), arg(2) as usize),
                );

                match a.cmp(&b) {
                    std::cmp::Ordering::Less => -1i64 as u64,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                }
            }
            LibcFn::Strlen => {
                let mut n = 0;

                while read_u8(arg(0) + n) != 0 {
                    n += 1;
                }

                n
            }
            LibcFn::Strcmp | LibcFn::Strncmp => {
                let limit = if fun == LibcFn::Strncmp {
                    arg(2) as usize
                } else {
                    usize::MAX
                };
                let (mut a, mut b) = (arg(0), arg(1));
                let mut seen = 0;

                loop {
                    if seen == limit {
                        break 0;
                    }

                    let (x, y) = (read_u8(a), read_u8(b));

                    if x != y {
                        break (x as i64 - y as i64) as u64;
                    }

                    if x == 0 {
                        break 0;
                    }

                    a += 1;
                    b += 1;
                    seen += 1;
                }
            }
            LibcFn::Strerror => {
                let code = arg(0) as u32 as u64;

                if let Some(&text) = self.error_texts.get(&code) {
                    return Some(text);
                }

                // The number is the program's own.
                let message = match self.abi().neutral_errno(code as u32) {
                    Errno(0) => "Success".to_string(),
                    Errno::NOENT => "No such file or directory".to_string(),
                    Errno::BADF => "Bad file descriptor".to_string(),
                    Errno::EXIST => "File exists".to_string(),
                    Errno::NOTDIR => "Not a directory".to_string(),
                    Errno::ISDIR => "Is a directory".to_string(),
                    Errno::INVAL => "Invalid argument".to_string(),
                    Errno::NOTEMPTY => "Directory not empty".to_string(),
                    _ => format!("Unknown error {code}"),
                };
                let text = self.alloc(message.len() + 1);

                if text != 0 {
                    write_bytes(text, message.as_bytes());
                    self.error_texts.insert(code, text);
                }

                text
            }
            LibcFn::Setlocale => {
                if arg(0) > 6 {
                    0
                } else if arg(1) == 0 || matches!(cstr(arg(1)).as_str(), "" | "C" | "POSIX") {
                    // The name lives in program memory: a host address is not one the program
                    // can hold when its pointers are narrower.
                    if self.locale_name == 0 {
                        self.locale_name = self.alloc(2);

                        if self.locale_name != 0 {
                            write_bytes(self.locale_name, b"C\0");
                        }
                    }

                    self.locale_name
                } else {
                    0
                }
            }
            LibcFn::ErrnoLocation | LibcFn::DarwinError => {
                // The cell keeps the last error: reading it must not clear it.
                if self.errno_cell == 0 {
                    self.errno_cell = self.alloc(8);
                }

                self.errno_cell
            }
            _ => return None,
        })
    }
}
