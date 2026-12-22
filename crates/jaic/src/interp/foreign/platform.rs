//! What a foreign call does differently where the host can run native code and where it cannot
//! (the browser build): the same functions twice, so `foreign.rs` names no `cfg`.
//!
//! The native half takes the baton around a call, lets C call interpreted procedures back and
//! names a crash in C. The wasm half has no threads, no callbacks and no signals.
#[cfg(not(target_arch = "wasm32"))]
pub(super) use native_host::*;
#[cfg(target_arch = "wasm32")]
pub(super) use wasm_host::*;

use super::NativeScheduling;
use crate::interp::rets::Rets;
use crate::interp::{Interp, Res, native};
use crate::ir::{self, FuncId, Program};

#[cfg(not(target_arch = "wasm32"))]
mod native_host {
    use super::{FuncId, Interp, NativeScheduling, Program, Res, Rets, ir, native};
    pub(in crate::interp) use crate::interp::threads::win32_handles;
    use crate::interp::{crash, proc_addr};

    /// Names the foreign procedure a crash in C happened in, for as long as it is held.
    pub(in crate::interp) struct CallGuard {
        _report: Option<crash::ForeignCall>,
    }

    impl CallGuard {
        pub(in crate::interp) fn enter(
            symbol: Option<&str>,
            state: &crate::interp::frames::ExecState,
            program: &Program,
            addresses: crate::interp::addresses::AddressMap,
        ) -> Self {
            Self {
                _report: symbol
                    .map(|symbol| crash::ForeignCall::enter(symbol, state, program, addresses)),
            }
        }
    }

    /// A call to `abort` leaves no core dump the interpreter's own state would clutter.
    pub(in crate::interp) fn before_abort() {
        crash::skip_core_dump();
    }

    impl Interp {
        /// `native::call`, during which other threads may take the baton (unless scheduling is `Exclusive`) and C may call interpreted procedures back, on this thread or on others.
        pub(in crate::interp) fn call_unlocked(
            &mut self,
            addr: u64,
            argv: &[u64],
            sig: &ir::Sig,
            scheduling: NativeScheduling,
            plan: Option<&native::Plan>,
        ) -> Result<Rets, String> {
            // The program reads the error its last native call left, whatever the interpreter did
            // in between: on Windows its first `GetLastError` is looked up lazily, which resets it.
            let call = || {
                crate::interp::last_error::program::restore();
                let result = match plan {
                    Some(plan) => native::call_planned(addr, argv, sig, plan),
                    None => native::call(addr, argv, sig),
                };

                crate::interp::last_error::program::save();
                result
            };
            let Some(shared) = self
                .native
                .shared
                .clone()
                .filter(|_| scheduling != NativeScheduling::Exclusive)
            else {
                let result = call();

                crate::interp::last_error::program::restore();

                return result;
            };
            let me = shared.enter_native(
                std::ptr::from_mut::<Interp>(self) as usize,
                scheduling == NativeScheduling::Blocking,
            );
            let result = native::calling_out((shared.key(), me), call);

            shared.leave_native(me);
            crate::interp::last_error::program::restore();
            result
        }

        /// A C-callable thunk for `#c_call` procedure `id`.
        pub(in crate::interp) fn thunk(
            &mut self,
            program: &Program,
            id: FuncId,
            sig: &ir::Sig,
        ) -> Result<u64, String> {
            let gate: std::sync::Arc<dyn native::Gate> = self.shared();
            let (addr, refused) = native::callback_addr(
                &gate,
                std::ptr::from_ref::<Program>(program) as u64,
                id,
                sig,
                program
                    .func_names
                    .get(id.0 as usize)
                    .map_or("", String::as_str),
            )?;

            if let Some(why) = refused {
                self.native.refused.insert(id, why);
            }

            if self.thunk_funcs.insert(addr, id).is_none() {
                if sig.conv == ir::Conv::C {
                    self.native.unseen_thunks.push(addr);
                    self.native.thunk_list.push(id);
                } else {
                    self.native.jai_thunks = true;
                }
            }

            Ok(addr)
        }

        /// Why native code cannot call the procedure `value` of `id`, when it cannot.
        pub(in crate::interp) fn uncallable(
            &mut self,
            program: &Program,
            id: FuncId,
            value: u64,
        ) -> Option<String> {
            if let Some(why) = self.native.refused.get(&id) {
                return Some(why.clone());
            }

            // A value left tagged has no address: say why one cannot be made.
            proc_addr::proc_of(self.proc_width(), value)?;
            let sig = program.func_sig(id)?.clone();

            self.thunk(program, id, &sig).err()
        }

        /// A foreign call is about to run: C can reach every thunk made so far (as an argument, or
        /// through memory the program shares with it), so from now on a thread C started may call
        /// back, and the scheduler must not take all-threads-blocked for a deadlock at once.
        pub(in crate::interp) fn hand_thunks_to_c(
            &mut self,
            program: &Program,
            arguments: &[u64],
            reaches_jai: bool,
        ) -> Res<()> {
            // A retained procedure value is not itself an exposure to C. Require
            // readiness for callbacks actually passed at this native boundary.
            let mut passes_callback = false;

            for &address in arguments {
                if let Some(function) = self.func_of(address) {
                    self.require_callable(program, function)?;
                    passes_callback = true;
                }
            }

            // A callback can also call what the code calling C set up for it, such as a logger in the
            // context it pushes: the code on the stack has to be ready, with every procedure it takes.
            if passes_callback {
                self.require_running_callables(program)?;
            }

            // Exposure bookkeeping can be cleared after a C call, but unresolved
            // readiness must survive until source addition permits another probe.
            // Only a compile-time run that defers missing bodies inspects anything.
            if self.compile_time && self.defer_missing_bodies {
                for i in 0..self.native.thunk_list.len() {
                    let function = self.native.thunk_list[i];

                    self.inspect_callable(program, function)?;
                }
            }

            // Every procedure the program took the address of is in reach of code that knows
            // the Jai convention, without being an argument.
            let jai = self.native.jai_thunks
                && !self.native.jai_exposed
                && (reaches_jai || passes_callback);

            self.native.jai_exposed |= jai;

            if jai || !self.native.unseen_thunks.is_empty() {
                self.native.unseen_thunks.clear();
                self.shared().callbacks_possible();
            }

            Ok(())
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    use super::{FuncId, Interp, NativeScheduling, Program, Res, Rets, ir, native};

    pub(in crate::interp) fn win32_handles(_symbol: &str) -> bool {
        false
    }

    pub(in crate::interp) struct CallGuard;

    impl CallGuard {
        pub(in crate::interp) fn enter(
            _symbol: Option<&str>,
            _state: &crate::interp::frames::ExecState,
            _program: &Program,
            _addresses: crate::interp::addresses::AddressMap,
        ) -> Self {
            Self
        }
    }

    pub(in crate::interp) fn before_abort() {
    }

    impl Interp {
        /// No native code runs here to call a procedure value.
        pub(in crate::interp) fn uncallable(
            &mut self,
            _program: &Program,
            _id: FuncId,
            _value: u64,
        ) -> Option<String> {
            None
        }

        /// `native::call`; a build for the browser has one thread and no callbacks.
        pub(in crate::interp) fn call_unlocked(
            &mut self,
            addr: u64,
            argv: &[u64],
            sig: &ir::Sig,
            _scheduling: NativeScheduling,
            _plan: Option<&native::Plan>,
        ) -> Result<Rets, String> {
            native::call(addr, argv, sig)
        }

        /// Nothing can call back into the interpreter here, so there is nothing to hand over.
        pub(in crate::interp) fn hand_thunks_to_c(
            &mut self,
            _program: &Program,
            _arguments: &[u64],
            _reaches_jai: bool,
        ) -> Res<()> {
            Ok(())
        }

        pub(in crate::interp) fn thunk(
            &mut self,
            _program: &Program,
            _id: FuncId,
            _sig: &ir::Sig,
        ) -> Result<u64, String> {
            Err("C cannot call interpreted procedures here".into())
        }
    }
}
