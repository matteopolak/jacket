//! The clock calls a program built for another POSIX OS than the host's makes: clock ids and
//! `struct timeval` differ between C libraries, and the Mach clock exists only on Apple hosts.
//!
//! `struct timespec`, `struct tm` and the calendar procedures are the same everywhere a
//! 64-bit host answers, so those run natively (`foreign/reach.rs`).

// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::c_int;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::native::NativePosix;
use super::{Libraries, PosixAbi};
use crate::interp::errno::EINVAL;
use crate::interp::sandbox::guest::write_uint;

/// A clock: its name, then Linux's (and bionic's) and macOS's numbers for it, `None` where a
/// library has no such clock.
pub(super) const CLOCKS: &[(&str, Option<u64>, Option<u64>)] = &[
    ("CLOCK_REALTIME", Some(0), Some(0)),
    ("CLOCK_MONOTONIC", Some(1), Some(6)),
    ("CLOCK_PROCESS_CPUTIME_ID", Some(2), Some(12)),
    ("CLOCK_THREAD_CPUTIME_ID", Some(3), Some(16)),
    ("CLOCK_MONOTONIC_RAW", Some(4), Some(4)),
    ("CLOCK_REALTIME_COARSE", Some(5), None),
    ("CLOCK_MONOTONIC_COARSE", Some(6), None),
    ("CLOCK_BOOTTIME", Some(7), None),
    ("CLOCK_MONOTONIC_RAW_APPROX", None, Some(5)),
    ("CLOCK_UPTIME_RAW", None, Some(8)),
    ("CLOCK_UPTIME_RAW_APPROX", None, Some(9)),
];

/// The clock of another library a clock without a counterpart is closest to.
const CLOSEST: &[(&str, &str)] = &[
    ("CLOCK_REALTIME_COARSE", "CLOCK_REALTIME"),
    ("CLOCK_MONOTONIC_COARSE", "CLOCK_MONOTONIC"),
    ("CLOCK_BOOTTIME", "CLOCK_MONOTONIC"),
    ("CLOCK_MONOTONIC_RAW_APPROX", "CLOCK_MONOTONIC_RAW"),
    ("CLOCK_UPTIME_RAW", "CLOCK_MONOTONIC_RAW"),
    ("CLOCK_UPTIME_RAW_APPROX", "CLOCK_MONOTONIC_RAW"),
];

impl PosixAbi {
    fn clock_number(self, clock: &(&str, Option<u64>, Option<u64>)) -> Option<u64> {
        if self.darwin() {
            clock.2
        } else {
            clock.1
        }
    }
}

impl Libraries {
    /// The host's number for the program's clock `id`.
    pub(in crate::interp) fn host_clock(self, id: u64) -> Option<u64> {
        let clock = CLOCKS
            .iter()
            .find(|clock| self.target.clock_number(clock) == Some(id))?;

        self.host.clock_number(clock).or_else(|| {
            let &(_, closest) = CLOSEST.iter().find(|(name, _)| *name == clock.0)?;
            let closest = CLOCKS.iter().find(|clock| clock.0 == closest)?;

            self.host.clock_number(closest)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum TimeFn {
    ClockGettime,
    ClockGetres,
    Gettimeofday,
    MachAbsoluteTime,
    MachTimebaseInfo,
}

impl TimeFn {
    pub(super) fn from_name(symbol: &str) -> Option<TimeFn> {
        Some(match symbol {
            "clock_gettime" | "__clock_gettime64" => TimeFn::ClockGettime,
            "clock_getres" | "__clock_getres64" => TimeFn::ClockGetres,
            "gettimeofday" | "__gettimeofday64" => TimeFn::Gettimeofday,
            "mach_absolute_time" => TimeFn::MachAbsoluteTime,
            "mach_timebase_info" => TimeFn::MachTimebaseInfo,
            _ => return None,
        })
    }
}

unsafe extern "C" {
    #[link_name = "clock_gettime"]
    fn host_clock_gettime(clock: c_int, out: *mut [i64; 2]) -> c_int;

    #[link_name = "clock_getres"]
    fn host_clock_getres(clock: c_int, out: *mut [i64; 2]) -> c_int;
}

/// What the host's clock `id` reads, as seconds and nanoseconds.
pub(in crate::interp) fn read_clock(id: u64) -> Option<[i64; 2]> {
    let mut time = [0i64; 2];
    // SAFETY: a `timespec` of a 64-bit host is two 64-bit words, which `time` holds.
    let status = unsafe { host_clock_gettime(id as c_int, &raw mut time) };

    (status == 0).then_some(time)
}

impl NativePosix {
    pub(super) fn time(&mut self, libraries: Libraries, fun: TimeFn, args: &[u64]) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);

        Some(match fun {
            TimeFn::ClockGettime | TimeFn::ClockGetres => {
                let Some(clock) = libraries.host_clock(arg(0)) else {
                    return Some(self.fail(libraries, libraries.host.errno(EINVAL)));
                };
                let time = if fun == TimeFn::ClockGettime {
                    read_clock(clock)
                } else {
                    let mut time = [0i64; 2];
                    // SAFETY: as in `read_clock`.
                    let status = unsafe { host_clock_getres(clock as c_int, &raw mut time) };

                    (status == 0).then_some(time)
                };
                let Some([seconds, nanos]) = time else {
                    return Some(self.fail(libraries, libraries.host.errno(EINVAL)));
                };

                if arg(1) != 0 {
                    write_uint(arg(1), 8, seconds as u64);
                    write_uint(arg(1) + 8, 8, nanos as u64);
                }

                0
            }
            TimeFn::Gettimeofday => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or(Duration::ZERO);

                if arg(0) != 0 {
                    // `suseconds_t` is 32 bits on macOS, padded to the structure's 16 bytes.
                    write_uint(arg(0), 8, now.as_secs());
                    write_uint(arg(0) + 8, 8, 0);
                    let width = if libraries.target.darwin() {
                        4
                    } else {
                        8
                    };

                    write_uint(arg(0) + 8, width, u64::from(now.subsec_micros()));
                }

                0
            }
            // A timebase of 1/1: the ticks are nanoseconds.
            TimeFn::MachAbsoluteTime => {
                let clock = CLOCKS.iter().find(|clock| clock.0 == "CLOCK_MONOTONIC")?;
                let [seconds, nanos] = read_clock(libraries.host.clock_number(clock)?)?;

                seconds as u64 * 1_000_000_000 + nanos as u64
            }
            TimeFn::MachTimebaseInfo => {
                write_uint(arg(0), 4, 1);
                write_uint(arg(0) + 4, 4, 1);
                0
            }
        })
    }
}
