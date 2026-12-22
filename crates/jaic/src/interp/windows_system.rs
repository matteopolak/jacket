//! The process, lock and console calls a Windows program's compile-time code makes on another
//! host that need no handles: critical sections (the scheduler keeps their state,
//! `threads/win32.rs`), `Sleep`, the process id, the console's size and long path names.
//! Starting a Windows process is not answered.
use std::io::IsTerminal;
use std::time::Duration;

use super::sandbox::guest::{fill, read_uint, write_uint};

/// `ERROR_FILE_NOT_FOUND`.
const NOT_FOUND: u32 = 2;

/// A call's result, and the last error it leaves when it fails.
pub(super) struct Answer {
    pub value: u64,
    pub error: Option<u32>,
}

fn done(value: u64) -> Option<Answer> {
    Some(Answer {
        value,
        error: None,
    })
}

/// The UTF-16 string at `addr`, its terminator left out.
fn wide(addr: u64) -> Vec<u16> {
    if addr == 0 {
        return Vec::new();
    }

    (0..u64::MAX)
        .map(|i| read_uint(addr + i * 2, 2) as u16)
        .take_while(|&unit| unit != 0)
        .collect()
}

/// Fill a `CONSOLE_SCREEN_BUFFER_INFO` of the terminal the compiler writes to. `false` when
/// its output is not one, as for a redirected Windows handle.
fn console_info(out: u64) -> bool {
    if !std::io::stdout().is_terminal() {
        return false;
    }

    let Ok(size) = rustix::termios::tcgetwinsize(std::io::stdout()) else {
        return false;
    };
    let (columns, rows) = (u64::from(size.ws_col), u64::from(size.ws_row));

    // `dwSize`, `dwCursorPosition`, `wAttributes` (grey on black), `srWindow` and
    // `dwMaximumWindowSize`.
    fill(out, 0, 22);
    write_uint(out, 2, columns);
    write_uint(out + 2, 2, rows);
    write_uint(out + 8, 2, 7);
    write_uint(out + 14, 2, columns.saturating_sub(1));
    write_uint(out + 16, 2, rows.saturating_sub(1));
    write_uint(out + 18, 2, columns);
    write_uint(out + 20, 2, rows);
    true
}

/// `GetLongPathNameW`: no host here has short names, so an existing path is its own long one.
fn long_path(path: u64, out: u64, capacity: u64) -> Option<Answer> {
    let mut units = wide(path);
    let text = String::from_utf16_lossy(&units).replace('\\', "/");

    if std::fs::metadata(text).is_err() {
        return Some(Answer {
            value: 0,
            error: Some(NOT_FOUND),
        });
    }

    units.push(0);

    if out == 0 || capacity < units.len() as u64 {
        return done(units.len() as u64);
    }

    for (i, &unit) in units.iter().enumerate() {
        write_uint(out + i as u64 * 2, 2, u64::from(unit));
    }

    done(units.len() as u64 - 1)
}

/// Answer `symbol`, or `None` when it is not one of these calls. Runs inside
/// `guest::with_memory`.
pub(super) fn answer(symbol: &str, args: &[u64]) -> Option<Answer> {
    let arg = |i: usize| args.get(i).copied().unwrap_or(0);

    match symbol {
        "InitializeCriticalSection"
        | "InitializeCriticalSectionAndSpinCount"
        | "InitializeCriticalSectionEx"
        | "InitializeSRWLock"
        | "DeleteCriticalSection"
        | "SetThreadStackGuarantee" => done(1),
        "Sleep" => {
            std::thread::sleep(Duration::from_millis(arg(0) as u32 as u64));
            done(0)
        }
        // A crash in compile-time code is the compiler's to report.
        "platform_io_windows_crash_attach_thread" => done(0),
        "GetCurrentProcessId" => done(u64::from(std::process::id())),
        "GetConsoleScreenBufferInfo" => done(u64::from(console_info(arg(1)))),
        // Text attributes are not applied: the call succeeds only for a terminal.
        "SetConsoleTextAttribute" => done(u64::from(std::io::stdout().is_terminal())),
        "GetLongPathNameW" => long_path(arg(0), arg(1), arg(2) as u32 as u64),
        _ => None,
    }
}
