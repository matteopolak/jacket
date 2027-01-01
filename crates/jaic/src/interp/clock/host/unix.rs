//! A Unix host: its C library's clocks, by its own numbers.

// Foreign code: the host libc's clocks and calendar.
#![allow(unsafe_code)]

use std::ffi::c_int;
use std::time::Duration;

use super::super::{ClockKind, Zone};
use crate::interp::posix;

/// A 64-bit host's `struct timespec`.
#[repr(C)]
#[derive(Default)]
struct Timespec {
    seconds: i64,
    nanos: i64,
}

/// A 64-bit host's `struct tm`: nine `int`s, `tm_gmtoff` and `tm_zone`.
#[repr(C)]
#[derive(Default)]
struct Tm {
    fields: [i32; 9],
    gmtoff: i64,
    zone: u64,
}

unsafe extern "C" {
    #[link_name = "clock_gettime"]
    fn host_clock_gettime(clock: c_int, out: *mut Timespec) -> c_int;

    #[link_name = "clock_getres"]
    fn host_clock_getres(clock: c_int, out: *mut Timespec) -> c_int;

    #[link_name = "localtime_r"]
    fn host_localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

/// What `query` writes for the host's number of `clock`.
fn query(
    clock: ClockKind,
    query: unsafe extern "C" fn(c_int, *mut Timespec) -> c_int,
) -> Option<Duration> {
    let number = posix::host_clock_number(clock)?;
    let mut out = Timespec::default();
    // SAFETY: both procedures write one `timespec`, which `out` is.
    let status = unsafe { query(number as c_int, &raw mut out) };

    (status == 0).then(|| Duration::new(out.seconds as u64, out.nanos as u32))
}

pub(super) fn read(clock: ClockKind) -> Option<Duration> {
    query(clock, host_clock_gettime)
}

pub(super) fn resolution(clock: ClockKind) -> Option<Duration> {
    query(clock, host_clock_getres)
}

pub(super) fn zone(seconds: i64) -> Option<Zone> {
    let mut out = Tm::default();
    // SAFETY: a 64-bit `time_t` and a `struct tm`.
    let filled = unsafe { host_localtime_r(&raw const seconds, &raw mut out) };

    (!filled.is_null()).then(|| Zone {
        offset: out.gmtoff,
        daylight_saving: out.fields[8] > 0,
    })
}
