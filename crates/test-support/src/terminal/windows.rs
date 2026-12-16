//! Terminals from the console's pseudo-console (`ConPTY`): the program runs attached to one, and
//! what it writes comes back as the terminal sequences a screen would be drawn from.
#![allow(unsafe_code)]
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::ReadFile;
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
    GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::{Run, Size};

/// `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`.
const PSEUDOCONSOLE: usize = 0x0002_0016;

/// `CREATE_UNICODE_ENVIRONMENT`.
const UNICODE_ENVIRONMENT: u32 = 0x400;

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().collect()
}

/// `argument` quoted for a command line, as the C runtime reads it back.
fn quote(argument: &OsStr, line: &mut Vec<u16>) {
    let text = wide(argument);

    if !text.is_empty()
        && !text
            .iter()
            .any(|&c| c == u16::from(b' ') || c == u16::from(b'\t') || c == u16::from(b'"'))
    {
        line.extend(text);
        return;
    }

    line.push(u16::from(b'"'));
    let mut backslashes = 0;

    for c in text {
        if c == u16::from(b'\\') {
            backslashes += 1;
            continue;
        }

        if c == u16::from(b'"') {
            line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2 + 1));
        } else {
            line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
        }

        backslashes = 0;
        line.push(c);
    }

    line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2));
    line.push(u16::from(b'"'));
}

/// The environment block `command` starts with: ours, changed as the command says.
#[allow(
    clippy::disallowed_methods,
    reason = "the program gets this process's whole environment, as a spawned command does"
)]
fn environment(command: &Command) -> Vec<u16> {
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();

    for (key, value) in command.get_envs() {
        vars.retain(|(have, _)| !have.eq_ignore_ascii_case(key));

        if let Some(value) = value {
            vars.push((key.to_owned(), value.to_owned()));
        }
    }

    vars.sort_by_key(|(key, _)| key.to_ascii_uppercase());
    let mut block = Vec::new();

    for (key, value) in vars {
        block.extend(wide(&key));
        block.push(u16::from(b'='));
        block.extend(wide(&value));
        block.push(0);
    }

    block.push(0);
    block
}

/// Runs `command` attached to a new pseudo-console of `size`. After the delay, if given, the
/// console is resized, as a window drag does.
///
/// # Panics
/// When the console cannot be made or the program cannot start.
#[must_use]
pub fn run_on_terminal(command: &mut Command, size: Size, resize: Option<(Duration, Size)>) -> Run {
    run_with_stdout(command, size, resize, None)
}

/// [`run_on_terminal`]; the program's standard output cannot go anywhere else on Windows (`None`
/// only).
///
/// # Panics
/// When the console cannot be made or the program cannot start, or `stdout` is given.
#[must_use]
pub fn run_with_stdout(
    command: &mut Command,
    size: Size,
    resize: Option<(Duration, Size)>,
    stdout: Option<Stdio>,
) -> Run {
    assert!(stdout.is_none(), "a pseudo-console has one output");
    let coord = |size: Size| COORD {
        X: size.cols as i16,
        Y: size.rows as i16,
    };
    let none: HANDLE = std::ptr::null_mut();
    let (mut input_read, mut input_write, mut output_read, mut output_write) =
        (none, none, none, none);
    let mut console: HPCON = 0;

    // SAFETY: valid out pointers; the console owns its pipe ends after it is made.
    unsafe {
        assert!(
            CreatePipe(
                &raw mut input_read,
                &raw mut input_write,
                std::ptr::null(),
                0
            ) != 0
        );
        assert!(
            CreatePipe(
                &raw mut output_read,
                &raw mut output_write,
                std::ptr::null(),
                0
            ) != 0
        );
        assert_eq!(
            CreatePseudoConsole(coord(size), input_read, output_write, 0, &raw mut console),
            0
        );
        CloseHandle(input_read);
        CloseHandle(output_write);
    }

    let mut line = Vec::new();

    quote(command.get_program(), &mut line);

    for argument in command.get_args() {
        line.push(u16::from(b' '));
        quote(argument, &mut line);
    }

    line.push(0);
    let environment = environment(command);
    let directory = command.get_current_dir().map(|dir| {
        wide(dir.as_os_str())
            .into_iter()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    });
    let mut attribute_size = 0;
    // SAFETY: both are plain structures that are valid all-zero.
    let mut info: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let mut list_memory;

    // SAFETY: the attribute list is sized by the first call and lives past the process's start.
    unsafe {
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &raw mut attribute_size);
        list_memory = vec![0u8; attribute_size];
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = list_memory.as_mut_ptr().cast();

        assert!(InitializeProcThreadAttributeList(list, 1, 0, &raw mut attribute_size) != 0);
        assert!(
            UpdateProcThreadAttribute(
                list,
                0,
                PSEUDOCONSOLE,
                console as *const _,
                size_of::<HPCON>(),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) != 0
        );
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // No handles of ours: the program's standard handles are the console's, not the ones this
        // process was given.
        info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        info.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        info.lpAttributeList = list;
        let started = CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | UNICODE_ENVIRONMENT,
            environment.as_ptr().cast(),
            directory.as_ref().map_or(std::ptr::null(), Vec::as_ptr),
            &raw const info.StartupInfo,
            &raw mut process,
        );

        assert!(
            started != 0,
            "the program starts: {}",
            std::io::Error::last_os_error()
        );
        DeleteProcThreadAttributeList(list);
    }

    if let Some((after, size)) = resize {
        let console = console as usize;

        std::thread::spawn(move || {
            std::thread::sleep(after);
            // SAFETY: the console is open until the run ends, which this outlives only briefly.
            unsafe {
                ResizePseudoConsole(console as HPCON, coord(size));
            }
        });
    }

    let reader = output_read as usize;
    let output = std::thread::spawn(move || {
        let mut output = Vec::new();
        let mut buffer = [0u8; 8192];

        loop {
            let mut read = 0;

            // SAFETY: the buffer is valid for its length.
            let ok = unsafe {
                ReadFile(
                    reader as HANDLE,
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    &raw mut read,
                    std::ptr::null_mut(),
                )
            };

            if ok == 0 || read == 0 {
                return output;
            }

            output.extend_from_slice(&buffer[..read as usize]);
        }
    });
    let mut code = 0;

    // SAFETY: the process handle is open.
    unsafe {
        assert_eq!(
            WaitForSingleObject(process.hProcess, INFINITE),
            WAIT_OBJECT_0
        );
        GetExitCodeProcess(process.hProcess, &raw mut code);
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
        // Closing the console ends the output, after it has been written out.
        ClosePseudoConsole(console);
        CloseHandle(input_write);
    }
    let output = output.join().unwrap();

    // SAFETY: the reader is done with it.
    unsafe {
        CloseHandle(output_read);
    }

    Run {
        status: ExitStatus::from_raw(code),
        output,
    }
}
