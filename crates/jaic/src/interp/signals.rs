//! The signal calls of a POSIX C library, each described once. Only the host's signals answer
//! them (`posix/signals.rs`), for a program of another POSIX system: a sandbox has none.
#![cfg_attr(
    not(unix),
    expect(
        dead_code,
        reason = "only a Unix host answers these; elsewhere the names alone are looked up"
    )
)]

use super::params::{GuestAddr, calls};

calls! {
    /// A signal procedure of a POSIX C library. Only the host's signals answer them.
    pub(super) enum SignalCall => SignalRequest, fails: Fails;
    Empty(set: GuestAddr) = "sigemptyset" => Fails::MinusOne,
    Fill(set: GuestAddr) = "sigfillset" => Fails::MinusOne,
    Add(set: GuestAddr, signal: u32) = "sigaddset" => Fails::MinusOne,
    Delete(set: GuestAddr, signal: u32) = "sigdelset" => Fails::MinusOne,
    IsMember(set: GuestAddr, signal: u32) = "sigismember" => Fails::MinusOne,
    ThreadMask(how: u32, set: GuestAddr, old: GuestAddr) = "pthread_sigmask" => Fails::Returned,
    ProcessMask(how: u32, set: GuestAddr, old: GuestAddr) = "sigprocmask" => Fails::MinusOne,
    Pending(out: GuestAddr) = "sigpending" => Fails::MinusOne,
    Wait(set: GuestAddr, signal: GuestAddr) = "sigwait" => Fails::Returned,
    Kill(process: i32, signal: u32) = "kill" => Fails::MinusOne,
    Raise(signal: u32) = "raise" => Fails::MinusOne,
}

/// How a failed call reports its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fails {
    /// -1, with `errno` set.
    MinusOne,
    /// The error number itself.
    Returned,
}

impl SignalCall {
    /// The request `args` make of this call, and how it reports a failure.
    pub(super) fn read(self, args: &[u64]) -> (SignalRequest, Fails) {
        (self.request(args), self.fails())
    }
}
