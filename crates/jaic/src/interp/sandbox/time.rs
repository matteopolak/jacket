//! The virtual clock, and the sandbox's answers to the time calls over it.

use std::time::Duration;

use super::SandboxHost;
use crate::interp::clock::{self, Clock, ClockKind, TM_SIZE, TimeCall, Zone};

/// Where the virtual clock's time of day starts: late 2023.
const EPOCH_NS: u64 = 1_700_000_000 * 1_000_000_000;

impl SandboxHost {
    /// One reading of the clock, in nanoseconds: what the embedder's clock reads when it handed
    /// one over (`wall_clock` for the time of day, `steady_clock` when `steady`), else a fixed
    /// epoch plus the virtual clock, which advances a microsecond per reading so runs are
    /// deterministic. Time slept is added to either.
    pub(super) fn clock_reading(&mut self, steady: bool) -> u64 {
        self.effects.clock += 1;
        let embedders = if steady {
            self.steady_clock
        } else {
            self.wall_clock
        };

        if let Some(read) = embedders {
            return read().saturating_add(self.clock_ns);
        }

        self.pass(1_000);
        self.clock_ns.saturating_add(EPOCH_NS)
    }

    /// A sleep of `nanos`: the virtual clock moves on, as far as it counts.
    fn pass(&mut self, nanos: u64) {
        self.clock_ns = self.clock_ns.saturating_add(nanos);
    }

    /// Answers a time call over the virtual clock.
    pub(super) fn time_call(&mut self, call: TimeCall, args: &[u64]) -> Option<u64> {
        let abi = self.abi();
        // `gmtime` and `localtime` return one record for the whole run.
        let mut shared = self.calendar;
        let allocate = matches!(call, TimeCall::SharedUtcTime | TimeCall::SharedLocalTime);

        if allocate && shared == 0 {
            shared = self.alloc(TM_SIZE);
            self.calendar = shared;
        }

        let record = move || Some(shared).filter(|&at| at != 0);

        match clock::answer(self, abi, record, call, args)? {
            Ok(value) => Some(value),
            Err(failed) => {
                self.set_errno(failed.errno);
                Some(failed.returns)
            }
        }
    }
}

impl Clock for SandboxHost {
    // Only the two clocks of the time of day tell it; the rest count from the start.
    fn read(&mut self, clock: ClockKind) -> Option<Duration> {
        let nanos = self.clock_reading(!clock.tells_time_of_day());

        Some(Duration::from_nanos(nanos))
    }

    fn resolution(&mut self, _: ClockKind) -> Option<Duration> {
        Some(Duration::from_micros(1))
    }

    fn sleep(&mut self, time: Duration) {
        self.pass(u64::try_from(time.as_nanos()).unwrap_or(u64::MAX));
    }

    // The sandbox's zone is UTC.
    fn zone(&mut self, _: i64) -> Option<Zone> {
        Some(Zone::default())
    }
}
