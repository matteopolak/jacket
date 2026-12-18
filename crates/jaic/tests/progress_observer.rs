//! Ours: what a compile reports to an observer (the language server's indexing progress): the
//! counters only grow, compile-time code is named by its place, and nothing is left under way
//! when the compile is done.
use std::sync::atomic::{AtomicBool, Ordering};

use jaic::progress::{self, Observation};
use test_support::compiler::compile_rendered;

/// Counts long enough (some tenths of a second) for a poll every millisecond to catch the run
/// under way.
const COUNT: u64 = 30_000_000;

fn source() -> String {
    format!(
        "first :: (n: int) -> int {{ return n + 1; }}
second :: (n: int) -> int {{ return first(n) * 2; }}

#run {{
    total := 0;
    for 1..{COUNT} total += it;
}};

main :: () {{
    x := second(3);
}}
"
    )
}

#[test]
fn a_compile_reports_its_counts_and_its_compile_time_code() {
    progress::observe(true);
    let done = AtomicBool::new(false);
    let seen: Vec<Observation> = std::thread::scope(|scope| {
        let poll = scope.spawn(|| {
            let mut seen = Vec::new();

            while !done.load(Ordering::Relaxed) {
                seen.push(progress::snapshot());
                std::thread::sleep(std::time::Duration::from_millis(1));
            }

            seen
        });

        let compiled = compile_rendered(&source());

        // Stop the poll before anything can panic: the scope waits for it.
        done.store(true, Ordering::Relaxed);
        let seen = poll.join().unwrap();

        compiled.unwrap();
        seen
    });

    let ran: Vec<&Observation> = seen.iter().filter(|o| o.run.is_some()).collect();

    assert!(!ran.is_empty(), "the `#run` was seen under way");
    assert!(
        ran.iter()
            .all(|o| o.run.as_deref().is_some_and(|r| r.starts_with("#run"))),
        "{:?}",
        ran.first()
    );
    assert!(
        ran.iter()
            .any(|o| o.run.as_deref().is_some_and(|r| r.ends_with(":4)"))),
        "the run names its place: {:?}",
        ran.first()
    );

    for pair in seen.windows(2) {
        assert!(pair[0].files <= pair[1].files, "files only grow");
        assert!(
            pair[0].procedures <= pair[1].procedures,
            "checked procedures only grow"
        );
        assert!(
            pair[0].procedures_queued <= pair[1].procedures_queued,
            "queued procedures only grow"
        );
    }

    let end = progress::snapshot();

    assert!(end.procedures > 0, "{end:?}");
    assert!(end.procedures <= end.procedures_queued, "{end:?}");
    assert_eq!(end.run, None, "no run is left under way");
    assert!(
        !end.parsing && !end.checking && !end.running,
        "no phase is left under way: {end:?}"
    );

    progress::observe(false);
}
