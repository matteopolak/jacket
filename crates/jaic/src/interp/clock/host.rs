//! The machine's clocks and time zone. The sandbox never reads these: an embedder that wants
//! its runs to see the real time hands it [`wall`] or [`steady`]. A build for the browser
//! has no native calls to answer, so it has those two and no [`HostClock`].

use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(any(unix, windows))]
use super::{Clock, ClockKind, Zone};

#[cfg(any(unix, windows))]
#[derive(Default)]
pub(in crate::interp) struct HostClock;

/// When the process first read a steady clock.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The wall clock, in nanoseconds since 1970.
pub fn wall() -> u64 {
    since_the_epoch().as_nanos() as u64
}

/// A clock that only goes forward, in nanoseconds; it starts above zero.
pub fn steady() -> u64 {
    since_the_start().as_nanos() as u64
}

fn since_the_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn since_the_start() -> Duration {
    Duration::from_secs(1) + STARTED.elapsed()
}

#[cfg(any(unix, windows))]
impl Clock for HostClock {
    fn read(&mut self, clock: ClockKind) -> Option<Duration> {
        system::read(clock)
    }

    fn resolution(&mut self, clock: ClockKind) -> Option<Duration> {
        system::resolution(clock)
    }

    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }

    fn zone(&mut self, seconds: i64) -> Option<Zone> {
        system::zone(seconds)
    }
}

#[cfg_attr(unix, path = "host/unix.rs")]
#[cfg_attr(windows, path = "host/windows.rs")]
#[cfg(any(unix, windows))]
mod system;
