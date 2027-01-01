//! Starting processes and the descriptor calls around it, for a program built for another
//! POSIX OS than the host's: `fcntl` commands and flags differ, and the file actions and
//! attributes of `posix_spawn` are each library's own objects.
//!
//! `fork`, `execvp`, `waitpid`, `poll` and the like mean the same in every POSIX library and
//! run natively (`foreign/reach.rs`). The program started is one of the host's.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_int};
use std::sync::Arc;

use super::native::{NativePosix, c_string};
use super::signals::{HostSet, host_set};
use super::{Libraries, Open, PosixAbi};
use crate::fxhash::HashMap;
use crate::interp::Window;
use crate::interp::errno::{Errno, HostErrno};
use crate::interp::globals::ZeroedBlock;
use crate::interp::sandbox::guest::{layout, read_word, write_uint, write_word};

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

/// A `posix_spawn` file action, in the host's numbers.
enum Action {
    Open(c_int, CString, c_int, u32),
    Dup2(c_int, c_int),
    Close(c_int),
    ChangeDirectory(CString),
}

/// What a program's `posix_spawnattr_t` asks for.
#[derive(Clone, Copy, Default)]
struct Attributes {
    flags: u16,
    group: c_int,
    mask: Option<HostSet>,
    defaults: Option<HostSet>,
}

/// The file actions and attributes a program built, by the address of its object.
#[derive(Default)]
pub(super) struct Spawns {
    actions: HashMap<u64, Vec<Action>>,
    attributes: HashMap<u64, Attributes>,
    /// What `_NSGetEnviron` returns: a cell holding the host's `environ`.
    environment: Option<ZeroedBlock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum ProcessFn {
    Fcntl,
    Pipe2,
    Spawn,
    SpawnOnPath,
    ActionsInit,
    ActionsDestroy,
    AddOpen,
    AddDup2,
    AddClose,
    AddChangeDirectory,
    AttributesInit,
    AttributesDestroy,
    SetFlags,
    SetGroup,
    SetMask,
    SetDefaults,
    Environment,
}

impl ProcessFn {
    pub(super) fn from_name(symbol: &str) -> Option<ProcessFn> {
        use ProcessFn as F;

        Some(match symbol {
            "fcntl" | "fcntl64" | "__fcntl_time64" => F::Fcntl,
            "pipe2" => F::Pipe2,
            "posix_spawn" => F::Spawn,
            "posix_spawnp" => F::SpawnOnPath,
            "posix_spawn_file_actions_init" => F::ActionsInit,
            "posix_spawn_file_actions_destroy" => F::ActionsDestroy,
            "posix_spawn_file_actions_addopen" => F::AddOpen,
            "posix_spawn_file_actions_adddup2" => F::AddDup2,
            "posix_spawn_file_actions_addclose" => F::AddClose,
            "posix_spawn_file_actions_addchdir_np" | "posix_spawn_file_actions_addchdir" => {
                F::AddChangeDirectory
            }
            "posix_spawnattr_init" => F::AttributesInit,
            "posix_spawnattr_destroy" => F::AttributesDestroy,
            "posix_spawnattr_setflags" => F::SetFlags,
            "posix_spawnattr_setpgroup" => F::SetGroup,
            "posix_spawnattr_setsigmask" => F::SetMask,
            "posix_spawnattr_setsigdefault" => F::SetDefaults,
            "_NSGetEnviron" => F::Environment,
            _ => return None,
        })
    }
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

/// The strings of the null-terminated pointer array at `addr`.
fn strings(addr: u64) -> Vec<CString> {
    if addr == 0 {
        return Vec::new();
    }

    let pointer = u64::from(layout().pointer_size);

    (0..u64::MAX)
        .map(|i| read_word(addr + i * pointer))
        .take_while(|&string| string != 0)
        .map(c_string)
        .collect()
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

/// The program's `open` flags `flags` as the host's; `None` with a flag not named.
fn host_flags(libraries: Libraries, flags: u64) -> Option<c_int> {
    let (open, unknown) = libraries.target.decode_open(flags as u32 as u64);

    (unknown == 0).then(|| libraries.host.encode_open(open) as c_int)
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
                Action::Open(fd, path, flags, mode) => {
                    posix_spawn_file_actions_addopen(actions, *fd, path.as_ptr(), *flags, *mode)
                }
                Action::Dup2(fd, new) => posix_spawn_file_actions_adddup2(actions, *fd, *new),
                Action::Close(fd) => posix_spawn_file_actions_addclose(actions, *fd),
                Action::ChangeDirectory(path) => {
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

impl NativePosix {
    pub(super) fn process(
        &mut self,
        libraries: Libraries,
        window: Option<&Arc<Window>>,
        fun: ProcessFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let fd = |i: usize| arg(i) as c_int;

        // The `posix_spawn` family returns its error number; the rest leave it in `errno`.
        Some(match fun {
            ProcessFn::Fcntl => self.fcntl(libraries, args)?,
            ProcessFn::Pipe2 => self.pipe2(libraries, arg(0), arg(1)),
            ProcessFn::Spawn | ProcessFn::SpawnOnPath => {
                self.spawn(libraries, fun == ProcessFn::SpawnOnPath, args)
            }
            ProcessFn::ActionsInit => {
                self.spawns.actions.insert(arg(0), Vec::new());
                0
            }
            ProcessFn::ActionsDestroy => {
                self.spawns.actions.remove(&arg(0));
                0
            }
            ProcessFn::AddOpen => {
                let flags = host_flags(libraries, arg(3))?;
                let action = Action::Open(fd(1), c_string(arg(2)), flags, arg(4) as u32);

                self.add_action(libraries, arg(0), action)
            }
            ProcessFn::AddDup2 => self.add_action(libraries, arg(0), Action::Dup2(fd(1), fd(2))),
            ProcessFn::AddClose => self.add_action(libraries, arg(0), Action::Close(fd(1))),
            ProcessFn::AddChangeDirectory => {
                let action = Action::ChangeDirectory(c_string(arg(1)));

                self.add_action(libraries, arg(0), action)
            }
            ProcessFn::AttributesInit => {
                self.spawns.attributes.insert(arg(0), Attributes::default());
                0
            }
            ProcessFn::AttributesDestroy => {
                self.spawns.attributes.remove(&arg(0));
                0
            }
            ProcessFn::SetFlags
            | ProcessFn::SetGroup
            | ProcessFn::SetMask
            | ProcessFn::SetDefaults => {
                let set = matches!(fun, ProcessFn::SetMask | ProcessFn::SetDefaults)
                    .then(|| host_set(libraries, arg(1)));
                let Some(attributes) = self.spawns.attributes.get_mut(&arg(0)) else {
                    return Some(u64::from(libraries.target.errno(Errno::INVAL).0));
                };

                match fun {
                    ProcessFn::SetFlags => attributes.flags = arg(1) as u16,
                    ProcessFn::SetGroup => attributes.group = fd(1),
                    ProcessFn::SetMask => attributes.mask = set,
                    _ => attributes.defaults = set,
                }

                0
            }
            ProcessFn::Environment => {
                if self.spawns.environment.is_none() {
                    self.spawns.environment = Some(ZeroedBlock::in_window(window, 8, 8)?);
                }

                let cell = self.spawns.environment.as_ref()?.addr();
                // SAFETY: `environ` is the C library's own variable.
                let current = unsafe { environ };

                write_word(cell, current.expose_provenance() as u64);
                cell
            }
        })
    }

    fn add_action(&mut self, libraries: Libraries, object: u64, action: Action) -> u64 {
        match self.spawns.actions.get_mut(&object) {
            Some(actions) => {
                actions.push(action);
                0
            }
            None => u64::from(libraries.target.errno(Errno::INVAL).0),
        }
    }

    /// `fcntl` for the commands in `COMMANDS`; `None` for the others, whose argument is a
    /// structure each library lays out its own way.
    fn fcntl(&mut self, libraries: Libraries, args: &[u64]) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let number = |abi: PosixAbi, &(_, linux, darwin): &(&str, u64, u64)| {
            if abi.darwin() {
                darwin
            } else {
                linux
            }
        };

        if libraries.target.darwin() && arg(1) as u32 as u64 == NO_BROKEN_PIPE_SIGNAL {
            // The compiler ignores the signal, as every Rust program does, so on Linux only
            // the descriptor is checked.
            let command = if libraries.host.darwin() {
                NO_BROKEN_PIPE_SIGNAL as c_int
            } else {
                GET_DESCRIPTOR_FLAGS
            };
            // SAFETY: both commands read a number at most.
            let result = unsafe { host_fcntl(arg(0) as c_int, command, arg(2) as c_int) };

            return Some(if result < 0 {
                self.fail(libraries, last_error())
            } else {
                0
            });
        }

        let command = COMMANDS
            .iter()
            .find(|entry| number(libraries.target, entry) == arg(1) as u32 as u64)?;
        let value = match command.0 {
            "F_SETFL" => {
                // The access mode and creation flags cannot change and are left out.
                let (open, _) = libraries.target.decode_open(arg(2) as u32 as u64);

                libraries.host.encode_open(open) as c_int
            }
            "F_GETFD" | "F_GETFL" => 0,
            _ => arg(2) as c_int,
        };
        let host = number(libraries.host, command) as c_int;
        // SAFETY: these commands read a number at most.
        let result = unsafe { host_fcntl(arg(0) as c_int, host, value) };

        if result < 0 {
            return Some(self.fail(libraries, last_error()));
        }

        Some(if command.0 == "F_GETFL" {
            let (open, _) = libraries.host.decode_open(result as u64);

            libraries.target.encode_open(open)
        } else {
            result as u64
        })
    }

    fn pipe2(&mut self, libraries: Libraries, out: u64, flags: u64) -> u64 {
        let (open, unknown) = libraries.target.decode_open(flags as u32 as u64);

        if unknown != 0 {
            return self.fail(libraries, libraries.host_errno(Errno::INVAL));
        }

        let mut fds = [0; 2];

        // SAFETY: `fds` holds the two descriptors `pipe` writes.
        if unsafe { host_pipe(&raw mut fds) } != 0 {
            return self.fail(libraries, last_error());
        }

        let status = libraries.host.encode_open(Open {
            nonblock: true,
            ..Open::default()
        }) as c_int;

        for (i, fd) in fds.into_iter().enumerate() {
            // SAFETY: the descriptor was just made here; the commands read a number at most.
            unsafe {
                if open.close_on_exec {
                    host_fcntl(fd, SET_DESCRIPTOR_FLAGS, CLOSE_ON_EXEC);
                }

                if open.nonblock {
                    host_fcntl(fd, SET_STATUS_FLAGS, status);
                }
            }

            write_uint(out + 4 * i as u64, 4, fd as u64);
        }

        0
    }

    /// `posix_spawn(pid, path, actions, attributes, argv, envp)` and `posix_spawnp`.
    fn spawn(&mut self, libraries: Libraries, on_path: bool, args: &[u64]) -> u64 {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let path = c_string(arg(1));
        let argv = strings(arg(4));
        let envp = strings(arg(5));
        let argument_pointers = pointers(&argv);
        let environment_pointers = pointers(&envp);
        let mut host = HostSpawn::new();

        if arg(2) != 0 {
            let Some(actions) = self.spawns.actions.get(&arg(2)) else {
                return u64::from(libraries.target.errno(Errno::INVAL).0);
            };

            for action in actions {
                let status = host.add(action);

                if status != 0 {
                    return u64::from(libraries.to_target(HostErrno(status as u32)).0);
                }
            }
        }

        if arg(3) != 0 {
            let Some(wanted) = self.spawns.attributes.get(&arg(3)) else {
                return u64::from(libraries.target.errno(Errno::INVAL).0);
            };

            host.set(wanted);
        }

        let start = if on_path {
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

        if status == 0 && arg(0) != 0 {
            write_uint(arg(0), 4, process as u64);
        }

        u64::from(libraries.to_target(HostErrno(status as u32)).0)
    }
}
