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

/// What `clock_gettime` of `id` returns, and the seconds it wrote.
fn clock_gettime(h: &mut SandboxHost, id: u64) -> (u64, u64) {
    let mut time = [0u64; 2];
    let status = call(h, "clock_gettime", &[id, time.as_mut_ptr() as u64]);

    (status, time[0])
}

/// Every clock but the two of the time of day counts from when the program started, whatever
/// number the program's system gives it, and a number that names none is `EINVAL`.
#[test]
fn clock_numbers_are_those_of_the_programs_system() {
    use crate::target::TargetOs;

    let mut h = host();

    h.wall_clock = Some(|| 2_000_000_000 * 1_000_000_000);

    for (os, steady, wall, none) in [
        (TargetOs::Linux, &[1, 4, 6, 7][..], &[0, 5][..], [8, 99]),
        (TargetOs::MacOS, &[4, 5, 6, 8, 9][..], &[0][..], [1, 99]),
    ] {
        h.set_file_target(os);

        for &id in steady {
            let (status, seconds) = clock_gettime(&mut h, id);

            assert_eq!(status, 0, "{os:?} clock {id}");
            assert!(seconds < 2_000_000_000, "{os:?} clock {id}: {seconds}");
        }

        for &id in wall {
            let (status, seconds) = clock_gettime(&mut h, id);

            assert_eq!(
                (status, seconds >= 2_000_000_000),
                (0, true),
                "{os:?} clock {id}"
            );
        }

        for id in none {
            assert_eq!(clock_gettime(&mut h, id).0, u64::MAX, "{os:?} clock {id}");
            assert_eq!(super::errno(&h), 22, "{os:?} clock {id}");
        }
    }
}

#[test]
fn nanosleep_refuses_a_time_that_is_none() {
    let mut h = host();

    for request in [[0, 1_000_000_000], [u64::MAX, 0]] {
        assert_eq!(
            call(&mut h, "nanosleep", &[request.as_ptr() as u64, 0]),
            u64::MAX,
            "{request:?}"
        );
        assert_eq!(super::errno(&h), 22);
    }

    assert_eq!(h.clock_ns, 0);
}

#[test]
fn the_virtual_clock_stops_at_its_end() {
    let mut h = host();

    for _ in 0..8 {
        call(&mut h, "sleep", &[u64::from(u32::MAX)]);
    }

    assert_eq!(h.clock_ns, u64::MAX);
}

#[test]
fn the_sandbox_answers_every_time_call_over_its_own_clock() {
    let mut h = host();
    let mut step = [7u64; 2];

    assert_eq!(
        call(&mut h, "clock_getres", &[0, step.as_mut_ptr() as u64]),
        0
    );
    assert_eq!(step, [0, 1_000]);
    let seconds = 951_782_400u64;
    let at = call(&mut h, "gmtime", &[(&raw const seconds) as u64]);

    // `tm_mday`, `tm_mon` and `tm_year` of 2000-02-29.
    assert_eq!(
        [12, 16, 20].map(|offset| super::read_u32(at + offset)),
        [29, 1, 100]
    );
    assert_eq!(
        call(&mut h, "localtime", &[(&raw const seconds) as u64]),
        at
    );
}
