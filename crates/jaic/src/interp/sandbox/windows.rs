//! In-memory backing for the shared Windows call layer.
use super::symbols::WinFn;
use super::{Host, SandboxHost};
use crate::interp::files::virtual_files::VirtualFiles;
use crate::interp::windows::WindowsBackend;
use crate::interp::windows_types::WinError;

impl SandboxHost {
    pub(super) fn windows_foreign(
        &mut self,
        fun: WinFn,
        args: &[u64],
        sig: &crate::ir::Sig,
    ) -> Option<u64> {
        if let Some(result) = self.win_process_call(fun, args) {
            return Some(result);
        }

        // Starting a program is refused and counted (the pipes the library makes first are
        // the first thing asked): the editor says the value needs the build.
        match fun {
            WinFn::CreateNamedPipeW => {
                self.effects.process += 1;
                self.windows.last_error = WinError::ACCESS_DENIED;

                return Some(u64::MAX);
            }
            // The library numbers its pipes by it.
            WinFn::GetCurrentProcessId => return Some(1),
            WinFn::CreateProcessW | WinFn::CreateProcessA => {
                self.effects.process += 1;
                self.windows.last_error = WinError::ACCESS_DENIED;

                return Some(0);
            }
            _ => {}
        }

        let mut calls = std::mem::take(&mut self.windows);
        let result = calls.foreign(self, fun, args, sig);

        self.windows = calls;
        result
    }
}

impl WindowsBackend for SandboxHost {
    type Files = VirtualFiles;

    fn files(&mut self) -> &mut VirtualFiles {
        &mut self.files
    }

    fn variable(&mut self, name: &str) -> Option<String> {
        self.environment_value(name)
    }

    // The sandbox's local time is UTC.
    fn utc_offset(&mut self, _: i64) -> i64 {
        0
    }

    fn random(&mut self, len: usize) -> Option<Vec<u8>> {
        super::host_entropy(len)
    }

    fn write(&mut self, bytes: &[u8], stderr: bool) {
        Host::write(self, bytes, stderr);
    }

    fn wall_ns(&mut self) -> u64 {
        self.clock_reading(false)
    }

    fn monotonic_ns(&mut self) -> u64 {
        self.clock_reading(true)
    }
}
