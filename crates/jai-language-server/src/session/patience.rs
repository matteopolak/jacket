//! Work that gives way to input, and only so often.
use std::cell::Cell;

/// Times input stops a piece of work before only an edit stops it.
const STOPS: u8 = 2;

/// How often one kind of background work was stopped since it last finished or a document
/// changed. Work that always gives way never ends under a client that asks more often than it
/// takes: its diagnostics are never published, and what waits behind it never runs.
#[derive(Default)]
pub(crate) struct Patience(Cell<u8>);

impl Patience {
    /// Runs `work`, stoppable by input (see `jaic::interrupt`); once stopped too often, by
    /// an edit alone, which makes its result old anyway. The second value says it was
    /// stopped: what it made is incomplete.
    pub(crate) fn run<T>(&self, work: impl FnOnce() -> T) -> (T, bool) {
        let patient = self.0.get() >= STOPS;
        let was = jaic::interrupt::only_edits_stop(false);

        jaic::interrupt::only_edits_stop(patient || was);
        jaic::interrupt::arm();

        let out = work();
        let stopped = jaic::interrupt::disarm();

        jaic::interrupt::only_edits_stop(was);
        self.0.set(if stopped {
            self.0.get().saturating_add(1)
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn work_stopped_too_often_still_stops_for_an_edit() {
        jaic::interrupt::install(Some(Arc::default()));

        let patience = Patience::default();
        let after_input = |input: fn()| {
            jaic::interrupt::request(false);
            patience
                .run(|| {
                    input();
                    jaic::interrupt::should_stop()
                })
                .1
        };
        let request: fn() = || jaic::interrupt::request(true);

        for _ in 0..STOPS {
            assert!(after_input(request));
        }

        assert!(!after_input(request));

        for _ in 0..STOPS {
            assert!(after_input(request));
        }

        assert!(after_input(jaic::interrupt::edit_arrived));
        jaic::interrupt::install(None);
    }
}
