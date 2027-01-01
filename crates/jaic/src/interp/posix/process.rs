//! Starting processes and the descriptor calls around it, for a program built for another
//! POSIX OS than the host's (`spawn`): `fcntl` commands and flags differ, and the file actions
//! and attributes of `posix_spawn` are each library's own objects.
//!
//! `fork`, `execvp`, `waitpid`, `poll` and the like mean the same in every POSIX library and
//! run natively (`foreign/reach.rs`). The program started is one of the host's.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_int};
use std::sync::Arc;

use super::native::NativePosix;
use super::signals::{HostSet, host_set};
use super::{Libraries, Open, PosixAbi};
use crate::interp::Window;
use crate::interp::errno::{Errno, HostErrno};
use crate::interp::globals::ZeroedBlock;
use crate::interp::sandbox::guest::write_word;
use crate::interp::spawn::{Action, Launch, Objects, Processes, Setting};

/// An `fcntl` command: its name, then Linux's (and bionic's) and macOS's numbers for it.
pub(super) const COMMANDS: &[(&str, u64, u64)] = &[
    ("F_DUPFD", 0, 0),
    ("F_GETFD", 1, 1),
    ("F_SETFD", 2, 2),
    ("F_GETFL", 3, 3),
    ("F_SETFL", 4, 4),
    ("F_DUPFD_CLOEXEC", 1030, 67),
];

/// macOS's `F_SETNOSIGPIPE`, which Linux has nothing like: writes to a pipe nobody reads fail
/// without a signal.
const NO_BROKEN_PIPE_SIGNAL: u64 = 73;

/// `F_GETFD`, `F_SETFD`, `F_SETFL` and `FD_CLOEXEC`, the same on every host.
const GET_DESCRIPTOR_FLAGS: c_int = 1;
const SET_DESCRIPTOR_FLAGS: c_int = 2;
const SET_STATUS_FLAGS: c_int = 4;
const CLOSE_ON_EXEC: c_int = 1;

/// What a program's `posix_spawnattr_t` asks for.
#[derive(Clone, Copy, Default)]
pub(super) struct Attributes {
    flags: u16,
    group: c_int,
    mask: Option<HostSet>,
    defaults: Option<HostSet>,
}

/// What the answered calls keep: the objects a program built.
#[derive(Default)]
pub(super) struct Spawns {
    objects: Objects<Attributes>,
    /// What `_NSGetEnviron` returns: a cell holding the host's `environ`.
    environment: Option<ZeroedBlock>,
}

/// The host's processes, for one call of a program built for `libraries.target`.
pub(super) struct HostProcesses<'a> {
    pub native: &'a mut NativePosix,
    pub libraries: Libraries,
    pub window: Option<&'a Arc<Window>>,
}

/// Room for the host's `posix_spawn_file_actions_t` or `posix_spawnattr_t`: a pointer on
/// macOS, up to 336 bytes on Linux.
#[repr(C, align(16))]
struct HostObject([u64; 64]);

unsafe extern "C" {
    static environ: *const *mut c_char;

    #[link_name = "fcntl"]
    fn host_fcntl(fd: c_int, command: c_int, ...) -> c_int;

    #[link_name = "pipe"]
    fn host_pipe(fds: *mut [c_int; 2]) -> c_int;

    fn posix_spawn(
        process: *mut c_int,
        path: *const c_char,
        actions: *const HostObject,
        attributes: *const HostObject,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;

    fn posix_spawnp(
        process: *mut c_int,
        file: *const c_char,
        actions: *const HostObject,
        attributes: *const HostObject,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;

    fn posix_spawn_file_actions_init(actions: *mut HostObject) -> c_int;
    fn posix_spawn_file_actions_destroy(actions: *mut HostObject) -> c_int;

    fn posix_spawn_file_actions_addopen(
        actions: *mut HostObject,
        fd: c_int,
        path: *const c_char,
        flags: c_int,
        mode: u32,
    ) -> c_int;

    fn posix_spawn_file_actions_adddup2(actions: *mut HostObject, fd: c_int, new: c_int) -> c_int;
    fn posix_spawn_file_actions_addclose(actions: *mut HostObject, fd: c_int) -> c_int;

    fn posix_spawn_file_actions_addchdir_np(actions: *mut HostObject, path: *const c_char)
    -> c_int;

    fn posix_spawnattr_init(attributes: *mut HostObject) -> c_int;
    fn posix_spawnattr_destroy(attributes: *mut HostObject) -> c_int;
    fn posix_spawnattr_setflags(attributes: *mut HostObject, flags: i16) -> c_int;
    fn posix_spawnattr_setpgroup(attributes: *mut HostObject, group: c_int) -> c_int;
    fn posix_spawnattr_setsigmask(attributes: *mut HostObject, set: *const HostSet) -> c_int;
    fn posix_spawnattr_setsigdefault(attributes: *mut HostObject, set: *const HostSet) -> c_int;
}

/// The pointers to `strings`, ending in null.
fn pointers(strings: &[CString]) -> Vec<*const c_char> {
    strings
        .iter()
        .map(|string| string.as_ptr())
        .chain([std::ptr::null()])
        .collect()
}

fn last_error() -> HostErrno {
    std::io::Error::last_os_error()
        .raw_os_error()
        .map_or(HostErrno(5), |code| HostErrno(code as u32))
}

/// The host's file actions and attributes of one start, destroyed when it is over.
struct HostSpawn {
    actions: HostObject,
    attributes: HostObject,
}

impl HostSpawn {
    fn new() -> Box<HostSpawn> {
        let mut spawn = Box::new(HostSpawn {
            actions: HostObject([0; 64]),
            attributes: HostObject([0; 64]),
        });

        // SAFETY: both are writable objects of the host's size or more.
        unsafe {
            posix_spawn_file_actions_init(&raw mut spawn.actions);
            posix_spawnattr_init(&raw mut spawn.attributes);
        }

        spawn
    }

    /// Add `action`; the host's error number.
    fn add(&mut self, action: &Action) -> c_int {
        let actions = &raw mut self.actions;

        // SAFETY: `actions` was initialised by `new`; paths are zero-terminated.
        unsafe {
            match action {
                Action::Open {
                    fd,
                    path,
                    flags,
                    mode,
                } => {
                    let path = terminated(path);

                    posix_spawn_file_actions_addopen(actions, *fd, path.as_ptr(), *flags, *mode)
                }
                Action::Duplicate {
                    from,
                    to,
                } => posix_spawn_file_actions_adddup2(actions, *from, *to),
                Action::Close(fd) => posix_spawn_file_actions_addclose(actions, *fd),
                Action::ChangeDirectory(path) => {
                    let path = terminated(path);

                    posix_spawn_file_actions_addchdir_np(actions, path.as_ptr())
                }
            }
        }
    }

    fn set(&mut self, wanted: &Attributes) {
        let attributes = &raw mut self.attributes;

        // SAFETY: `attributes` was initialised by `new`; the sets are the host's.
        unsafe {
            // The process group and signal flags have the same numbers in Linux's and
            // macOS's libraries.
            posix_spawnattr_setflags(attributes, (wanted.flags & 0xe) as i16);
            posix_spawnattr_setpgroup(attributes, wanted.group);

            if let Some(set) = &wanted.mask {
                posix_spawnattr_setsigmask(attributes, set);
            }

            if let Some(set) = &wanted.defaults {
                posix_spawnattr_setsigdefault(attributes, set);
            }
        }
    }
}

impl Drop for HostSpawn {
    fn drop(&mut self) {
        // SAFETY: both were initialised by `new`.
        unsafe {
            posix_spawn_file_actions_destroy(&raw mut self.actions);
            posix_spawnattr_destroy(&raw mut self.attributes);
        }
    }
}

/// `bytes` as a C string; they were read up to a terminator, so hold none.
fn terminated(bytes: &[u8]) -> CString {
    CString::new(bytes).unwrap_or_default()
}

impl Processes for HostProcesses<'_> {
    type Attributes = Attributes;
    type Error = HostErrno;

    fn error(&self, error: Errno) -> HostErrno {
        self.libraries.host_errno(error)
    }

    fn number(&self, error: HostErrno) -> u64 {
        u64::from(self.libraries.to_target(error).0)
    }

    fn fail(&mut self, error: HostErrno) -> u64 {
        self.native.fail(self.libraries, error)
    }

    fn objects(&mut self) -> &mut Objects<Attributes> {
        &mut self.native.spawns.objects
    }

    /// The commands in `COMMANDS`; `None` for the others, whose argument is a structure each
    /// library lays out its own way.
    fn control(&mut self, fd: i32, command: u32, value: u64) -> Option<Result<u64, HostErrno>> {
        let libraries = self.libraries;
        let number = |abi: PosixAbi, &(_, linux, darwin): &(&str, u64, u64)| {
            if abi.darwin() {
                darwin
            } else {
                linux
            }
        };

        if libraries.target.darwin() && u64::from(command) == NO_BROKEN_PIPE_SIGNAL {
            // The compiler ignores the signal, as every Rust program does, so on Linux only
            // the descriptor is checked.
            let command = if libraries.host.darwin() {
                NO_BROKEN_PIPE_SIGNAL as c_int
            } else {
                GET_DESCRIPTOR_FLAGS
            };
            // SAFETY: both commands read a number at most.
            let result = unsafe { host_fcntl(fd, command, value as c_int) };

            return Some(if result < 0 {
                Err(last_error())
            } else {
                Ok(0)
            });
        }

        let command = COMMANDS
            .iter()
            .find(|entry| number(libraries.target, entry) == u64::from(command))?;
        let value = match command.0 {
            "F_SETFL" => {
                // The access mode and creation flags cannot change and are left out.
                let (open, _) = libraries.target.decode_open(u64::from(value as u32));

                libraries.host.encode_open(open) as c_int
            }
            "F_GETFD" | "F_GETFL" => 0,
            _ => value as c_int,
        };
        let host = number(libraries.host, command) as c_int;
        // SAFETY: these commands read a number at most.
        let result = unsafe { host_fcntl(fd, host, value) };

        if result < 0 {
            return Some(Err(last_error()));
        }

        Some(Ok(if command.0 == "F_GETFL" {
            let (open, _) = libraries.host.decode_open(result as u64);

            libraries.target.encode_open(open)
        } else {
            result as u64
        }))
    }

    fn pipe(&mut self, flags: u32) -> Result<[i32; 2], HostErrno> {
        let libraries = self.libraries;
        let (open, unknown) = libraries.target.decode_open(u64::from(flags));

        if unknown != 0 {
            return Err(libraries.host_errno(Errno::INVAL));
        }

        let mut fds = [0; 2];

        // SAFETY: `fds` holds the two descriptors `pipe` writes.
        if unsafe { host_pipe(&raw mut fds) } != 0 {
            return Err(last_error());
        }

        let status = libraries.host.encode_open(Open {
            nonblock: true,
            ..Open::default()
        }) as c_int;

        for fd in fds {
            // SAFETY: the descriptor was just made here; the commands read a number at most.
            unsafe {
                if open.close_on_exec {
                    host_fcntl(fd, SET_DESCRIPTOR_FLAGS, CLOSE_ON_EXEC);
                }

                if open.nonblock {
                    host_fcntl(fd, SET_STATUS_FLAGS, status);
                }
            }
        }

        Ok(fds)
    }

    fn open_flags(&self, flags: u32) -> Option<i32> {
        let (open, unknown) = self.libraries.target.decode_open(u64::from(flags));

        (unknown == 0).then(|| self.libraries.host.encode_open(open) as c_int)
    }

    fn set(&mut self, attributes: &mut Attributes, setting: Setting) {
        match setting {
            Setting::Flags(flags) => attributes.flags = flags as u16,
            Setting::Group(group) => attributes.group = group,
            Setting::Mask(set) => attributes.mask = Some(host_set(self.libraries, set.0)),
            Setting::Defaults(set) => attributes.defaults = Some(host_set(self.libraries, set.0)),
        }
    }

    fn start(&mut self, launch: Launch<'_, Attributes>) -> Result<i32, HostErrno> {
        let path = terminated(&launch.program);
        let argv: Vec<CString> = launch.arguments.iter().map(|a| terminated(a)).collect();
        let envp: Vec<CString> = launch.environment.iter().map(|e| terminated(e)).collect();
        let argument_pointers = pointers(&argv);
        let environment_pointers = pointers(&envp);
        let mut host = HostSpawn::new();

        for action in launch.actions {
            let status = host.add(action);

            if status != 0 {
                return Err(HostErrno(status as u32));
            }
        }

        if let Some(wanted) = launch.attributes {
            host.set(wanted);
        }

        let start = if launch.search {
            posix_spawnp
        } else {
            posix_spawn
        };
        let mut process = 0;
        // SAFETY: the objects are initialised, and the strings and pointer arrays outlive
        // the call.
        let status = unsafe {
            start(
                &raw mut process,
                path.as_ptr(),
                &raw const host.actions,
                &raw const host.attributes,
                argument_pointers.as_ptr(),
                environment_pointers.as_ptr(),
            )
        };

        if status == 0 {
            Ok(process)
        } else {
            Err(HostErrno(status as u32))
        }
    }

    fn environment_pointer(&mut self) -> Option<u64> {
        let spawns = &mut self.native.spawns;

        if spawns.environment.is_none() {
            spawns.environment = Some(ZeroedBlock::in_window(self.window, 8, 8)?);
        }

        let cell = spawns.environment.as_ref()?.addr();
        // SAFETY: `environ` is the C library's own variable.
        let current = unsafe { environ };

        write_word(cell, current.expose_provenance() as u64);
        Some(cell)
    }
}
