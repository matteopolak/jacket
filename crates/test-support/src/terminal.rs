//! Runs a program on a pseudo-terminal and shows what its screen ends up as, for tests of output
//! that depends on a terminal (the build status line, colours, window size).
//!
//! ```no_run
//! use std::process::Command;
//!
//! use test_support::terminal::{Size, run_on_terminal, screen};
//!
//! let mut echo = Command::new("echo");
//! echo.arg("hi");
//! let run = run_on_terminal(&mut echo, Size::new(24, 80), None);
//! assert_eq!(screen(&run.output), ["hi"]);
//! ```
use std::os::fd::OwnedFd;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use rustix::fs::{Mode, OFlags};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Winsize, tcsetwinsize};

/// A terminal's size in character cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Size {
    #[must_use]
    pub fn new(rows: u16, cols: u16) -> Size {
        Size {
            rows,
            cols,
        }
    }

    fn winsize(self) -> Winsize {
        Winsize {
            ws_row: self.rows,
            ws_col: self.cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        }
    }
}

/// What a program wrote to its terminal.
#[derive(Debug)]
pub struct Run {
    pub status: ExitStatus,
    /// Every byte the terminal received, control codes included. Its own processing of
    /// newlines is done, as a screen would show them.
    pub output: Vec<u8>,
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

    tcsetwinsize(&slave, size.winsize()).unwrap();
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
            let _ = tcsetwinsize(&master, size.winsize());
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

/// The lines a terminal shows after `bytes`, without colours: a carriage return goes back to the
/// start of the line, `ESC [ n A` up, `ESC [ K` clears to the end of the line and `ESC [ J` to
/// the end of the screen. Trailing blank lines are dropped.
#[must_use]
pub fn screen(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut rows: Vec<Vec<char>> = vec![Vec::new()];
    let (mut row, mut col) = (0usize, 0usize);
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\r' => col = 0,
            '\n' => {
                row += 1;

                if row == rows.len() {
                    rows.push(Vec::new());
                }
            }
            '\x1b' if chars.peek() == Some(&'[') => {
                chars.next();
                let mut params = String::new();

                while let Some(&p) = chars.peek() {
                    if p.is_ascii_digit() || p == ';' || p == '?' {
                        params.push(p);
                        chars.next();
                    } else {
                        break;
                    }
                }

                let n: usize = params.parse().unwrap_or(1);

                match chars.next() {
                    Some('A') => row = row.saturating_sub(n),
                    Some('K') => rows[row].truncate(col),
                    Some('J') => {
                        rows[row].truncate(col);
                        rows.truncate(row + 1);
                    }
                    _ => {}
                }
            }
            c => {
                if rows[row].len() <= col {
                    rows[row].resize(col + 1, ' ');
                }

                rows[row][col] = c;
                col += 1;
            }
        }
    }

    let mut lines: Vec<String> = rows
        .into_iter()
        .map(|cells| cells.into_iter().collect::<String>().trim_end().to_string())
        .collect();

    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::screen;

    #[test]
    fn a_screen_follows_returns_erasing_and_moving_up() {
        assert_eq!(screen(b"one\r\n\x1b[1mtwo\x1b[0m\r\n"), ["one", "two"]);
        assert_eq!(screen(b"spinner\x1b[K\rline\x1b[K\r\n"), ["line"]);
        assert_eq!(screen(b"a\r\nb\r\n\x1b[2A\x1b[Jc\r\n"), ["c"]);
        assert_eq!(screen(b"abc\rx"), ["xbc"]);
    }
}
