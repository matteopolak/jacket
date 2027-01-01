//! The clocks and the calendar of a POSIX C library, over either kind of world.
//!
//! [`Clock`] is what a world does with time: [`host::HostClock`] is the machine's, and the
//! sandbox's virtual one is in `sandbox/time.rs`. The table below describes each call once,
//! and [`answer`] performs it over either.
//!
//! Sleeping on a program thread is not here: the scheduler takes those calls (`threads`).
use std::time::Duration;

use super::calendar::DateTime;
use super::errno::{Errno, Failed};
use super::params::{GuestAddr, calls};
use super::posix::PosixAbi;
use super::sandbox::guest::{fill, layout, read_uint, write_uint, write_word};
use crate::layout::Member;

pub(super) mod host;

/// A clock a program can name, whichever number its system gives it (`posix::CLOCKS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClockKind {
    Realtime,
    RealtimeCoarse,
    Monotonic,
    MonotonicCoarse,
    MonotonicRaw,
    MonotonicRawApprox,
    Boottime,
    UptimeRaw,
    UptimeRawApprox,
    ProcessCpu,
    ThreadCpu,
}

impl ClockKind {
    /// Whether the clock reads the date, not the time since some start.
    pub(super) fn tells_time_of_day(self) -> bool {
        matches!(self, ClockKind::Realtime | ClockKind::RealtimeCoarse)
    }
}

/// How local time differs from UTC at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Zone {
    /// Seconds ahead of UTC.
    pub offset: i64,
    pub daylight_saving: bool,
}

/// The time of one kind of world.
pub(super) trait Clock {
    /// What `clock` reads; `None` when this world has no such clock.
    fn read(&mut self, clock: ClockKind) -> Option<Duration>;

    /// The smallest step of `clock`.
    fn resolution(&mut self, clock: ClockKind) -> Option<Duration>;

    fn sleep(&mut self, time: Duration);

    /// The time zone at `seconds` since 1970; `None` for a time it cannot convert.
    fn zone(&mut self, seconds: i64) -> Option<Zone>;
}

calls! {
    /// A time procedure of a POSIX C library.
    pub(super) enum TimeCall => TimeRequest, fails: Fails;
    ClockRead(clock: u32, out: GuestAddr) = "clock_gettime" | "__clock_gettime64" => Fails::MinusOne,
    ClockResolution(clock: u32, out: GuestAddr) = "clock_getres" | "__clock_getres64" => Fails::MinusOne,
    TimeOfDay(out: GuestAddr) = "gettimeofday" | "__gettimeofday64" => Fails::MinusOne,
    MachTicks() = "mach_absolute_time" => Fails::Zero,
    MachTimebase(out: GuestAddr) = "mach_timebase_info" => Fails::MinusOne,
    Time(out: GuestAddr) = "time" | "__time64" => Fails::MinusOne,
    UtcTime(time: GuestAddr, out: GuestAddr) = "gmtime_r" | "__gmtime64_r" => Fails::Zero,
    LocalTime(time: GuestAddr, out: GuestAddr) = "localtime_r" | "__localtime64_r" => Fails::Zero,
    SharedUtcTime(time: GuestAddr) = "gmtime" => Fails::Zero,
    SharedLocalTime(time: GuestAddr) = "localtime" => Fails::Zero,
    Nanosleep(request: GuestAddr) = "nanosleep" | "__nanosleep64" => Fails::MinusOne,
    MicroSleep(microseconds: u32) = "usleep" => Fails::MinusOne,
    Sleep(seconds: u32) = "sleep" => Fails::Zero,
}

/// What a failed call returns, beside setting `errno`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fails {
    /// -1.
    MinusOne,
    /// A null pointer.
    Zero,
}

impl TimeCall {
    /// Whether the POSIX libraries disagree about the call's clock numbers or records, or only
    /// some have it: a program built for another than the host's has it answered here, and
    /// makes the rest natively.
    pub(super) fn differs_between_libraries(self) -> bool {
        matches!(
            self,
            TimeCall::ClockRead
                | TimeCall::ClockResolution
                | TimeCall::TimeOfDay
                | TimeCall::MachTicks
                | TimeCall::MachTimebase
        )
    }
}

/// The size of the `struct tm` every library here lays out: nine `int`s, `tm_gmtoff` and
/// `tm_zone`.
pub(super) const TM_SIZE: usize = 56;

/// Performs `call` of a program of `abi` on `clock`. `shared` is the `struct tm` that `gmtime`
/// and `localtime` return. Runs inside `guest::with_memory`. `None`: the world has no answer.
pub(super) fn answer(
    clock: &mut impl Clock,
    abi: PosixAbi,
    shared: impl FnOnce() -> Option<u64>,
    call: TimeCall,
    args: &[u64],
) -> Option<Result<u64, Failed>> {
    let failed = || {
        Some(Err(Failed {
            returns: match call.fails() {
                Fails::MinusOne => u64::MAX,
                Fails::Zero => 0,
            },
            errno: Errno::INVAL,
        }))
    };
    let value = match call.request(args) {
        TimeRequest::ClockRead {
            clock: number,
            out,
        } => {
            let Some(time) = abi
                .clock_kind(u64::from(number))
                .and_then(|kind| clock.read(kind))
            else {
                return failed();
            };

            put_timespec(out, time);
            0
        }
        TimeRequest::ClockResolution {
            clock: number,
            out,
        } => {
            let Some(step) = abi
                .clock_kind(u64::from(number))
                .and_then(|kind| clock.resolution(kind))
            else {
                return failed();
            };

            put_timespec(out, step);
            0
        }
        TimeRequest::TimeOfDay {
            out: GuestAddr(out),
        } => {
            let now = clock.read(ClockKind::Realtime)?;

            if out != 0 {
                // `suseconds_t` is 32 bits on macOS, padded to the structure's 16 bytes.
                let width = if abi.darwin() {
                    4
                } else {
                    8
                };

                write_uint(out, 8, now.as_secs());
                write_uint(out + 8, 8, 0);
                write_uint(out + 8, width, u64::from(now.subsec_micros()));
            }

            0
        }
        // A timebase of 1/1: the ticks are nanoseconds.
        TimeRequest::MachTicks {} => clock.read(ClockKind::Monotonic)?.as_nanos() as u64,
        TimeRequest::MachTimebase {
            out: GuestAddr(out),
        } => {
            write_uint(out, 4, 1);
            write_uint(out + 4, 4, 1);
            0
        }
        TimeRequest::Time {
            out: GuestAddr(out),
        } => {
            let now = clock.read(ClockKind::Realtime)?.as_secs();

            if out != 0 {
                write_uint(out, 8, now);
            }

            now
        }
        TimeRequest::UtcTime {
            time,
            out: GuestAddr(out),
        } => {
            put_tm(out, seconds_at(time), Zone::default());
            out
        }
        TimeRequest::SharedUtcTime {
            time,
        } => {
            let out = shared()?;

            put_tm(out, seconds_at(time), Zone::default());
            out
        }
        TimeRequest::LocalTime {
            time,
            out: GuestAddr(out),
        } => {
            let seconds = seconds_at(time);
            let Some(zone) = clock.zone(seconds) else {
                return failed();
            };

            put_tm(out, seconds, zone);
            out
        }
        TimeRequest::SharedLocalTime {
            time,
        } => {
            let seconds = seconds_at(time);
            let Some(zone) = clock.zone(seconds) else {
                return failed();
            };
            let out = shared()?;

            put_tm(out, seconds, zone);
            out
        }
        TimeRequest::Nanosleep {
            request: GuestAddr(request),
        } => {
            if request != 0 {
                // `struct timespec { time_t tv_sec; long tv_nsec; }`: `time_t` is 64 bits on
                // every target answered here. A sleep that ends writes no time remaining.
                let seconds = read_uint(request, 8);
                let nanos = read_uint(request + 8, layout().c.time_long);

                if (seconds as i64) < 0 || nanos >= 1_000_000_000 {
                    return failed();
                }

                clock.sleep(Duration::new(seconds, nanos as u32));
            }

            0
        }
        TimeRequest::MicroSleep {
            microseconds,
        } => {
            clock.sleep(Duration::from_micros(u64::from(microseconds)));
            0
        }
        TimeRequest::Sleep {
            seconds,
        } => {
            clock.sleep(Duration::from_secs(u64::from(seconds)));
            0
        }
    };

    Some(Ok(value))
}

/// The `time_t` at `at`.
fn seconds_at(at: GuestAddr) -> i64 {
    read_uint(at.0, 8) as i64
}

fn put_timespec(out: GuestAddr, time: Duration) {
    let GuestAddr(out) = out;

    if out != 0 {
        write_uint(out, 8, time.as_secs());
        write_uint(
            out + 8,
            layout().c.time_long,
            u64::from(time.subsec_nanos()),
        );
    }
}

/// Fills the `struct tm` at `out` for `seconds` since 1970 as `zone` reads them, at the
/// program's layout.
fn put_tm(out: u64, seconds: i64, zone: Zone) {
    let local = DateTime::at(seconds.saturating_add(zone.offset));
    let fields = [
        local.second,
        local.minute,
        local.hour,
        local.day,
        local.month - 1,
        local.year - 1900,
        local.weekday(),
        local.day_of_year(),
        i64::from(zone.daylight_saving),
    ];
    let long = layout().c.time_long;
    let mut members = [Member::Int(4); 11];

    members[9] = Member::Int(long);
    members[10] = Member::Ptr;
    let record = layout().pack(&members);

    fill(out, 0, record.size as usize);

    for (offset, field) in record.offsets.iter().zip(fields) {
        write_uint(out + offset, 4, field as u64);
    }

    write_uint(out + record.offsets[9], long, zone.offset as u64); // tm_gmtoff
    write_word(out + record.offsets[10], 0); // tm_zone
}
