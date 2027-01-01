//! A Windows host, which has the time of day and one steady clock. Processor time clocks are
//! not answered.

// Foreign code: the C run-time's local time.
#![allow(unsafe_code)]

use std::time::Duration;

use super::super::{ClockKind, Zone};
use crate::interp::calendar::DateTime;

unsafe extern "C" {
    fn _localtime64_s(out: *mut [i32; 9], time: *const i64) -> i32;
}

pub(super) fn read(clock: ClockKind) -> Option<Duration> {
    match clock {
        ClockKind::ProcessCpu | ClockKind::ThreadCpu => None,
        clock if clock.tells_time_of_day() => Some(super::since_the_epoch()),
        _ => Some(super::since_the_start()),
    }
}

/// The step of a `FILETIME`.
pub(super) fn resolution(clock: ClockKind) -> Option<Duration> {
    read(clock).map(|_| Duration::from_nanos(100))
}

pub(super) fn zone(seconds: i64) -> Option<Zone> {
    let mut local = [0i32; 9];

    // SAFETY: nine `int`s of a `struct tm` and one `__time64_t`.
    if unsafe { _localtime64_s(&raw mut local, &raw const seconds) } != 0 {
        return None;
    }

    // The offset from UTC: how far the local date and time are from the UTC ones.
    let [second, minute, hour, day, month, year, ..] = local.map(i64::from);
    let local_seconds = DateTime {
        year: year + 1900,
        month: month + 1,
        day,
        hour,
        minute,
        second,
    }
    .seconds();

    Some(Zone {
        offset: local_seconds - seconds,
        daylight_saving: local[8] > 0,
    })
}
