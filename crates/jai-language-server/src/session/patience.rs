//! Work that gives way to input, and only so often.
use std::cell::Cell;

/// Times input stops a piece of work before it runs to its end regardless.
const STOPS: u8 = 2;

/// How often one kind of background work was stopped since it last finished or a document
/// changed. Work that always gives way never ends under a client that asks more often than it
/// takes: its diagnostics are never published, and what waits behind it never runs.
#[derive(Default)]
pub(crate) struct Patience(Cell<u8>);

impl Patience {
    /// Runs `work`, stoppable by input (see `jaic::interrupt`) unless it was stopped too
    /// often. The second value says it was stopped: what it made is incomplete.
    pub(crate) fn run<T>(&self, work: impl FnOnce() -> T) -> (T, bool) {
        let stoppable = self.0.get() < STOPS;

        if stoppable {
            jaic::interrupt::arm();
        }

        let out = work();
        let stopped = stoppable && jaic::interrupt::disarm();

        self.0.set(if stopped {
            self.0.get() + 1
        } else {
            0
        });
        (out, stopped)
    }

    pub(crate) fn reset(&self) {
        self.0.set(0);
    }
}

/// The background work that is started again from nothing when it is stopped.
#[derive(Default)]
pub(crate) struct Patiences {
    pub(crate) publication: Patience,
    pub(crate) live_lints: Patience,
    pub(crate) indexing: Patience,
    pub(crate) closed_lints: Patience,
}

impl Patiences {
    pub(crate) fn reset(&self) {
        self.publication.reset();
        self.live_lints.reset();
        self.indexing.reset();
        self.closed_lints.reset();
    }
}
