//! A macOS or Linux host answering compile-time code of another POSIX OS (`interp/posix`).
use crate::interp::foreign::reach::other_posix_library;
use crate::interp::rets::Rets;
use crate::interp::sandbox;
use crate::interp::{Interp, Res, last_error, posix};
use crate::ir::{ForeignId, Program};

#[derive(Default)]
pub(in crate::interp) struct HostState {
    pub(in crate::interp) posix: posix::native::NativePosix,
}

impl Interp {
    /// The storage of a variable the host's C library lacks.
    pub(in crate::interp::foreign) fn library_data(&mut self, symbol: &str) -> Option<u64> {
        let window = self.window.clone();

        self.foreign_host.posix.data(window.as_ref(), symbol)
    }

    /// Answer compile-time code's call of `id`, a procedure of its target's C library that
    /// `posix::native` answers, or refuse it when it has no answer for these arguments.
    #[cold]
    pub(in crate::interp::foreign) fn answer_library_call(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
    ) -> Res<Rets> {
        let symbol = program.foreigns[id.0 as usize].symbol.as_str();
        let answer = match (
            other_posix_library(program),
            posix::native::PosixFn::from_name(symbol),
        ) {
            (Some(libraries), Some(posix::native::PosixFn::Sync(fun))) => {
                self.posix_sync(libraries, fun, args)?
            }
            (Some(libraries), Some(fun)) => {
                let window = self.window.clone();

                sandbox::guest::with_memory(self.memory, self.addresses, self.layout, || {
                    self.foreign_host
                        .posix
                        .foreign(libraries, window.as_ref(), fun, args)
                })
            }
            _ => None,
        };

        match answer {
            Some(value) => Ok(Rets::from(vec![value])),
            None => self
                .foreign_c_library_trap(program, id)
                .map(|_| Rets::from(vec![])),
        }
    }

    /// The next native call starts with the program's `errno`, in the host's numbers.
    pub(in crate::interp::foreign) fn hand_errno_to_host(&mut self, program: &Program) {
        let Some(libraries) = other_posix_library(program) else {
            return;
        };
        let window = self.window.clone();
        let code = sandbox::guest::with_memory(self.memory, self.addresses, self.layout, || {
            self.foreign_host
                .posix
                .host_errno(libraries, window.as_ref())
        });

        last_error::program::translate_next(code);
    }

    /// The native call is over: the program reads the `errno` it left as its own.
    pub(in crate::interp::foreign) fn take_errno_from_host(&mut self, program: &Program) {
        let Some(libraries) = other_posix_library(program) else {
            return;
        };

        if let Some(code) = last_error::program::take_translated() {
            sandbox::guest::with_memory(self.memory, self.addresses, self.layout, || {
                self.foreign_host.posix.set_from_host_errno(libraries, code);
            });
        }
    }
}
