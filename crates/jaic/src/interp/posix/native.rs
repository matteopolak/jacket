//! Compile-time calls to the C library of another POSIX OS than the host's (a Linux program's
//! `#run` on a macOS host), answered in the program's ABI over the host's files.
//!
//! The calls whose meaning is the same in both libraries run natively (`foreign.rs` decides
//! which), so descriptors and `FILE*` streams are the host's own. What differs is answered
//! here: `errno` (the program's own cell, in its numbers), the open flags, `struct stat`,
//! directory streams and `struct dirent`, `strerror`, and the stat-family system calls.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]
use std::ffi::CStr;
use std::sync::Arc;

use super::Libraries;
use super::memory::HostMappings;
use super::process::{HostProcesses, Spawns};
use crate::fxhash::HashMap;
use crate::interp::Window;
use crate::interp::clock::host::HostClock;
use crate::interp::clock::{self, TimeCall};
use crate::interp::errno::{Errno, HostErrno, ProgramErrno};
use crate::interp::files::Fd;
use crate::interp::files::calls::{self, FileCall, FileRequest};
use crate::interp::files::host_files::{HostLibrary, HostWorld};
use crate::interp::globals::ZeroedBlock;
use crate::interp::mapping::{self, MapCall};
use crate::interp::processors;
use crate::interp::sandbox::guest::{read_uint, write_bytes, write_uint};
use crate::interp::signals::SignalCall;
use crate::interp::spawn::{self, SpawnCall};
use crate::interp::thread_calls::SyncCall;

/// A procedure answered here, by the name the program's C library gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum PosixFn {
    ErrnoAddress,
    /// A file call the host's library cannot take as the program makes it.
    File(FileCall),
    Strerror,
    Sysconf,
    SysctlByName,
    /// A time call whose numbers or records differ between the libraries.
    Time(TimeCall),
    Signal(SignalCall),
    Process(SpawnCall),
    Memory(MapCall),
    /// Answered by the thread scheduler (`threads/posix_sync.rs`), which may have to block.
    Sync(SyncCall),
}

impl PosixFn {
    /// The procedure `symbol` names; Darwin's x86-64 names (`stat$INODE64`) are those of its
    /// 64-bit-inode records, the only ones answered.
    pub(in crate::interp) fn from_name(symbol: &str) -> Option<PosixFn> {
        let name = symbol.strip_suffix("$INODE64").unwrap_or(symbol);

        Some(match name {
            "__errno_location" | "__error" | "__errno" => PosixFn::ErrnoAddress,
            "strerror" => PosixFn::Strerror,
            "sysconf" => PosixFn::Sysconf,
            "sysctlbyname" => PosixFn::SysctlByName,
            _ => {
                if let Some(call) = answered_file_call(symbol) {
                    return Some(PosixFn::File(call));
                }

                return TimeCall::from_name(name)
                    .filter(|call| call.differs_between_libraries())
                    .map(PosixFn::Time)
                    .or_else(|| SignalCall::from_name(name).map(PosixFn::Signal))
                    .or_else(|| {
                        SpawnCall::from_name(name)
                            .filter(|call| call.differs_between_libraries())
                            .map(PosixFn::Process)
                    })
                    .or_else(|| MapCall::from_name(name).map(PosixFn::Memory))
                    .or_else(|| SyncCall::from_name(name).map(PosixFn::Sync));
            }
        })
    }
}

/// The file calls answered here: those whose flags or records differ between the libraries.
fn answered_file_call(symbol: &str) -> Option<FileCall> {
    FileCall::from_name(symbol).filter(|call| {
        matches!(
            call,
            FileCall::Open
                | FileCall::OpenUnder
                | FileCall::Stat
                | FileCall::LinkStat
                | FileCall::DescriptorStat
                | FileCall::StatUnder
                | FileCall::SystemCall
                | FileCall::OpenDirectory
                | FileCall::ReadDirectory
                | FileCall::CloseDirectory
        )
    })
}

/// The state the answered calls keep for one interpreter.
#[derive(Default)]
pub(in crate::interp) struct NativePosix {
    /// The program's `errno`, in its own numbers; made when it first asks for the address.
    errno: Option<ZeroedBlock>,
    files: HostLibrary,
    /// `strerror` results by error number; they stay valid for the whole run, like libc's.
    texts: HashMap<u64, ZeroedBlock>,
    pub(super) spawns: Spawns,
    /// What `mach_task_self_` holds.
    task: Option<ZeroedBlock>,
}

unsafe extern "C" {
    #[link_name = "strerror"]
    fn host_strerror(code: i32) -> *const std::ffi::c_char;

    #[link_name = "sysconf"]
    fn host_sysconf(name: i32) -> std::ffi::c_long;
}

impl NativePosix {
    /// Answer `fun` for a program of `libraries.target`, with its arguments `args`. Runs
    /// inside `guest::with_memory`. `None`: these arguments ask for something not answered
    /// here (another system call, a directory descriptor other than the working directory).
    pub(in crate::interp) fn foreign(
        &mut self,
        libraries: Libraries,
        window: Option<&Arc<Window>>,
        fun: PosixFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);

        // A call that fails writes `errno`, whether or not the program has asked for it yet.
        self.errno_address(window)?;

        Some(match fun {
            PosixFn::Time(call) => {
                // None of these returns the shared `struct tm`.
                let none = || None;

                match clock::answer(&mut HostClock, libraries.target, none, call, args)? {
                    Ok(value) => value,
                    Err(failed) => {
                        let code = libraries.host_errno(failed.errno);

                        self.set_from_host_errno(libraries, code);
                        failed.returns
                    }
                }
            }
            PosixFn::Signal(call) => self.signal(libraries, call, args)?,
            PosixFn::Process(call) => {
                let mut processes = HostProcesses {
                    native: self,
                    libraries,
                    window,
                };

                spawn::answer(&mut processes, call, args)?
            }
            // A 32-bit program's addresses are offsets into its window, which the host does
            // not map into.
            PosixFn::Memory(_) if window.is_some() => return None,
            PosixFn::Memory(call) => {
                let mut mappings = HostMappings {
                    native: self,
                    libraries,
                };

                mapping::answer(&mut mappings, call, args)?
            }
            PosixFn::Sync(_) => return None,
            PosixFn::ErrnoAddress => self.errno_address(window)?,
            PosixFn::File(call) => self.file_call(libraries, window, call, args)?,
            PosixFn::Strerror => self.strerror(libraries, window, arg(0) as i32 as i64 as u64)?,
            PosixFn::Sysconf => {
                let name = libraries
                    .host
                    .sysconf_name(libraries.target.sysconf_setting(arg(0) as i32)?);

                // SAFETY: `sysconf` reads only its number argument.
                unsafe { host_sysconf(name as i32) as u64 }
            }
            PosixFn::SysctlByName => match processors::sysctl(args)? {
                Ok(()) => 0,
                Err(code) => self.fail(libraries, libraries.host_errno(code)),
            },
        })
    }

    /// The address of a foreign variable the compiler holds itself: `mach_task_self_`, a
    /// number only the answered Mach calls receive.
    pub(in crate::interp) fn data(
        &mut self,
        window: Option<&Arc<Window>>,
        symbol: &str,
    ) -> Option<u64> {
        if symbol != "mach_task_self_" {
            return None;
        }

        if self.task.is_none() {
            self.task = Some(ZeroedBlock::in_window(window, 4, 4)?);
        }

        self.task.as_ref().map(ZeroedBlock::addr)
    }

    /// The program's `errno`, in the host's numbers: what a native call should start with. The
    /// cell is made here if need be, so what the call leaves is kept even when the program
    /// asks for `errno`'s address only after it.
    pub(in crate::interp) fn host_errno(
        &mut self,
        libraries: Libraries,
        window: Option<&Arc<Window>>,
    ) -> HostErrno {
        match self.errno_address(window) {
            Some(cell) => libraries.to_host(ProgramErrno(read_uint(cell, 4) as u32)),
            None => HostErrno(0),
        }
    }

    /// A native call left the host's error `code`: the program now reads it as its own.
    pub(in crate::interp) fn set_from_host_errno(&mut self, libraries: Libraries, code: HostErrno) {
        if let Some(cell) = &self.errno {
            write_uint(cell.addr(), 4, u64::from(libraries.to_target(code).0));
        }
    }

    fn errno_address(&mut self, window: Option<&Arc<Window>>) -> Option<u64> {
        if self.errno.is_none() {
            self.errno = Some(ZeroedBlock::in_window(window, 4, 4)?);
        }

        self.errno.as_ref().map(ZeroedBlock::addr)
    }

    /// Set the program's `errno` to the host's error `code`; returns -1.
    pub(super) fn fail(&mut self, libraries: Libraries, code: HostErrno) -> u64 {
        self.set_from_host_errno(libraries, code);
        u64::MAX
    }

    /// A file call on the host's own files, answered in the program's numbers and records.
    fn file_call(
        &mut self,
        libraries: Libraries,
        window: Option<&Arc<Window>>,
        call: FileCall,
        args: &[u64],
    ) -> Option<u64> {
        let request = call.read(libraries.target, args)?;
        let opens = match request {
            FileRequest::Open {
                flags, ..
            }
            | FileRequest::OpenUnder {
                flags, ..
            } => Some(flags),
            _ => None,
        };

        // A flag the program's library gives no meaning to is not passed on as another.
        if opens.is_some_and(|flags| libraries.target.decode_open(u64::from(flags.0)).1 != 0) {
            return Some(self.fail(libraries, libraries.host_errno(Errno::INVAL)));
        }

        let mut world = HostWorld::new(&mut self.files, libraries.target, window);

        match calls::serve(&mut world, call, request)? {
            Ok(value) => {
                // The program reads, writes and closes it through the host's library.
                if opens.is_some() {
                    self.files.files.hand_over(Fd(value as i32));
                }

                Some(value)
            }
            Err(failed) => {
                let cell = self.errno_address(window)?;

                write_uint(cell, 4, u64::from(libraries.target.errno(failed.errno).0));
                Some(failed.returns)
            }
        }
    }

    /// The text of the program's error `code`: the host's text for the same error.
    fn strerror(
        &mut self,
        libraries: Libraries,
        window: Option<&Arc<Window>>,
        code: u64,
    ) -> Option<u64> {
        if let Some(text) = self.texts.get(&code) {
            return Some(text.addr());
        }

        // SAFETY: `strerror` returns a zero-terminated string the C library keeps; it is
        // copied before any other call can change it.
        let text = unsafe {
            CStr::from_ptr(host_strerror(
                libraries.to_host(ProgramErrno(code as u32)).0 as i32,
            ))
        }
        .to_bytes()
        .to_vec();
        let block = ZeroedBlock::in_window(window, text.len() + 1, 1)?;

        write_bytes(block.addr(), &text);
        let address = block.addr();

        self.texts.insert(code, block);
        Some(address)
    }
}
