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
