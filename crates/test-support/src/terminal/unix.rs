//! Terminals from pseudo-terminal pairs.
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::time::Duration;

use rustix::fs::{Mode, OFlags};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Winsize, tcsetwinsize};

use super::{Run, Size};

fn winsize(size: Size) -> Winsize {
    Winsize {
        ws_row: size.rows,
        ws_col: size.cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

/// Runs `command` with its standard input, output and error on a new terminal of `size`. After
/// the delay, if given, the terminal is resized, as a window drag does.
///
/// # Panics
/// When the terminal cannot be made or the program cannot start.
#[must_use]
pub fn run_on_terminal(command: &mut Command, size: Size, resize: Option<(Duration, Size)>) -> Run {
    run_with_stdout(command, size, resize, None)
}

/// [`run_on_terminal`] with the program's standard output somewhere else (`Some`): a file or a
/// pipe, as when a build's output is redirected while its errors still go to the terminal.
///
/// # Panics
/// When the terminal cannot be made or the program cannot start.
#[must_use]
pub fn run_with_stdout(
    command: &mut Command,
    size: Size,
    resize: Option<(Duration, Size)>,
    stdout: Option<Stdio>,
) -> Run {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a pseudo-terminal");

    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = rustix::fs::open(
        name.as_c_str(),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();

    tcsetwinsize(&slave, winsize(size)).unwrap();
    let copy = |fd: &OwnedFd| Stdio::from(fd.try_clone().unwrap());

    command
        .stdin(copy(&slave))
        .stdout(stdout.unwrap_or_else(|| copy(&slave)))
        .stderr(copy(&slave));
    let mut child = command.spawn().expect("the program starts");

    // The program's side is the only one left open (the command held copies too): the master
    // reads until the program and its children close it.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    drop(slave);

    if let Some((after, size)) = resize {
        let master = master.try_clone().unwrap();

        std::thread::spawn(move || {
            std::thread::sleep(after);
            let _ = tcsetwinsize(&master, winsize(size));
        });
    }

    let mut output = Vec::new();
    let mut buffer = [0u8; 8192];

    while let Ok(n) = rustix::io::read(&master, &mut buffer) {
        if n == 0 {
            break;
        }

        output.extend_from_slice(&buffer[..n]);
    }

    Run {
        status: child.wait().unwrap(),
        output,
    }
}
