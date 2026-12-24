//! The files compile-time code opens for reading, for `-deps`: what the compile gives can depend
//! on them, as it does on its sources.
//!
//! A file that is not there counts, since the compile saw that, and one the same build wrote
//! first does not. Only calls by name are seen, not what a library of the program or a program it
//! starts opens, and not an `openat` that starts from an open folder.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::posix::PosixAbi;
use super::{Interp, Rets, last_error};
use crate::ir::Program;

/// What the compilers of one build opened. They share it: a build program may write what the
/// program it builds reads.
#[derive(Clone, Debug, Default)]
pub(crate) struct OpenedFiles(Arc<Mutex<Files>>);

#[derive(Debug, Default)]
struct Files {
    /// By the name that tells them apart, as the code reached them.
    read: BTreeMap<PathBuf, PathBuf>,
    written: BTreeSet<PathBuf>,
}

impl OpenedFiles {
    fn with<R>(&self, work: impl FnOnce(&mut Files) -> R) -> R {
        work(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn note_read(&self, path: PathBuf) {
        let name = settled(&path);

        self.with(|files| {
            if !files.written.contains(&name) {
                files.read.entry(name).or_insert(path);
            }
        });
    }

    fn note_written(&self, path: &Path) {
        let name = settled(path);

        self.with(|files| files.written.insert(name));
    }

    /// The files that were read before the build wrote them, and those that were not there. A
    /// folder, a device or what the system makes up when it is read is none.
    #[must_use]
    pub(crate) fn inputs(&self) -> Vec<PathBuf> {
        let made_up = |path: &Path| {
            cfg!(unix)
                && ["/proc", "/sys", "/dev"]
                    .iter()
                    .any(|dir| path.starts_with(dir))
        };

        self.with(|files| files.read.clone())
            .into_iter()
            .filter(|(name, path)| !made_up(name) && (path.is_file() || !path.exists()))
            .map(|(_, path)| path)
            .collect()
    }
}

/// One name for each file, whichever way it is reached, also when it is not there yet.
fn settled(path: &Path) -> PathBuf {
    crate::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => {
            crate::canonicalize(folder).map_or_else(|_| path.into(), |folder| folder.join(name))
        }
        _ => path.into(),
    })
}

/// Whether Windows takes `name` for a device or a pipe, as in `\\.\pipe\x`. It is no file, and even
/// asking the system about a pipe connects to it, which takes the end the program meant to open.
fn names_a_device_or_pipe(name: &str) -> bool {
    let mut parts = name.split(['\\', '/']);
    let (Some(""), Some(""), Some(server)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };

    server == "."
        || parts
            .next()
            .is_some_and(|share| share.eq_ignore_ascii_case("pipe"))
}

/// How a call says that it did what it was asked.
#[derive(Clone, Copy)]
enum Success {
    /// A number, negative for an error.
    Descriptor,
    /// A pointer or a truth value, 0 for an error.
    Truth,
    /// A handle, -1 for an error.
    Handle,
}

/// What a call does to files.
struct Access {
    read: Option<PathBuf>,
    /// The file it writes when it succeeds.
    written: Option<PathBuf>,
    success: Success,
}

/// The access and disposition arguments of `CreateFile`.
const GENERIC_ALL: u64 = 0x1000_0000;
const GENERIC_READ: u64 = 0x8000_0000;
const GENERIC_WRITE: u64 = 0x4000_0000;
const CREATE_NEW: u64 = 1;
const CREATE_ALWAYS: u64 = 2;
const TRUNCATE_EXISTING: u64 = 5;

impl Interp {
    /// Calls foreign procedure `symbol` through `call`, noting in `opened` the files it reads and
    /// writes.
    pub(super) fn noting_opened_files<E>(
        &mut self,
        program: &Program,
        opened: &OpenedFiles,
        symbol: &str,
        args: &[u64],
        call: impl FnOnce(&mut Self) -> Result<Rets, E>,
    ) -> Result<Rets, E> {
        let access = {
            // The program must not see the errors of the compiler's own calls.
            let _kept = last_error::keep();
            let access = self.file_access(program, symbol, args);

            if let Some(path) = access.as_ref().and_then(|a| a.read.clone()) {
                opened.note_read(path);
            }

            access
        };
        let result = call(self)?;

        if let Some(Access {
            written: Some(path),
            success,
            ..
        }) = access
        {
            let value = result.first().copied().unwrap_or(0);
            let done = match success {
                Success::Descriptor => !(value as i32).is_negative(),
                Success::Truth => value != 0,
                Success::Handle => value as i64 != -1 && value as u32 != u32::MAX,
            };

            if done {
                let _kept = last_error::keep();

                opened.note_written(&path);
            }
        }

        Ok(result)
    }

    /// What `symbol` called with `args` does to files, when it is a call that opens, renames or
    /// copies one.
    fn file_access(&self, program: &Program, symbol: &str, args: &[u64]) -> Option<Access> {
        let arg = |n: usize| args.get(n).copied().unwrap_or(0);
        // macOS puts variants of a procedure behind a `$`.
        let symbol = symbol.split('$').next().unwrap_or(symbol);
        let wide = symbol.ends_with('W') || symbol.starts_with("_w");
        let path = |n: usize| self.opened_path(arg(n), wide);
        let opened = |path: PathBuf, read: bool, written: bool, success: Success| {
            Some(Access {
                read: read.then(|| path.clone()),
                written: written.then_some(path),
                success,
            })
        };

        match symbol {
            "open" | "open64" | "openat" | "openat64" => {
                let abi = PosixAbi::of(program.target_os?, program.target_cpu?)?;
                let first = usize::from(symbol.starts_with("openat"));
                let path = path(first)?;

                if first == 1 && arg(0) as i32 != abi.at_working_directory() as i32 {
                    return None;
                }

                let (open, _) = abi.decode_open(arg(first + 1));

                opened(
                    path,
                    open.read && !open.truncate,
                    open.write,
                    Success::Descriptor,
                )
            }
            "creat" | "creat64" => opened(path(0)?, false, true, Success::Descriptor),
            "fopen" | "fopen64" | "_wfopen" => {
                let mode = self.opened_text(arg(1), wide)?;
                let update = mode.contains('+');
                let reads = mode.starts_with('r') || (mode.starts_with('a') && update);

                opened(
                    path(0)?,
                    reads,
                    update || !mode.starts_with('r'),
                    Success::Truth,
                )
            }
            "CreateFileW" | "CreateFileA" => {
                let (access, disposition) = (arg(1), arg(4));
                let emptied = [CREATE_NEW, CREATE_ALWAYS, TRUNCATE_EXISTING].contains(&disposition);

                opened(
                    path(0)?,
                    access & (GENERIC_READ | GENERIC_ALL) != 0 && !emptied,
                    access & (GENERIC_WRITE | GENERIC_ALL) != 0,
                    Success::Handle,
                )
            }
            "rename" => opened(path(1)?, false, true, Success::Descriptor),
            "MoveFileW" | "MoveFileA" | "MoveFileExW" | "MoveFileExA" => {
                opened(path(1)?, false, true, Success::Truth)
            }
            "CopyFileW" | "CopyFileA" | "CopyFileExW" | "CopyFileExA" => Some(Access {
                read: path(0),
                written: path(1),
                success: Success::Truth,
            }),
            _ => None,
        }
    }

    /// The file on this machine that the program names at `address`.
    fn opened_path(&self, address: u64, wide: bool) -> Option<PathBuf> {
        let named = self
            .opened_text(address, wide)
            .filter(|path| !path.is_empty())
            .filter(|path| !(cfg!(windows) && names_a_device_or_pipe(path)))?;
        let path = self.host.host_path(&named);

        if path.is_absolute() {
            return Some(path);
        }

        match self.host.working_directory() {
            Some(folder) => Some(PathBuf::from(folder).join(path)),
            None => std::path::absolute(path).ok(),
        }
    }

    /// The text at `address`, or `None` when the program gave none: the call says so itself.
    fn opened_text(&self, address: u64, wide: bool) -> Option<String> {
        if address == 0 {
            return None;
        }

        if wide {
            self.wide_string(address).ok()
        } else {
            self.c_string(address).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::names_a_device_or_pipe;

    #[test]
    fn pipes_and_devices_are_told_from_files() {
        for name in [
            r"\\.\pipe\LOCAL\x",
            "//./pipe/x",
            r"\\.\NUL",
            r"\\?\pipe\x",
            r"\\server\PIPE\x",
        ] {
            assert!(names_a_device_or_pipe(name), "{name}");
        }

        for name in [
            r"C:\pipe\x",
            r"\\?\C:\x",
            r"\\server\share\pipe",
            "/tmp/pipe/x",
            "x",
        ] {
            assert!(!names_a_device_or_pipe(name), "{name}");
        }
    }
}
