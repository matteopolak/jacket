//! The clocks a program reads.

use super::{SandboxHost, call, host};

/// An embedder's wall clock answers the readings that are not steady, with the time slept added,
/// and a reading of it is counted like any other.
#[test]
fn an_embedders_wall_clock_answers_the_readings_that_are_not_steady() {
    let mut h = host();

    h.wall_clock = Some(|| 2_000_000_000 * 1_000_000_000);
    let seconds = |h: &mut SandboxHost| call(h, "time", &[0]);

    assert_eq!(seconds(&mut h), 2_000_000_000);
    call(&mut h, "sleep", &[3]);
    assert_eq!(seconds(&mut h), 2_000_000_003);
    assert_eq!(h.effects.clock, 2);
    let mut steady = [0u64; 2];

    call(&mut h, "clock_gettime", &[1, steady.as_mut_ptr() as u64]);
    assert!(steady[0] < 2_000_000_000, "{}", steady[0]);
}
