//! `-dev_alloc_stats` reports the live bytes of the phase that peaked, by call stack.
//!
//! Its own test binary: the counting allocator is the global one and sampling is turned on for the
//! whole process.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::alloc::System;
use std::hint::black_box;

use jaic::alloc_profile;
use jaic::memory_limit::CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator(System);

const MIB: usize = 1 << 20;

/// The `jaic-peak:` header of `phase` and the bytes of the stacks under it.
fn peak_of(report: &str, phase: &str) -> Option<(usize, usize)> {
    let mut lines = report.lines();

    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("jaic-peak: ") else {
            continue;
        };
        let mut words = rest.split(' ');
        let live: usize = words.next()?.parse().ok()?;

        if words.next() != Some(phase) {
            continue;
        }

        let stacks = lines
            .by_ref()
            .take_while(|l| l.starts_with("jaic-peak-stack: "))
            .map(|l| l.split(' ').nth(1).unwrap().parse::<usize>().unwrap())
            .sum();

        return Some((live, stacks));
    }

    None
}

/// One test: the profile is process-wide, so two running side by side would see each other's
/// blocks.
#[test]
fn the_peak_of_a_phase_lists_what_was_live_then() {
    alloc_profile::enable();
    let before = alloc_profile::set_phase("blocks");
    // Each block is past the step between snapshots, so the last one is taken after all of them.
    let blocks: Vec<Vec<u8>> = (0..12).map(|i| black_box(vec![i as u8; 5 * MIB])).collect();
    let live = alloc_profile::live();

    assert!(live >= 60 * MIB, "{live}");
    drop(blocks);

    let report = alloc_profile::report();
    let (peak, stacks) =
        peak_of(&report, "blocks").unwrap_or_else(|| panic!("no peak in {report}"));

    assert!((60 * MIB..64 * MIB).contains(&peak), "peak {peak}");
    // Blocks over the sampling interval are always sampled, so their bytes are exact; the
    // rest of the process adds a little.
    assert!(
        (60 * MIB..64 * MIB).contains(&stacks),
        "sampled {stacks} of {peak}"
    );
    assert!(
        alloc_profile::live() < 8 * MIB,
        "{} still live",
        alloc_profile::live()
    );

    // A block that grows in place or by moving keeps being counted once, under its stack.
    alloc_profile::set_phase("growing");
    let mut v: Vec<u8> = Vec::with_capacity(MIB);

    for _ in 0..6 {
        let doubled = v.capacity() * 2;

        v.resize(doubled, 1);
    }

    let held = black_box(&v).capacity();

    alloc_profile::set_phase(before);

    let (peak, stacks) = peak_of(&alloc_profile::report(), "growing").expect("a peak");

    assert!(
        peak >= held,
        "peak {peak} below the {held} the vector holds"
    );
    assert!(
        (held..held + 4 * MIB).contains(&stacks),
        "sampled {stacks} of {held}"
    );
}
