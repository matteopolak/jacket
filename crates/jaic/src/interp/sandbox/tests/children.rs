//! The real programs a trusted sandbox starts.

use super::{SandboxHost, call, cstring, host, read_u32};

/// Starts `program` with the spawn call `name`, `arguments` and `environment`, and returns what
/// the call returns with, for a child that started, the status `waitpid` reports.
fn run(
    h: &mut SandboxHost,
    name: &str,
    program: &str,
    arguments: &[&str],
    environment: &[&str],
) -> (u64, Option<u32>) {
    let program = cstring(program);
    let texts: Vec<_> = arguments
        .iter()
        .chain(environment)
        .map(|t| cstring(t))
        .collect();
    let (arguments, environment) = texts.split_at(arguments.len());
    let array = |texts: &[Vec<u8>]| -> Vec<u64> {
        texts.iter().map(|t| t.as_ptr() as u64).chain([0]).collect()
    };
    let (argv, envp) = (array(arguments), array(environment));
    let (mut pid, mut status, mut actions) = (0u32, 0u32, 0u64);

    call(
        h,
        "posix_spawn_file_actions_init",
        &[(&raw mut actions) as u64],
    );
    let spawned = call(
        h,
        name,
        &[
            (&raw mut pid) as u64,
            program.as_ptr() as u64,
            (&raw const actions) as u64,
            0,
            argv.as_ptr() as u64,
            envp.as_ptr() as u64,
        ],
    );

    if spawned != 0 {
        return (spawned, None);
    }

    let id = u64::from(read_u32((&raw const pid) as u64));

    assert_eq!(call(h, "waitpid", &[id, (&raw mut status) as u64, 0]), id);
    (0, Some(read_u32((&raw const status) as u64)))
}

fn trusted() -> SandboxHost {
    let mut h = host();

    h.run_processes = true;
    h
}

/// A child gets what the program passes on top of the environment it inherits, which the
/// program does not see (`environ` is null).
#[test]
fn the_environment_a_program_passes_reaches_the_child() {
    let (spawned, status) = run(
        &mut trusted(),
        "posix_spawn",
        "/bin/sh",
        &[
            "sh",
            "-c",
            "test \"$JACKET_CHILD\" = yes && test -n \"$PATH\"",
        ],
        &["JACKET_CHILD=yes"],
    );

    assert_eq!((spawned, status), (0, Some(0)));
}

/// `posix_spawn` takes a path; only `posix_spawnp` looks along `PATH`.
#[test]
fn posix_spawn_does_not_search_the_path() {
    let arguments = ["sh", "-c", "exit 0"];
    let mut h = trusted();

    assert_eq!(run(&mut h, "posix_spawn", "sh", &arguments, &[]), (2, None));
    assert_eq!(
        run(&mut h, "posix_spawnp", "sh", &arguments, &[]),
        (0, Some(0))
    );
}

/// `pipe2`'s `O_NONBLOCK` holds on both ends, so reading one with nothing in it returns at once.
#[test]
fn pipe2_keeps_the_nonblocking_flag() {
    const F_GETFL: u64 = 3;
    const O_NONBLOCK: u64 = 0x800;

    let mut h = trusted();
    let mut ends = [0i32; 2];

    assert_eq!(
        call(&mut h, "pipe2", &[(&raw mut ends) as u64, O_NONBLOCK]),
        0
    );

    for end in ends {
        assert_eq!(call(&mut h, "fcntl", &[end as u64, F_GETFL, 0]), O_NONBLOCK);
    }
}

/// A child gets the bytes of an argument, whether or not they are UTF-8.
#[test]
fn an_argument_that_is_not_utf8_reaches_the_child_unchanged() {
    let mut h = trusted();
    let program = cstring("/bin/sh");
    let script = cstring("test \"$1\" = \"$(printf '\\377')\"");
    let (shell, flag) = (cstring("sh"), cstring("-c"));
    let byte = [0xffu8, 0];
    let argv = [
        shell.as_ptr() as u64,
        flag.as_ptr() as u64,
        script.as_ptr() as u64,
        shell.as_ptr() as u64,
        byte.as_ptr() as u64,
        0,
    ];
    let envp = [0u64];
    let (mut pid, mut status, mut actions) = (0u32, 0u32, 0u64);

    call(
        &mut h,
        "posix_spawn_file_actions_init",
        &[(&raw mut actions) as u64],
    );
    let spawned = call(
        &mut h,
        "posix_spawn",
        &[
            (&raw mut pid) as u64,
            program.as_ptr() as u64,
            (&raw const actions) as u64,
            0,
            argv.as_ptr() as u64,
            envp.as_ptr() as u64,
        ],
    );

    assert_eq!(spawned, 0, "the child starts");
    let id = u64::from(read_u32((&raw const pid) as u64));

    assert_eq!(
        call(&mut h, "waitpid", &[id, (&raw mut status) as u64, 0]),
        id
    );
    assert_eq!(read_u32((&raw const status) as u64), 0);
}
