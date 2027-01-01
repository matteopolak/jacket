//! Real host filesystem backing for Windows compile-time calls on another OS.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::files::host_files::HostFiles;
#[cfg(unix)]
use super::foreign::SystemCall;
use super::sandbox::symbols::WinFn;
use super::windows::{WindowsBackend, WindowsCalls};

/// What answers one procedure of Windows on a machine that is not.
#[derive(Clone, Copy)]
pub(super) enum WindowsCall {
    /// A call about the process or the machine (`windows_system`).
    #[cfg(unix)]
    System(SystemCall),
    Win32(WinFn),
}

impl WindowsCall {
    pub(super) fn from_name(symbol: &str) -> Option<WindowsCall> {
        #[cfg(unix)]
        if let Some(call) = SystemCall::from_name(symbol) {
            return Some(WindowsCall::System(call));
        }

        // Refusing a process call would be a silent failure here: the compile reports it.
        WinFn::from_name(symbol)
            .filter(|fun| fun.answered_on_posix())
            .map(WindowsCall::Win32)
    }
}

#[derive(Default)]
pub(super) struct NativeWindows {
    calls: WindowsCalls,
    backend: NativeBackend,
}

impl NativeWindows {
    /// The code `GetLastError` answers next: a call answered elsewhere failed with it.
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    pub(super) fn set_last_error(&mut self, code: super::windows_types::WinError) {
        self.calls.last_error = code;
    }

    pub(super) fn foreign(
        &mut self,
        call: WindowsCall,
        args: &[u64],
        sig: &crate::ir::Sig,
    ) -> Option<u64> {
        match call {
            #[cfg(unix)]
            WindowsCall::System(call) => {
                let answer = super::windows_system::answer(call, args)?;

                if let Some(error) = answer.error {
                    self.calls.last_error = error;
                }

                Some(answer.value)
            }
            WindowsCall::Win32(fun) => self.calls.foreign(&mut self.backend, fun, args, sig),
        }
    }
}

#[derive(Default)]
struct NativeBackend {
    files: HostFiles,
    started: Option<Instant>,
}

impl WindowsBackend for NativeBackend {
    type Files = HostFiles;

    fn files(&mut self) -> &mut HostFiles {
        &mut self.files
    }

    fn variable(&mut self, name: &str) -> Option<String> {
        #[cfg(unix)]
        return super::windows_system::environment(name);
        // Windows compiles its own programs natively: this backend is not asked there.
        #[cfg(not(unix))]
        jacket_config::env::for_program(name)
    }

    fn utc_offset(&mut self, seconds: i64) -> i64 {
        local_zone::utc_offset(seconds)
    }

    fn random(&mut self, len: usize) -> Option<Vec<u8>> {
        super::sandbox::host_entropy(len)
    }

    fn write(&mut self, bytes: &[u8], stderr: bool) {
        super::Host::write(&mut super::NativeHost, bytes, stderr);
    }

    fn wall_ns(&mut self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64
    }

    fn monotonic_ns(&mut self) -> u64 {
        self.started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_nanos() as u64
    }
}

/// The machine's time zone, as its C library reads it.
#[cfg(unix)]
mod local_zone {
    // Foreign code: the host libc's calendar.
    #![allow(unsafe_code)]

    /// A 64-bit host's `struct tm`, with room to spare: nine `int`s, `tm_gmtoff` and `tm_zone`.
    #[repr(C)]
    struct Tm {
        fields: [i32; 9],
        gmtoff: i64,
        zone: [u64; 2],
    }

    unsafe extern "C" {
        #[link_name = "localtime_r"]
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }

    pub(super) fn utc_offset(seconds: i64) -> i64 {
        let mut out = Tm {
            fields: [0; 9],
            gmtoff: 0,
            zone: [0; 2],
        };
        // SAFETY: a 64-bit `time_t` and a `struct tm` no smaller than the C library's.
        let filled = unsafe { localtime_r(&raw const seconds, &raw mut out) };

        if filled.is_null() {
            0
        } else {
            out.gmtoff
        }
    }
}

// A Windows host runs Windows programs natively: this backend is not asked there.
#[cfg(not(unix))]
mod local_zone {
    pub(super) fn utc_offset(_: i64) -> i64 {
        0
    }
}
