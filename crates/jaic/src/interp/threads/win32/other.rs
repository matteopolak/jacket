//! The scheduler's Win32 emulation on a host that is not Windows (a program built for Windows
//! run by the interpreter, and the host-independent scheduler tests): no kernel objects, so a
//! thread's state and exit code are the scheduler's own.
use super::super::{GThread, Interp, Res};
use super::Object;
use crate::interp::windows_types::{Handle, WinError};

/// `GetExitCodeThread`'s code for a thread that is still running.
const STILL_ACTIVE: u32 = 259;

/// The scheduler wakes the waiters of a thread when its procedure returns, which is the whole
/// thread here: a wait has nothing to poll.
pub(super) const POLLS_THREAD_EXIT: bool = false;

/// A thread id for scheduler thread `scheduler_id`, which has no Windows OS thread.
pub(in crate::interp::threads) fn native_thread_id(scheduler_id: usize) -> u32 {
    scheduler_id as u32 + 1
}

/// Whether the thread has ended: its procedure has returned.
pub(super) fn thread_signaled(thread: &GThread) -> bool {
    thread.finished
}

/// No kernel event can be made.
pub(super) fn real_event_new(_manual: bool, _set: bool) -> u64 {
    0
}

// The events below are never kernel ones: `real_event_new` makes none.
pub(super) fn real_event_duplicate(_handle: u64) -> u64 {
    0
}

pub(super) fn real_event_call(_handle: u64, _set: bool) {
}

pub(super) fn real_event_close(_handle: u64) {
}

pub(super) fn real_event_signaled(_handle: u64) -> bool {
    false
}

impl Interp {
    /// What the program's `GetLastError` answers next (`windows_native`).
    pub(super) fn set_last_error(&mut self, code: WinError) {
        self.windows.set_last_error(code);
    }

    /// `SuspendThread` and `ResumeThread` on a handle the scheduler does not own: no OS thread
    /// can be another name for one of its threads, so the real procedure runs.
    #[expect(
        clippy::unused_self,
        reason = "the same method as the Windows host's, which asks the scheduler"
    )]
    pub(super) fn suspend_unowned(&self, _handle: u64) -> Option<Res<Vec<u64>>> {
        None
    }

    /// `GetExitCodeThread(handle, code out)` on a handle the scheduler owns.
    pub(super) fn thread_exit_code(&mut self, handle: u64, out: u64) -> Option<Res<Vec<u64>>> {
        let code = self.with_sched(|s| match s.objects.get(Handle(handle)) {
            Some(&Object::Thread(id)) if s.threads[id].finished => {
                Some(s.threads[id].result as u32)
            }
            Some(Object::Thread(_)) => Some(STILL_ACTIVE),
            _ => None,
        });
        let Some(code) = code else {
            self.set_last_error(WinError::INVALID_PARAMETER);
            return Some(Ok(vec![0]));
        };

        if out != 0
            && let Err(trap) = self.put(out, &code.to_le_bytes())
        {
            return Some(Err(trap));
        }

        Some(Ok(vec![1]))
    }

    /// `CloseHandle` on a thread handle: the scheduler's own, closed like its other objects.
    #[expect(
        clippy::unused_self,
        reason = "the same method as the Windows host's, which closes the kernel handle"
    )]
    pub(super) fn close_thread_handle(&mut self, _handle: u64) -> Option<Res<Vec<u64>>> {
        None
    }

    /// The handle a new thread is known by: one the scheduler issues.
    pub(super) fn thread_object(&mut self, id: usize) -> u64 {
        self.new_object(Object::Thread(id)).0
    }
}
