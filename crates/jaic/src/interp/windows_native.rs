//! Real host filesystem backing for Windows compile-time calls on another OS.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::files::host_files::HostFiles;
use super::sandbox::symbols::WinFn;
use super::windows::{WindowsBackend, WindowsCalls};

#[derive(Default)]
pub(super) struct NativeWindows {
    calls: WindowsCalls,
    backend: NativeBackend,
}

impl NativeWindows {
    /// The code `GetLastError` answers next: a call answered elsewhere failed with it.
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    pub(super) fn set_last_error(&mut self, code: u32) {
        self.calls.last_error = u64::from(code);
    }

    pub(super) fn foreign(
        &mut self,
        symbol: &str,
        args: &[u64],
        sig: &crate::ir::Sig,
    ) -> Option<u64> {
        #[cfg(unix)]
        if let Some(answer) = super::windows_system::answer(symbol, args) {
            if let Some(error) = answer.error {
                self.calls.last_error = u64::from(error);
            }

            return Some(answer.value);
        }

        // Refusing a process call would be a silent failure here: the compile reports it.
        let fun = WinFn::from_name(symbol).filter(|fun| fun.answered_on_posix())?;

        self.calls.foreign(&mut self.backend, fun, args, sig)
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
