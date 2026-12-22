//! The state an interpreter keeps for threads and C callbacks, where the host has them (native
//! hosts) and where it has not (the browser build, whose stub holds nothing). `Interp` names one
//! field and calls these methods, so only this file tells the hosts apart.

#[cfg(not(target_arch = "wasm32"))]
pub(super) use native_host::NativeState;
#[cfg(target_arch = "wasm32")]
pub(super) use wasm_host::NativeState;

#[cfg(not(target_arch = "wasm32"))]
mod native_host {
    use std::sync::Arc;

    use crate::interp::{ValueStack, native, threads};
    use crate::ir::FuncId;

    /// Threads of the running program and the gate C callbacks enter through.
    #[derive(Default)]
    pub(in crate::interp) struct NativeState {
        /// Made by the first thread, lock or thunk (`threads::Shared`).
        pub(in crate::interp) shared: Option<Arc<threads::Shared>>,
        /// Basic blocks run since the last preemption check (`threads::preempt`).
        pub(in crate::interp) ticks: u64,
        /// The procedures that have a thunk, in the order the thunks were made.
        pub(in crate::interp) thunk_list: Vec<FuncId>,
        /// Thunks made since the last foreign call, which C has not been able to see yet. One
        /// that starts a Jai thread leaves the list, since the scheduler runs it; the next
        /// foreign call hands the rest to C (`hand_thunks_to_c`).
        pub(in crate::interp) unseen_thunks: Vec<u64>,
        /// Whether a Jai-convention procedure has a thunk, and whether native code that knows
        /// the convention has run since (`hand_thunks_to_c`). These are not in `thunk_list`.
        pub(in crate::interp) jai_thunks: bool,
        pub(in crate::interp) jai_exposed: bool,
        /// Why native code cannot call the procedures it cannot.
        pub(in crate::interp) refused: crate::interp::HashMap<FuncId, String>,
        /// Value stacks for procedures C calls back, reused.
        pub(in crate::interp) callback_stacks: Vec<ValueStack>,
    }

    impl NativeState {
        pub(in crate::interp) fn forget_callback_stacks(&mut self) {
            self.callback_stacks = Vec::new();
        }

        /// The process exits next: stop the Jai threads without joining them.
        pub(in crate::interp) fn stop_threads(&self) {
            if let Some(shared) = &self.shared {
                shared.stop();
            }
        }

        /// Stop and join the Jai threads, and make the thunks C may still hold fail with a
        /// message instead of running a dead interpreter. Doing it again does nothing more.
        pub(in crate::interp) fn close_threads(&mut self) {
            if let Some(shared) = self.shared.take() {
                #[cfg(windows)]
                threads::release_own_windows();
                shared.close();
                let gate: Arc<dyn native::Gate> = shared;

                native::release_callbacks(&gate);
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    /// Nothing: the browser build has no native threads and no C to call back.
    #[derive(Default)]
    pub(in crate::interp) struct NativeState;

    impl NativeState {
        pub(in crate::interp) fn threads_idle(&self) -> bool {
            true
        }

        pub(in crate::interp) fn forget_callback_stacks(&mut self) {
        }

        pub(in crate::interp) fn stop_threads(&self) {
        }

        pub(in crate::interp) fn close_threads(&mut self) {
        }
    }
}
