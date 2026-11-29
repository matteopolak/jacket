//! How the output folder's index behaves under load: opening it, claims from many holders at
//! once (on one shared entry and on entries of their own), the size query over many entries and
//! one cap pass. See `docs/tools/output-folder.md#benchmarks`.
//!
//! ```sh
//! cargo bench -p jacket-output --bench contention                    # in the system temp folder
//! cargo bench -p jacket-output --bench contention -- --dir "$OTHER_FS"  # on another file system
//! cargo bench -p jacket-output --bench contention -- --workers 32 --rounds 200
//! ```
//!
//! Threads stand in for processes: each worker opens its own [`Index`], so it has its own
//! SQLite connection and its own lock file, as a separate jacket would.
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use jacket_output::{Index, Kind};

struct Options {
    dir: PathBuf,
    workers: usize,
    rounds: usize,
    entries: usize,
}

fn options() -> Options {
    let mut options = Options {
        dir: std::env::temp_dir(),
        workers: 8,
        rounds: 100,
        entries: 20_000,
    };
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));

        match arg.as_str() {
            "--dir" => options.dir = PathBuf::from(value()),
            "--workers" => options.workers = value().parse().expect("--workers N"),
            "--rounds" => options.rounds = value().parse().expect("--rounds N"),
            "--entries" => options.entries = value().parse().expect("--entries N"),
            // `cargo bench` passes `--bench`.
            "--bench" => {}
            other => panic!("unknown option {other}"),
        }
    }

    options
}

fn per(elapsed: Duration, count: usize) -> String {
    format!(
        "{:.1} µs",
        elapsed.as_secs_f64() * 1e6 / count.max(1) as f64
    )
}

/// `workers` holders each claiming and releasing `rounds` entries; `shared` makes every claim
/// the same entry. The time per claim, over all workers.
fn claims(root: &std::path::Path, workers: usize, rounds: usize, shared: bool) -> Duration {
    let barrier = Arc::new(Barrier::new(workers + 1));
    let handles: Vec<_> = (0..workers)
        .map(|worker| {
            let barrier = barrier.clone();
            let root = root.to_path_buf();

            std::thread::spawn(move || {
                let index = Index::open(&root).unwrap();

                barrier.wait();

                for round in 0..rounds {
                    let path = if shared {
                        "out/host/debug".to_string()
                    } else {
                        format!("cache/build/{worker}-{round}")
                    };

                    index.claim(Kind::Build, &path).unwrap().finish().unwrap();
                }
            })
        })
        .collect();

    barrier.wait();
    let started = Instant::now();

    for handle in handles {
        handle.join().unwrap();
    }

    started.elapsed()
}

fn main() {
    let options = options();
    let root = options
        .dir
        .join(format!("jacket-output-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    println!("folder: {}", root.display());

    let started = Instant::now();
    let opens = 50;

    for _ in 0..opens {
        drop(Index::open(&root).unwrap());
    }

    println!("open and close: {}", per(started.elapsed(), opens));

    for workers in [1, options.workers] {
        for shared in [false, true] {
            let elapsed = claims(&root, workers, options.rounds, shared);

            println!(
                "claim, {workers} holder(s), {}: {} per claim, {:.0} claims/s",
                if shared {
                    "one shared entry"
                } else {
                    "separate entries"
                },
                per(elapsed, workers * options.rounds),
                (workers * options.rounds) as f64 / elapsed.as_secs_f64()
            );
        }
    }

    let index = Index::open(&root).unwrap();
    let started = Instant::now();

    for n in 0..options.entries {
        let claim = index
            .claim(Kind::Build, &format!("cache/build/many-{n}"))
            .unwrap();

        std::fs::write(claim.dir().join("o"), [0u8]).unwrap();
        claim.finish().unwrap();
    }

    println!(
        "filled {} entries: {} each",
        options.entries,
        per(started.elapsed(), options.entries)
    );
    drop(index);

    let index = Index::open(&root).unwrap();
    let started = Instant::now();
    let total = index.total().unwrap();

    println!(
        "total over {} entries: {:?} ({total} bytes)",
        options.entries,
        started.elapsed()
    );

    let started = Instant::now();
    let usage = index.usage().unwrap();

    println!(
        "usage by kind: {:?} ({} kinds)",
        started.elapsed(),
        usage.len()
    );

    let started = Instant::now();
    let removed = index.enforce(0).unwrap();

    println!(
        "evict everything ({} entries), what the command waits for: {:?}",
        removed.entries,
        started.elapsed()
    );

    let started = Instant::now();
    let deleted = index.empty_trash().unwrap();

    println!(
        "delete their files ({deleted} entries), the detached deleter's work: {:?}",
        started.elapsed()
    );
    drop(index);
    let _ = std::fs::remove_dir_all(&root);
}
