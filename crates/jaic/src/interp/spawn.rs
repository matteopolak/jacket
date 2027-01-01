//! Starting processes: the `posix_spawn` family, `pipe2` and `fcntl`, over either kind of world.
//!
//! [`Processes`] is what a world does: the machine's own children are in `posix/process.rs`
//! (for a program of another POSIX system; the rest call the C library natively), and the
//! supervised ones of a trusted sandbox in `sandbox/children.rs`, which also reads, polls,
//! waits for and signals them. The table below describes each call once, and [`answer`]
//! decodes it, keeps the file actions and attributes a program builds, and reports errors as
//! the call does.
#![cfg_attr(
    not(unix),
    expect(
        dead_code,
        reason = "only Unix starts programs here; elsewhere the names alone are looked up"
    )
)]

use super::errno::Errno;
use super::params::{GuestAddr, Text, calls};
use super::sandbox::guest::{layout, read_word, write_uint};
use crate::fxhash::HashMap;

calls! {
    /// A procedure that starts processes, or that the descriptors to talk to one need.
    pub(super) enum SpawnCall => SpawnRequest, fails: Fails;
    Control(fd: i32, command: u32, value: u64) = "fcntl" | "fcntl64" | "__fcntl_time64" => Fails::MinusOne,
    Pipe(ends: GuestAddr) = "pipe" => Fails::MinusOne,
    PipeWith(ends: GuestAddr, flags: u32) = "pipe2" => Fails::MinusOne,
    Spawn(process: GuestAddr, program: Text, actions: GuestAddr, attributes: GuestAddr, arguments: GuestAddr, environment: GuestAddr) = "posix_spawn" => Fails::Returned,
    SpawnOnPath(process: GuestAddr, program: Text, actions: GuestAddr, attributes: GuestAddr, arguments: GuestAddr, environment: GuestAddr) = "posix_spawnp" => Fails::Returned,
    ActionsInit(object: GuestAddr) = "posix_spawn_file_actions_init" => Fails::Returned,
    ActionsDestroy(object: GuestAddr) = "posix_spawn_file_actions_destroy" => Fails::Returned,
    AddOpen(object: GuestAddr, fd: i32, path: Text, flags: u32, mode: u32) = "posix_spawn_file_actions_addopen" => Fails::Returned,
    AddDuplicate(object: GuestAddr, from: i32, to: i32) = "posix_spawn_file_actions_adddup2" => Fails::Returned,
    AddClose(object: GuestAddr, fd: i32) = "posix_spawn_file_actions_addclose" => Fails::Returned,
    AddChangeDirectory(object: GuestAddr, path: Text) = "posix_spawn_file_actions_addchdir_np" | "posix_spawn_file_actions_addchdir" => Fails::Returned,
    AttributesInit(object: GuestAddr) = "posix_spawnattr_init" => Fails::Returned,
    AttributesDestroy(object: GuestAddr) = "posix_spawnattr_destroy" => Fails::Returned,
    SetFlags(object: GuestAddr, flags: u32) = "posix_spawnattr_setflags" => Fails::Returned,
    SetGroup(object: GuestAddr, group: i32) = "posix_spawnattr_setpgroup" => Fails::Returned,
    SetMask(object: GuestAddr, signals: GuestAddr) = "posix_spawnattr_setsigmask" => Fails::Returned,
    SetDefaults(object: GuestAddr, signals: GuestAddr) = "posix_spawnattr_setsigdefault" => Fails::Returned,
    EnvironmentPointer() = "_NSGetEnviron" => Fails::MinusOne,
}

/// How a failed call reports its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fails {
    /// -1, with `errno` set.
    MinusOne,
    /// The error number itself, as the `posix_spawn` family does.
    Returned,
}

impl SpawnCall {
    /// Whether the POSIX libraries disagree about the call's numbers or objects, or only some
    /// have it: a program built for another than the host's has it answered here.
    pub(super) fn differs_between_libraries(self) -> bool {
        self != SpawnCall::Pipe
    }

    /// Whether a sandbox that may start processes answers the call. It gives a child no
    /// attributes and opens no file for one.
    pub(super) fn supervised(self) -> bool {
        use SpawnCall as C;

        !matches!(
            self,
            C::AddOpen
                | C::AttributesInit
                | C::AttributesDestroy
                | C::SetFlags
                | C::SetGroup
                | C::SetMask
                | C::SetDefaults
        )
    }
}

/// What a child does before its program starts.
#[derive(Clone, Debug)]
pub(super) enum Action {
    /// Open `path` as descriptor `fd`, with the world's own flags.
    Open {
        fd: i32,
        path: Vec<u8>,
        flags: i32,
        mode: u32,
    },
    Duplicate {
        from: i32,
        to: i32,
    },
    Close(i32),
    ChangeDirectory(Vec<u8>),
}

/// One thing a program sets in its attributes object.
#[derive(Clone, Copy, Debug)]
pub(super) enum Setting {
    Flags(u32),
    Group(i32),
    /// The signal set at this address.
    Mask(GuestAddr),
    Defaults(GuestAddr),
}

/// The file actions and attributes a program built, by the address of its object.
#[derive(Default)]
pub(super) struct Objects<A> {
    actions: HashMap<u64, Vec<Action>>,
    attributes: HashMap<u64, A>,
}

/// A program to start.
pub(super) struct Launch<'a, A> {
    /// Whether a name without a slash is looked for along `PATH`.
    pub search: bool,
    pub program: Vec<u8>,
    pub arguments: Vec<Vec<u8>>,
    /// The environment the program passes, `name=value` each.
    pub environment: Vec<Vec<u8>>,
    pub actions: &'a [Action],
    pub attributes: Option<&'a A>,
}

/// The processes of one kind of world.
pub(super) trait Processes {
    /// What a `posix_spawnattr_t` asks for.
    type Attributes: Default;
    /// How this world numbers errors.
    type Error: Copy;

    fn error(&self, error: Errno) -> Self::Error;

    /// `error` as a call that returns it does.
    fn number(&self, error: Self::Error) -> u64;

    /// What a call that fails with `error` returns, setting `errno`.
    fn fail(&mut self, error: Self::Error) -> u64;

    fn objects(&mut self) -> &mut Objects<Self::Attributes>;

    /// `fcntl`. `None`: this world cannot perform `command`.
    fn control(&mut self, fd: i32, command: u32, value: u64) -> Option<Result<u64, Self::Error>>;

    /// A pipe's reading and writing ends, with the program's `O_` flags.
    fn pipe(&mut self, flags: u32) -> Result<[i32; 2], Self::Error>;

    /// The program's `open` flags as a file action takes them; `None` for ones it cannot.
    fn open_flags(&self, flags: u32) -> Option<i32>;

    fn set(&mut self, attributes: &mut Self::Attributes, setting: Setting);

    /// Starts a program and returns the child's id.
    fn start(&mut self, launch: Launch<'_, Self::Attributes>) -> Result<i32, Self::Error>;

    /// What `_NSGetEnviron` returns: a cell holding the `environ` the program sees.
    fn environment_pointer(&mut self) -> Option<u64>;
}

/// The strings of the null-terminated pointer array at `at`.
fn strings(GuestAddr(at): GuestAddr) -> Vec<Vec<u8>> {
    if at == 0 {
        return Vec::new();
    }

    let pointer = u64::from(layout().pointer_size);

    (0..u64::MAX)
        .map(|i| read_word(at + i * pointer))
        .take_while(|&string| string != 0)
        .map(|string| text(Text(GuestAddr(string))))
        .collect()
}

/// A string argument; nothing for a null pointer.
fn text(string: Text) -> Vec<u8> {
    string.bytes().unwrap_or_default()
}

/// Performs `call` on `world`. Runs inside `guest::with_memory`. `None`: the world cannot.
pub(super) fn answer<W: Processes>(world: &mut W, call: SpawnCall, args: &[u64]) -> Option<u64> {
    let result = perform(world, call.request(args))?;

    Some(match result {
        Ok(value) => value,
        Err(error) => match call.fails() {
            Fails::Returned => world.number(error),
            Fails::MinusOne => world.fail(error),
        },
    })
}

fn perform<W: Processes>(world: &mut W, request: SpawnRequest) -> Option<Result<u64, W::Error>> {
    use SpawnRequest as R;

    let value = match request {
        R::Control {
            fd,
            command,
            value,
        } => return world.control(fd, command, value),
        R::Pipe {
            ends,
        } => return Some(pipe(world, ends, 0)),
        R::PipeWith {
            ends,
            flags,
        } => return Some(pipe(world, ends, flags)),
        R::Spawn {
            process,
            program,
            actions,
            attributes,
            arguments,
            environment,
        } => {
            let paths = (program, arguments, environment);

            return Some(spawn(world, false, process, paths, actions, attributes));
        }
        R::SpawnOnPath {
            process,
            program,
            actions,
            attributes,
            arguments,
            environment,
        } => {
            let paths = (program, arguments, environment);

            return Some(spawn(world, true, process, paths, actions, attributes));
        }
        R::ActionsInit {
            object,
        } => {
            world.objects().actions.insert(object.0, Vec::new());
            Ok(0)
        }
        R::ActionsDestroy {
            object,
        } => {
            world.objects().actions.remove(&object.0);
            Ok(0)
        }
        R::AddOpen {
            object,
            fd,
            path,
            flags,
            mode,
        } => {
            let action = Action::Open {
                fd,
                path: text(path),
                flags: world.open_flags(flags)?,
                mode,
            };

            add(world, object, action)
        }
        R::AddDuplicate {
            object,
            from,
            to,
        } => add(
            world,
            object,
            Action::Duplicate {
                from,
                to,
            },
        ),
        R::AddClose {
            object,
            fd,
        } => add(world, object, Action::Close(fd)),
        R::AddChangeDirectory {
            object,
            path,
        } => add(world, object, Action::ChangeDirectory(text(path))),
        R::AttributesInit {
            object,
        } => {
            let attributes = &mut world.objects().attributes;

            attributes.insert(object.0, W::Attributes::default());
            Ok(0)
        }
        R::AttributesDestroy {
            object,
        } => {
            world.objects().attributes.remove(&object.0);
            Ok(0)
        }
        R::SetFlags {
            object,
            flags,
        } => set(world, object, Setting::Flags(flags)),
        R::SetGroup {
            object,
            group,
        } => set(world, object, Setting::Group(group)),
        R::SetMask {
            object,
            signals,
        } => set(world, object, Setting::Mask(signals)),
        R::SetDefaults {
            object,
            signals,
        } => set(world, object, Setting::Defaults(signals)),
        R::EnvironmentPointer {} => Ok(world.environment_pointer()?),
    };

    Some(value)
}

fn pipe<W: Processes>(world: &mut W, ends: GuestAddr, flags: u32) -> Result<u64, W::Error> {
    let fds = world.pipe(flags)?;

    for (i, fd) in fds.into_iter().enumerate() {
        write_uint(ends.0 + 4 * i as u64, 4, fd as u64);
    }

    Ok(0)
}

fn add<W: Processes>(world: &mut W, object: GuestAddr, action: Action) -> Result<u64, W::Error> {
    match world.objects().actions.get_mut(&object.0) {
        Some(actions) => {
            actions.push(action);
            Ok(0)
        }
        None => Err(world.error(Errno::INVAL)),
    }
}

fn set<W: Processes>(world: &mut W, object: GuestAddr, setting: Setting) -> Result<u64, W::Error> {
    let Some(mut attributes) = world.objects().attributes.remove(&object.0) else {
        return Err(world.error(Errno::INVAL));
    };

    world.set(&mut attributes, setting);
    world.objects().attributes.insert(object.0, attributes);
    Ok(0)
}

/// `posix_spawn(pid, path, actions, attributes, argv, environment)`, and `posix_spawnp` with
/// `search`.
fn spawn<W: Processes>(
    world: &mut W,
    search: bool,
    process: GuestAddr,
    (program, arguments, environment): (Text, GuestAddr, GuestAddr),
    actions: GuestAddr,
    attributes: GuestAddr,
) -> Result<u64, W::Error> {
    // The objects are lent out while the world starts the program.
    let objects = std::mem::take(world.objects());
    let started = (|| {
        let actions = match actions.0 {
            0 => Some(&[][..]),
            at => objects.actions.get(&at).map(Vec::as_slice),
        };
        let wanted = objects.attributes.get(&attributes.0);
        let Some(actions) = actions.filter(|_| attributes.0 == 0 || wanted.is_some()) else {
            return Err(world.error(Errno::INVAL));
        };

        world.start(Launch {
            search,
            program: text(program),
            arguments: strings(arguments),
            environment: strings(environment),
            actions,
            attributes: wanted,
        })
    })();

    *world.objects() = objects;

    let id = started?;

    if process.0 != 0 {
        write_uint(process.0, 4, id as u64);
    }

    Ok(0)
}
