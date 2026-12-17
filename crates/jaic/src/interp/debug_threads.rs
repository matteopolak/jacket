//! The threads of a compile-time program, as a debugger lists them.
//!
//! Only the thread holding the baton has its call state in `Interp`. The others are listed from
//! what they left behind: the inline scheduler's records, a fiber's saved state, and for the
//! native scheduler the stack a thread publishes when it gives the baton up (`debug_park_thread`).
//! A stopped session is all-stop, since the baton is what lets code run at all.

use super::debug::push_frames;
use super::{Call, Interp};
use crate::debugger::{FrameInfo, ThreadInfo};
use crate::ir::Program;

/// Thread ids of fibers start here; scheduler threads are their slot plus one.
const FIBER_BASE: i64 = 1 << 20;

type OptLoc = Option<super::debug::Loc>;

impl Interp {
    /// The slot of the native scheduler's running thread; there is no such scheduler on wasm.
    fn native_slot(&self) -> Option<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.native_current_slot();

        #[cfg(target_arch = "wasm32")]
        None
    }

    /// The id of the thread that holds the baton.
    pub(super) fn debug_thread_id(&self) -> i64 {
        if let Some(slot) = self.inline_current_slot() {
            return slot as i64 + 1;
        }

        self.native_slot().map_or(1, |slot| slot as i64 + 1)
    }

    /// The running thread is about to leave interpreted code (a native call, a wait): publish
    /// its stack, and return its slot to unpark it by. `None` when nobody is debugging or no
    /// other thread exists to look at it.
    pub(super) fn debug_park_current(&mut self) -> Option<usize> {
        self.debug.as_ref()?;

        let slot = self.native_slot()?;

        self.debug_park_thread(slot);

        Some(slot)
    }

    /// A native thread is giving the baton up: its stack stays on show.
    pub(super) fn debug_park_thread(&mut self, slot: usize) {
        let (calls, loc) = (self.calls.clone(), self.loc);

        if let Some(state) = self.debug.as_mut() {
            state.parked_threads.insert(slot, (calls, loc));
        }
    }

    /// It has the baton again.
    pub(super) fn debug_unpark_thread(&mut self, slot: usize) {
        if let Some(state) = self.debug.as_mut() {
            state.parked_threads.remove(&slot);
        }
    }

    /// The threads other than the running one, with their stacks, innermost frame first.
    fn debug_other_threads(&self) -> Vec<(i64, String, Vec<Call>, OptLoc)> {
        let mut others = Vec::new();

        if let Some(state) = self.debug.as_ref() {
            for (&slot, (calls, loc)) in &state.parked_threads {
                others.push((slot as i64 + 1, String::new(), calls.clone(), *loc));
            }
        }

        for (slot, calls, loc) in self.inline_thread_stacks() {
            others.push((slot as i64 + 1, String::new(), calls, loc));
        }

        #[cfg(all(
            any(unix, windows),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        for (n, (calls, loc)) in self.fiber_stacks().into_iter().enumerate() {
            others.push((FIBER_BASE + n as i64, "fiber".to_string(), calls, loc));
        }

        others
    }

    pub(super) fn debug_threads(&self, program: &Program) -> Vec<ThreadInfo> {
        let name_of = |calls: &[Call], what: &str| -> String {
            // Where the thread is: its innermost procedure with debug information.
            let entry = calls
                .iter()
                .rev()
                .find_map(|&(func, _)| {
                    program
                        .funcs
                        .get(func.0 as usize)
                        .and_then(Option::as_ref)
                        .is_some_and(|f| f.debug.is_some())
                        .then(|| program.func_names.get(func.0 as usize).cloned())
                        .flatten()
                })
                .unwrap_or_default();

            if what.is_empty() {
                entry
            } else {
                format!("{what} ({entry})")
            }
        };
        let current = self.debug_thread_id();
        let mut threads = vec![ThreadInfo {
            id: current,
            name: self.thread_label(current, &name_of(&self.calls, "")),
        }];

        for (id, what, calls, _) in self.debug_other_threads() {
            threads.push(ThreadInfo {
                id,
                name: self.thread_label(id, &name_of(&calls, &what)),
            });
        }

        threads.sort_by_key(|t| t.id);
        threads
    }

    fn thread_label(&self, id: i64, entry: &str) -> String {
        if id >= FIBER_BASE {
            return entry.to_string();
        }

        match (id, entry.is_empty()) {
            (1, _) => "compiler".to_string(),
            (_, true) => format!("thread {id}"),
            _ => format!("thread {id} ({entry})"),
        }
    }

    /// The frames of `thread`, or of the one that stopped.
    pub(super) fn debug_stack_of(&self, program: &Program, thread: Option<i64>) -> Vec<FrameInfo> {
        let Some(thread) = thread.filter(|&t| t != self.debug_thread_id()) else {
            return self.debug_frames(program);
        };
        let mut frames = Vec::new();

        if let Some((_, _, calls, loc)) = self
            .debug_other_threads()
            .into_iter()
            .find(|(id, ..)| *id == thread)
        {
            push_frames(program, &calls, loc, false, &mut frames);
        }

        frames
    }
}
