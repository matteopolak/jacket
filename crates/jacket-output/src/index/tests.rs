use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use super::*;

/// A folder of its own below the system temp folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jacket-output-{name}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);

        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fill(index: &Index, kind: Kind, path: &str, bytes: usize) {
    let claim = index.claim(kind, path).unwrap();

    std::fs::write(claim.dir().join("data"), vec![0u8; bytes]).unwrap();
    claim.finish().unwrap();
    // Distinct last-use times, so least recently used is well defined.
    std::thread::sleep(Duration::from_millis(3));
}

#[test]
fn a_new_folder_is_tagged_ignored_and_indexed() {
    let dir = Scratch::new("new");
    let index = Index::open(&dir.0).unwrap();

    assert_eq!(
        std::fs::read_to_string(dir.0.join(".gitignore")).unwrap(),
        "*\n"
    );
    assert!(
        std::fs::read_to_string(dir.0.join("CACHEDIR.TAG"))
            .unwrap()
            .starts_with("Signature: 8a477f597d28d172789f06886806bc55")
    );
    assert!(dir.0.join(INDEX_FILE).is_file());
    assert_eq!(index.total().unwrap(), 0);
    drop(index);
    // The holder's lock file goes with it.
    assert_eq!(std::fs::read_dir(dir.0.join("run")).unwrap().count(), 0);
}

#[test]
fn a_user_gitignore_is_left_alone() {
    let dir = Scratch::new("gitignore");

    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join(".gitignore"), "debug/\n").unwrap();
    drop(Index::open(&dir.0).unwrap());
    assert_eq!(
        std::fs::read_to_string(dir.0.join(".gitignore")).unwrap(),
        "debug/\n"
    );
}

#[test]
fn another_layout_is_refused() {
    let dir = Scratch::new("layout");

    drop(Index::open(&dir.0).unwrap());
    let conn = Connection::open(dir.0.join(INDEX_FILE)).unwrap();

    conn.execute("UPDATE meta SET value = '99' WHERE key = 'layout'", [])
        .unwrap();
    drop(conn);

    let error = Index::open(&dir.0).err().unwrap();

    assert!(
        error.contains("has layout 99, and this jacket reads layout 1"),
        "{error}"
    );
}

#[test]
fn sizes_come_from_the_index() {
    let dir = Scratch::new("sizes");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 100);
    fill(&index, Kind::Build, "cache/build/b", 50);
    fill(&index, Kind::Out, "out/host/debug", 7);

    // A file written behind the index's back is not counted until the entry is claimed again.
    std::fs::write(dir.0.join("cache/build/a/extra"), [0u8; 1000]).unwrap();
    assert_eq!(index.total().unwrap(), 157);
    assert_eq!(
        index.usage().unwrap(),
        vec![
            Usage {
                kind: Kind::Out,
                entries: 1,
                bytes: 7
            },
            Usage {
                kind: Kind::Build,
                entries: 2,
                bytes: 150
            },
        ]
    );
}

#[test]
fn entry_paths_stay_inside_the_owned_names() {
    let dir = Scratch::new("paths");
    let index = Index::open(&dir.0).unwrap();

    for bad in [
        "debug/app",
        "out",
        "out/../x",
        "trash/x",
        "out//x",
        "/out/x",
        "out\\x",
    ] {
        assert!(index.claim(Kind::Out, bad).is_err(), "{bad}");
    }
}

#[test]
fn a_claim_waits_for_another_holder_of_the_same_entry() {
    let dir = Scratch::new("wait");
    let first = Index::open(&dir.0).unwrap();
    let second = Index::open(&dir.0).unwrap();
    let held = first.claim(Kind::Out, "out/host/debug").unwrap();
    let released = AtomicBool::new(false);
    let waited = AtomicBool::new(false);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            let claim = second
                .claim_with(Kind::Out, "out/host/debug", || {
                    waited.store(true, Ordering::SeqCst);
                })
                .unwrap();

            assert!(released.load(Ordering::SeqCst), "the claim did not wait");
            drop(claim);
        });
        std::thread::sleep(Duration::from_millis(100));
        released.store(true, Ordering::SeqCst);
        drop(held);
    });
    assert!(waited.load(Ordering::SeqCst));
}

#[test]
fn different_entries_do_not_wait_for_each_other() {
    let dir = Scratch::new("parallel");
    let first = Index::open(&dir.0).unwrap();
    let second = Index::open(&dir.0).unwrap();
    let _held = first.claim(Kind::Build, "cache/build/a").unwrap();
    let claim = second
        .claim_with(Kind::Build, "cache/build/b", || panic!("waited"))
        .unwrap();

    drop(claim);
}

#[test]
fn a_dead_holders_leases_are_dropped() {
    let dir = Scratch::new("dead");
    let index = Index::open(&dir.0).unwrap();

    {
        // A holder whose process ended: its row and lease are there, its lock file is not held.
        let conn = index.conn();

        conn.execute(
            "INSERT INTO holder(id, pid, started) VALUES ('gone', 1, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO entry(path, kind, created, last_used) VALUES ('out/host/debug', 'out', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lease(path, holder) VALUES ('out/host/debug', 'gone')",
            [],
        )
        .unwrap();
    }
    std::fs::write(dir.0.join("run/gone.lock"), "").unwrap();

    let claim = index
        .claim_with(Kind::Out, "out/host/debug", || {
            panic!("waited for a dead holder")
        })
        .unwrap();

    drop(claim);
    assert!(!dir.0.join("run/gone.lock").exists());
}

#[test]
fn a_killed_process_releases_its_entries() {
    // The lock is the OS's: closing the file (as process exit does) ends the holder even
    // without the index's own cleanup.
    let dir = Scratch::new("killed");
    let mut doomed = Index::open(&dir.0).unwrap();
    let held = doomed.claim(Kind::Out, "out/host/debug").unwrap();

    std::mem::forget(held);
    drop(doomed.lock.take());
    std::mem::forget(doomed);

    let index = Index::open(&dir.0).unwrap();
    let claim = index
        .claim_with(Kind::Out, "out/host/debug", || {
            panic!("waited for a dead holder")
        })
        .unwrap();

    drop(claim);
}

#[test]
fn the_cap_evicts_least_recently_used_entries_to_the_low_water_mark() {
    let dir = Scratch::new("cap");

    {
        let index = Index::open(&dir.0).unwrap();

        fill(&index, Kind::Build, "cache/build/old", 400);
        fill(&index, Kind::Keep, "keep/bench-baselines", 400);
        fill(&index, Kind::Build, "cache/build/mid", 400);
        fill(&index, Kind::Out, "out/host/debug", 400);
        fill(&index, Kind::Build, "cache/build/new", 400);
    }

    let index = Index::open(&dir.0).unwrap();

    // Under the cap: nothing goes.
    assert_eq!(index.enforce(2000).unwrap().entries, 0);

    // 2000 > 1500; the goal is 1200, so the two oldest evictable entries go and keep/ stays.
    let removed = index.enforce(1500).unwrap();

    assert_eq!(removed.entries, 2);
    assert_eq!(removed.bytes, 800);
    assert_eq!(removed.total, 1200);
    // Evicting only marks the entries; the files go when the trash is emptied.
    assert_eq!(index.total().unwrap(), 1200);
    assert!(dir.0.join("cache/build/old").exists());
    assert!(index.needs_reaper().unwrap());
    assert_eq!(index.empty_trash().unwrap(), 2);
    assert!(!index.needs_reaper().unwrap());
    assert!(!dir.0.join("cache/build/old").exists());
    assert!(!dir.0.join("cache/build/mid").exists());
    assert!(dir.0.join("keep/bench-baselines").exists());
    assert!(dir.0.join("cache/build/new").exists());
    assert_eq!(index.total().unwrap(), 1200);
    assert!(!dir.0.join("trash").exists());
}

#[test]
fn the_cap_spares_entries_in_use_and_this_process_s_own() {
    let dir = Scratch::new("cap-spare");

    {
        let index = Index::open(&dir.0).unwrap();

        fill(&index, Kind::Build, "cache/build/held", 500);
        fill(&index, Kind::Build, "cache/build/free", 500);
    }

    let other = Index::open(&dir.0).unwrap();
    let _held = other.claim(Kind::Build, "cache/build/held").unwrap();
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Out, "out/host/debug", 500);

    let removed = index.enforce(100).unwrap();

    index.empty_trash().unwrap();
    assert_eq!(removed.entries, 1);
    assert!(dir.0.join("cache/build/held").exists());
    assert!(!dir.0.join("cache/build/free").exists());
    assert!(dir.0.join("out/host/debug").exists());
}

#[test]
fn scratch_goes_when_empty_and_stays_as_an_entry_otherwise() {
    let dir = Scratch::new("scratch");

    {
        let index = Index::open(&dir.0).unwrap();
        let scratch = index.scratch().unwrap();

        assert!(scratch.is_dir());
    }
    assert_eq!(std::fs::read_dir(dir.0.join("run")).unwrap().count(), 0);
    {
        let index = Index::open(&dir.0).unwrap();
        let scratch = index.scratch().unwrap();

        std::fs::write(scratch.join("kept.txt"), [1u8; 64]).unwrap();
    }

    let index = Index::open(&dir.0).unwrap();

    assert_eq!(
        index.usage().unwrap(),
        vec![Usage {
            kind: Kind::Run,
            entries: 1,
            bytes: 64
        }]
    );
}

#[test]
fn a_dry_run_reports_without_removing() {
    let dir = Scratch::new("dry");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 10);
    fill(&index, Kind::Keep, "keep/bench-baselines", 10);

    let cleaned = index
        .clean(&CleanOptions {
            dry_run: true,
            ..CleanOptions::default()
        })
        .unwrap();

    assert_eq!(
        cleaned.removed,
        vec![("cache/build/a".to_string(), Kind::Build, 10)]
    );
    assert!(dir.0.join("cache/build/a").exists());
}

#[test]
fn a_full_clean_removes_the_folder_when_only_jacket_used_it() {
    let dir = Scratch::new("clean-all");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 10);
    fill(&index, Kind::Keep, "keep/bench-baselines", 10);
    // Something jacket owns that was never indexed.
    std::fs::create_dir_all(dir.0.join("out/stray")).unwrap();

    let cleaned = index
        .clean(&CleanOptions {
            keep: true,
            ..CleanOptions::default()
        })
        .unwrap();

    assert_eq!(cleaned.removed.len(), 2);
    assert!(cleaned.folder_removed);
    assert!(!dir.0.exists());
}

#[test]
fn a_clean_keeps_baselines_and_other_tools_files() {
    let dir = Scratch::new("clean-shared");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 10);
    fill(&index, Kind::Keep, "keep/bench-baselines", 10);
    std::fs::create_dir_all(dir.0.join("debug")).unwrap();

    let cleaned = index.clean(&CleanOptions::default()).unwrap();

    assert!(!cleaned.folder_removed);
    assert!(!dir.0.join("cache").exists());
    assert!(dir.0.join("keep/bench-baselines/data").exists());
    assert!(dir.0.join("debug").exists());

    // With keep/ gone too, Cargo's folder still keeps the tag and the folder.
    let index = Index::open(&dir.0).unwrap();
    let cleaned = index
        .clean(&CleanOptions {
            keep: true,
            ..CleanOptions::default()
        })
        .unwrap();

    assert!(!cleaned.folder_removed);
    assert!(dir.0.join("debug").exists());
    assert!(!dir.0.join("keep").exists());
    assert!(!dir.0.join(INDEX_FILE).exists());
}

#[test]
fn a_clean_skips_what_another_jacket_holds() {
    let dir = Scratch::new("clean-busy");
    let other = Index::open(&dir.0).unwrap();
    let _held = other.claim(Kind::Out, "out/host/debug").unwrap();
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 10);

    let cleaned = index.clean(&CleanOptions::default()).unwrap();

    assert_eq!(cleaned.in_use, vec!["out/host/debug".to_string()]);
    assert!(!cleaned.folder_removed);
    assert!(dir.0.join("out/host/debug").exists());
    assert!(!dir.0.join("cache/build/a").exists());
}

#[test]
fn a_clean_by_kind_leaves_the_rest() {
    let dir = Scratch::new("clean-kind");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 10);
    fill(&index, Kind::Out, "out/host/debug", 10);

    let cleaned = index
        .clean(&CleanOptions {
            kinds: Some(vec![Kind::Build]),
            ..CleanOptions::default()
        })
        .unwrap();

    assert_eq!(cleaned.removed.len(), 1);
    assert!(dir.0.join("out/host/debug").exists());
}

#[test]
fn many_processes_worth_of_holders_share_the_index() {
    // Threads with an index each stand in for processes: each holder has its own connection
    // and its own lock file.
    let dir = Scratch::new("many");
    let workers = 8;
    let barrier = Arc::new(Barrier::new(workers));

    std::thread::scope(|scope| {
        for worker in 0..workers {
            let barrier = barrier.clone();
            let root = dir.0.clone();

            scope.spawn(move || {
                // Every worker reaches the barrier, so a failed open fails the test instead of
                // leaving the others waiting.
                let index = Index::open(&root);

                barrier.wait();

                let index = index.unwrap();

                for round in 0..20 {
                    // Half the claims share one entry, half have their own.
                    let path = if round % 2 == 0 {
                        "out/host/debug".to_string()
                    } else {
                        format!("cache/build/{worker}-{round}")
                    };
                    let claim = index.claim(Kind::Build, &path).unwrap();

                    std::fs::write(claim.dir().join(format!("{worker}")), [0u8; 10]).unwrap();
                    drop(claim);
                }

                index.enforce(1000).unwrap();
                index.empty_trash().unwrap();
            });
        }
    });

    let index = Index::open(&dir.0).unwrap();

    assert!(index.total().unwrap() <= 1000);
}

#[test]
fn a_claim_of_a_removed_entry_clears_its_old_files() {
    let dir = Scratch::new("doomed");
    let index = Index::open(&dir.0).unwrap();

    fill(&index, Kind::Build, "cache/build/a", 100);
    drop(index);

    let index = Index::open(&dir.0).unwrap();

    index.enforce(10).unwrap();
    assert!(dir.0.join("cache/build/a/data").exists());

    let claim = index.claim(Kind::Build, "cache/build/a").unwrap();

    assert!(!claim.dir().join("data").exists());
    assert!(claim.dir().is_dir());
    drop(claim);
    // The trash row went with the claim, so no deleter touches the new entry.
    assert!(!index.has_trash().unwrap());
}

#[test]
fn the_reaper_empties_the_trash_and_gives_up_its_role() {
    let dir = Scratch::new("reaper");

    {
        let index = Index::open(&dir.0).unwrap();

        fill(&index, Kind::Build, "cache/build/a", 100);
        fill(&index, Kind::Build, "cache/build/b", 100);
    }
    let index = Index::open(&dir.0).unwrap();

    index.enforce(0).unwrap();
    assert!(index.needs_reaper().unwrap());
    assert_eq!(reaper(&dir.0).unwrap(), 2);
    assert!(!dir.0.join("cache/build/a").exists());
    assert!(!index.needs_reaper().unwrap());
    let role: Option<String> = index
        .conn()
        .query_row("SELECT value FROM meta WHERE key = 'reaper'", [], |r| {
            r.get(0)
        })
        .optional()
        .unwrap();

    assert_eq!(role, None);
}

#[test]
fn a_second_reaper_leaves_the_work_to_the_live_one() {
    let dir = Scratch::new("reaper-busy");

    fill(
        &Index::open(&dir.0).unwrap(),
        Kind::Build,
        "cache/build/a",
        100,
    );
    let first = Index::open(&dir.0).unwrap();

    assert!(first.reaper_role(true).unwrap());
    assert_eq!(first.enforce(0).unwrap().entries, 1);
    // The trash is handled: the deleter's holder is alive.
    assert!(!first.needs_reaper().unwrap());
    assert_eq!(reaper(&dir.0).unwrap(), 0);
    assert!(dir.0.join("cache/build/a").exists());

    // A deleter that died gives the role up with its lock.
    drop(first);
    let index = Index::open(&dir.0).unwrap();

    assert!(index.needs_reaper().unwrap());
}

#[cfg(unix)]
#[test]
fn a_program_started_with_the_lock_keeps_the_claims_until_it_ends() {
    // `jacket run` execs the program; here a child stands in for it. Once this "jacket" has
    // gone (its own handle closed, nothing cleaned up), the child still holds the lock.
    let dir = Scratch::new("exec");
    let mut doomed = Index::open(&dir.0).unwrap();
    let held = doomed.claim(Kind::Out, "out/host/debug").unwrap();

    doomed.keep_across_exec().unwrap();
    let mut program = std::process::Command::new("sleep")
        .arg("0.5")
        .spawn()
        .unwrap();

    std::mem::forget(held);
    drop(doomed.lock.take());
    std::mem::forget(doomed);

    let started = std::time::Instant::now();
    let index = Index::open(&dir.0).unwrap();
    let waited = AtomicBool::new(false);
    let claim = index
        .claim_with(Kind::Out, "out/host/debug", || {
            waited.store(true, Ordering::SeqCst);
        })
        .unwrap();

    assert!(
        waited.load(Ordering::SeqCst),
        "the claim did not wait for the program"
    );
    assert!(started.elapsed() >= Duration::from_millis(300));
    drop(claim);
    program.wait().unwrap();
}

#[test]
fn a_held_entry_is_measured_when_the_index_closes() {
    let dir = Scratch::new("hold");

    {
        let index = Index::open(&dir.0).unwrap();
        let held = index.hold(Kind::Keep, "keep/bench-baselines").unwrap();

        std::fs::write(held.join("main.json"), [0u8; 33]).unwrap();
        // Held: another jacket's clean leaves it alone.
        let other = Index::open(&dir.0).unwrap();
        let cleaned = other
            .clean(&CleanOptions {
                keep: true,
                ..CleanOptions::default()
            })
            .unwrap();

        assert_eq!(cleaned.in_use, vec!["keep/bench-baselines".to_string()]);
    }

    assert_eq!(Index::open(&dir.0).unwrap().total().unwrap(), 33);
}
