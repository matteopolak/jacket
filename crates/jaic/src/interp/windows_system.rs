//! The process, lock and console calls a Windows program's compile-time code makes on another
//! host that need no handles: critical sections (the scheduler keeps their state,
//! `threads/win32.rs`), `Sleep`, the process id, the console's size and the C library's
//! `getenv`.
//! Starting a Windows process is not answered.
use std::collections::BTreeSet;
use std::io::IsTerminal;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use super::foreign::SystemCall;
use super::processors;
use super::sandbox::guest::{fill, read_uint, write_uint};
use super::windows_memory::VirtualMemory;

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

/// The zero-terminated bytes at `addr`, the terminator left out.
fn narrow(addr: u64) -> Vec<u8> {
    if addr == 0 {
        return Vec::new();
    }

    (0..u64::MAX)
        .map(|i| read_uint(addr + i, 1) as u8)
        .take_while(|&byte| byte != 0)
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

/// The address of `value` for as long as the compiler runs, as a C library keeps the strings
/// `getenv` returns. The same string is kept once.
fn kept<T: Ord>(strings: &Mutex<BTreeSet<&'static [T]>>, value: Vec<T>) -> u64 {
    let mut strings = strings.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some(&old) = strings.get(value.as_slice()) {
        return old.as_ptr() as u64;
    }

    let new: &'static [T] = value.leak();

    strings.insert(new);
    new.as_ptr() as u64
}

/// The compiler's environment, `None` for a variable it does not have.
pub(super) fn environment(name: &str) -> Option<String> {
    // `std::env` refuses these rather than saying the variable is missing.
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }

    jacket_config::env::for_program(name)
}

/// `getenv`, or `_wgetenv` when `utf16`: null for a missing variable.
fn variable(name: u64, utf16: bool) -> u64 {
    static NARROW: Mutex<BTreeSet<&'static [u8]>> = Mutex::new(BTreeSet::new());
    static WIDE: Mutex<BTreeSet<&'static [u16]>> = Mutex::new(BTreeSet::new());

    let name = if utf16 {
        String::from_utf16_lossy(&wide(name))
    } else {
        String::from_utf8_lossy(&narrow(name)).into_owned()
    };
    let Some(value) = environment(&name) else {
        return 0;
    };

    if utf16 {
        kept(&WIDE, value.encode_utf16().chain([0]).collect())
    } else {
        kept(&NARROW, value.bytes().chain([0]).collect())
    }
}

/// Answer `symbol`, or `None` when it is not one of these calls. Runs inside
/// `guest::with_memory`.
pub(super) fn answer(symbol: &str, args: &[u64]) -> Option<Answer> {
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    let arg = |i: usize| args.get(i).copied().unwrap_or(0);

    match SystemCall::from_name(symbol)? {
        SystemCall::InitCriticalSection => done(1),
        SystemCall::SystemInfo => {
            let processors = processors::count();

            VirtualMemory::system_info(arg(0));
            // `dwActiveProcessorMask` and `dwNumberOfProcessors`, of this process's group.
            write_uint(arg(0) + 24, 8, u64::MAX >> (64 - processors.min(64)));
            write_uint(arg(0) + 32, 4, processors.min(64));
            done(0)
        }
        // Only `RelationProcessorCore`.
        SystemCall::ProcessorCores if arg(0) as u32 == 0 => {
            if processors::core_records(arg(1), arg(2)) {
                done(1)
            } else {
                Some(Answer {
                    value: 0,
                    error: Some(ERROR_INSUFFICIENT_BUFFER),
                })
            }
        }
        SystemCall::ProcessorCores => None,
        SystemCall::Sleep => {
            std::thread::sleep(Duration::from_millis(arg(0) as u32 as u64));
            done(0)
        }
        // A crash in compile-time code is the compiler's to report.
        SystemCall::CrashAttach => done(0),
        SystemCall::ProcessId => done(u64::from(std::process::id())),
        SystemCall::ConsoleInfo => done(u64::from(console_info(arg(1)))),
        // Text attributes are not applied: the call succeeds only for a terminal.
        SystemCall::ConsoleAttribute => done(u64::from(std::io::stdout().is_terminal())),
        SystemCall::Variable => done(variable(arg(0), false)),
        SystemCall::WideVariable => done(variable(arg(0), true)),
    }
}
