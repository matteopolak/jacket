use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Barrier};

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

/// Writes `bytes` into the entry and stamps it as last used `age` seconds ago, so the order of
/// use is exact and no test sleeps.
fn fill(folder: &Folder, kind: Kind, path: &str, bytes: usize, age: u64) {
    let claim = folder.claim(kind, path).unwrap();

    std::fs::write(claim.dir().join("data"), vec![0u8; bytes]).unwrap();
    claim.finish();
    set_used(folder, path, age);
}

fn set_used(folder: &Folder, path: &str, age: u64) {
    let file = folder.open_lock(&lock_name(path)).unwrap();

    file.set_modified(SystemTime::now() - Duration::from_secs(age))
        .unwrap();
}

fn files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];

    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            if entry.path().is_dir() {
                stack.push(entry.path());
            } else {
                found.push(
                    entry
                        .path()
                        .strip_prefix(dir_root(&entry.path()))
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }

    found.sort();
    found
}

fn dir_root(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|p| p.join("CACHEDIR.TAG").exists())
        .unwrap()
        .to_path_buf()
}

/// The files of the entries (not the lock files): what eviction counts.
fn data_files(root: &Path) -> Vec<String> {
    files(root)
        .into_iter()
        .filter(|f| !f.starts_with("lock") && f != ".gitignore" && f != "CACHEDIR.TAG")
        .collect()
}

#[test]
fn a_new_folder_is_tagged_and_ignored() {
    let dir = Scratch::new("new");
    let folder = Folder::open(&dir.0).unwrap();

    assert_eq!(
        std::fs::read_to_string(dir.0.join(".gitignore")).unwrap(),
        "*\n"
    );
    assert!(
        std::fs::read_to_string(dir.0.join("CACHEDIR.TAG"))
            .unwrap()
            .starts_with("Signature: 8a477f597d28d172789f06886806bc55")
    );
    assert_eq!(folder.total().unwrap(), 0);
}

#[test]
fn a_user_gitignore_is_left_alone() {
    let dir = Scratch::new("gitignore");

    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join(".gitignore"), "mine\n").unwrap();
    Folder::open(&dir.0).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.0.join(".gitignore")).unwrap(),
        "mine\n"
    );
}

#[test]
fn an_earlier_jackets_index_is_removed() {
    let dir = Scratch::new("legacy");

    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join("jacket.sqlite"), b"old").unwrap();
    Folder::open(&dir.0).unwrap();
    assert!(!dir.0.join("jacket.sqlite").exists());
}

#[test]
fn entry_paths_stay_inside_the_owned_names() {
    let dir = Scratch::new("paths");
    let folder = Folder::open(&dir.0).unwrap();

    for bad in [
        "", "out", "out/", "../x", "out/../x", "trash/x", "lock/x", "other/x", "/abs",
    ] {
        assert!(folder.claim(Kind::Out, bad).is_err(), "{bad}");
    }

    assert!(folder.claim(Kind::Build, "out/host/debug").is_err());
    assert!(folder.claim(Kind::Out, "out/host/debug").is_ok());
}

#[test]
fn sizes_are_the_bytes_of_the_entries_files() {
    let dir = Scratch::new("sizes");
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 3);
    fill(&folder, Kind::Build, "cache/build/b", 50, 2);
    fill(&folder, Kind::Out, "out/host/debug", 7, 1);

    assert_eq!(folder.total().unwrap(), 157);
    assert_eq!(
        folder.usage().unwrap(),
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
fn a_claim_waits_for_another_holder_of_the_same_entry() {
    let dir = Scratch::new("wait");
    let first = Folder::open(&dir.0).unwrap();
    let second = Folder::open(&dir.0).unwrap();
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
    let first = Folder::open(&dir.0).unwrap();
    let second = Folder::open(&dir.0).unwrap();
    let _held = first.claim(Kind::Build, "cache/build/a").unwrap();
    let claim = second
        .claim_with(Kind::Build, "cache/build/b", || panic!("waited"))
        .unwrap();

    drop(claim);
}

#[test]
fn a_dropped_folder_releases_its_entries() {
    let dir = Scratch::new("released");
    let doomed = Folder::open(&dir.0).unwrap();

    doomed.hold(Kind::Out, "out/host/debug").unwrap();
    drop(doomed);

    let folder = Folder::open(&dir.0).unwrap();

    folder
        .claim_with(Kind::Out, "out/host/debug", || {
            panic!("waited for a dead holder")
        })
        .unwrap();
}

#[test]
fn the_cap_evicts_the_oldest_entries_first_to_the_low_water_mark() {
    let dir = Scratch::new("cap");

    {
        let folder = Folder::open(&dir.0).unwrap();

        // Oldest first by age: old (50), baselines (40, never evicted), mid (30), out (20), new (10).
        fill(&folder, Kind::Build, "cache/build/old", 400, 50);
        fill(&folder, Kind::Keep, "keep/bench-baselines", 400, 40);
        fill(&folder, Kind::Build, "cache/build/mid", 400, 30);
        fill(&folder, Kind::Out, "out/host/debug", 400, 20);
        fill(&folder, Kind::Build, "cache/build/new", 400, 10);
    }

    let folder = Folder::open(&dir.0).unwrap();

    // Under the cap: nothing goes.
    assert_eq!(folder.enforce(2000).unwrap().entries, 0);
    assert_eq!(data_files(&dir.0).len(), 5);

    // 2000 > 1500; the goal is 1200, so the two oldest evictable entries go and keep/ stays.
    let removed = folder.enforce(1500).unwrap();

    assert_eq!(
        removed,
        Removed {
            entries: 2,
            bytes: 800,
            total: 1200
        }
    );
    assert_eq!(
        data_files(&dir.0),
        vec![
            "cache/build/new/data",
            "keep/bench-baselines/data",
            "out/host/debug/data",
        ]
    );
    assert_eq!(folder.total().unwrap(), 1200);
    assert!(!dir.0.join("trash").exists());
}

#[test]
fn a_use_makes_an_entry_newer() {
    let dir = Scratch::new("recent");

    {
        let folder = Folder::open(&dir.0).unwrap();

        fill(&folder, Kind::Build, "cache/build/a", 100, 30);
        fill(&folder, Kind::Build, "cache/build/b", 100, 20);
        // `a` is used again: its claim stamps it as the newest.
        folder.claim(Kind::Build, "cache/build/a").unwrap().finish();
    }

    let folder = Folder::open(&dir.0).unwrap();
    let removed = folder.enforce(150).unwrap();

    assert_eq!(removed.entries, 1);
    assert_eq!(data_files(&dir.0), vec!["cache/build/a/data"]);
}

#[test]
fn the_cap_spares_entries_in_use_and_this_process_s_own() {
    let dir = Scratch::new("cap-spare");

    {
        let folder = Folder::open(&dir.0).unwrap();

        fill(&folder, Kind::Build, "cache/build/held", 500, 40);
        fill(&folder, Kind::Build, "cache/build/free", 500, 30);
    }

    let other = Folder::open(&dir.0).unwrap();
    let _held = other.claim(Kind::Build, "cache/build/held").unwrap();
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Out, "out/host/debug", 500, 20);

    let removed = folder.enforce(100).unwrap();

    assert_eq!(removed.entries, 1);
    assert_eq!(removed.total, 1000);
    assert_eq!(
        data_files(&dir.0),
        vec!["cache/build/held/data", "out/host/debug/data"]
    );
}

#[test]
fn scratch_goes_when_empty_and_stays_as_an_entry_otherwise() {
    let dir = Scratch::new("scratch");

    {
        let folder = Folder::open(&dir.0).unwrap();

        assert!(folder.scratch().unwrap().is_dir());
    }
    assert_eq!(std::fs::read_dir(dir.0.join("run")).unwrap().count(), 0);
    assert!(
        std::fs::read_dir(dir.0.join(LOCK_DIR))
            .unwrap()
            .flatten()
            .all(|e| e.file_name() == "folder")
    );
    {
        let folder = Folder::open(&dir.0).unwrap();
        let scratch = folder.scratch().unwrap();

        std::fs::write(scratch.join("kept.txt"), [1u8; 64]).unwrap();
    }

    let folder = Folder::open(&dir.0).unwrap();

    assert_eq!(
        folder.usage().unwrap(),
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
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 2);
    fill(&folder, Kind::Keep, "keep/bench-baselines", 10, 1);

    let cleaned = folder
        .clean(&CleanOptions {
            dry_run: true,
            ..CleanOptions::default()
        })
        .unwrap();

    assert_eq!(
        cleaned.removed,
        vec![("cache/build/a".into(), Kind::Build, 100)]
    );
    assert!(!cleaned.folder_removed);
    assert_eq!(data_files(&dir.0).len(), 2);
}

#[test]
fn a_full_clean_removes_the_folder_when_only_jacket_used_it() {
    let dir = Scratch::new("full");
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 2);
    fill(&folder, Kind::Out, "out/host/debug", 10, 1);

    let cleaned = folder.clean(&CleanOptions::default()).unwrap();

    assert_eq!(cleaned.removed.len(), 2);
    assert!(cleaned.folder_removed);
    assert!(!dir.0.exists());
}

#[test]
fn a_clean_keeps_baselines_and_other_tools_files() {
    let dir = Scratch::new("keeps");
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 2);
    fill(&folder, Kind::Keep, "keep/bench-baselines", 10, 1);
    std::fs::create_dir_all(dir.0.join("debug")).unwrap();
    std::fs::write(dir.0.join("debug/cargo"), b"x").unwrap();

    let cleaned = folder.clean(&CleanOptions::default()).unwrap();

    assert!(!cleaned.folder_removed);
    assert_eq!(
        data_files(&dir.0),
        vec!["debug/cargo", "keep/bench-baselines/data"]
    );

    let cleaned = Folder::open(&dir.0)
        .unwrap()
        .clean(&CleanOptions {
            keep: true,
            ..CleanOptions::default()
        })
        .unwrap();

    assert!(!cleaned.folder_removed);
    assert_eq!(data_files(&dir.0), vec!["debug/cargo"]);
}

#[test]
fn a_clean_skips_what_another_jacket_holds() {
    let dir = Scratch::new("clean-busy");
    let other = Folder::open(&dir.0).unwrap();
    let _held = other.claim(Kind::Out, "out/host/debug").unwrap();

    fill(&other, Kind::Build, "cache/build/a", 10, 1);

    let cleaned = Folder::open(&dir.0)
        .unwrap()
        .clean(&CleanOptions::default())
        .unwrap();

    assert_eq!(cleaned.in_use, vec!["out/host/debug".to_string()]);
    assert_eq!(cleaned.removed.len(), 1);
    assert!(!cleaned.folder_removed);
}

#[test]
fn a_clean_by_kind_leaves_the_rest() {
    let dir = Scratch::new("kind");
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 2);
    fill(&folder, Kind::Out, "out/host/debug", 10, 1);

    let cleaned = folder
        .clean(&CleanOptions {
            kinds: Some(vec![Kind::Build]),
            ..CleanOptions::default()
        })
        .unwrap();

    assert_eq!(cleaned.removed.len(), 1);
    assert_eq!(data_files(&dir.0), vec!["out/host/debug/data"]);
}

#[test]
fn a_claim_of_a_removed_entry_starts_empty() {
    let dir = Scratch::new("reclaim");
    let folder = Folder::open(&dir.0).unwrap();

    fill(&folder, Kind::Build, "cache/build/a", 100, 2);

    let other = Folder::open(&dir.0).unwrap();

    other.enforce(0).unwrap();

    let claim = folder.claim(Kind::Build, "cache/build/a").unwrap();

    assert_eq!(std::fs::read_dir(claim.dir()).unwrap().count(), 0);
}

#[test]
fn writers_of_one_entry_run_one_at_a_time() {
    // Each writer reads a counter file, then writes it back one higher. Without the claim's
    // exclusion, writers would read the same value and the count would fall short.
    const WRITERS: usize = 8;
    const ROUNDS: usize = 10;

    let dir = Scratch::new("writers");
    let barrier = Arc::new(Barrier::new(WRITERS));

    std::thread::scope(|scope| {
        for _ in 0..WRITERS {
            scope.spawn(|| {
                let folder = Folder::open(&dir.0).unwrap();

                barrier.wait();

                for _ in 0..ROUNDS {
                    let claim = folder.claim(Kind::Out, "out/host/debug").unwrap();
                    let file = claim.dir().join("count");
                    let count: usize =
                        std::fs::read_to_string(&file).map_or(0, |t| t.trim().parse().unwrap());

                    std::thread::yield_now();
                    std::fs::write(&file, format!("{}\n", count + 1)).unwrap();
                }
            });
        }
    });

    let text = std::fs::read_to_string(dir.0.join("out/host/debug/count")).unwrap();

    assert_eq!(text.trim().parse::<usize>().unwrap(), WRITERS * ROUNDS);
}

#[test]
fn eviction_during_writes_never_removes_a_claimed_entry() {
    // Writers each own an entry and write files into it while another thread evicts with a
    // cap of 0, which removes everything that is not held. A writer's files all survive its
    // claim, and an unclaimed entry is gone at the end.
    const WRITERS: usize = 6;
    const FILES: usize = 20;

    let dir = Scratch::new("evict-writers");
    let barrier = Arc::new(Barrier::new(WRITERS + 1));
    let stop = AtomicBool::new(false);

    std::thread::scope(|scope| {
        let evictor = scope.spawn(|| {
            let folder = Folder::open(&dir.0).unwrap();

            barrier.wait();

            while !stop.load(Ordering::SeqCst) {
                folder.enforce(0).unwrap();
            }
        });
        let mut writers = Vec::new();

        for id in 0..WRITERS {
            let (dir, barrier) = (&dir, &barrier);

            writers.push(scope.spawn(move || {
                let folder = Folder::open(&dir.0).unwrap();

                barrier.wait();

                for round in 0..5 {
                    let claim = folder
                        .claim(Kind::Build, &format!("cache/build/w{id}"))
                        .unwrap();

                    for file in 0..FILES {
                        std::fs::write(claim.dir().join(format!("{round}-{file}")), [0u8; 10])
                            .unwrap();
                    }

                    // Everything written under this claim is still there, in its bytes.
                    let present = std::fs::read_dir(claim.dir()).unwrap().count();

                    assert!(present >= FILES, "{present} files of {FILES}");
                    assert!(claim.record() >= (FILES * 10) as u64);
                }
            }));
        }

        for writer in writers {
            writer.join().unwrap();
        }

        stop.store(true, Ordering::SeqCst);
        evictor.join().unwrap();
    });

    // Nothing holds an entry now: one more pass empties the folder.
    let folder = Folder::open(&dir.0).unwrap();

    folder.enforce(0).unwrap();
    assert_eq!(data_files(&dir.0), Vec::<String>::new());
    assert_eq!(folder.total().unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn a_program_started_with_the_locks_keeps_the_claims_until_it_ends() {
    // `jacket run` execs the program; here a child stands in for it. Once this "jacket" has
    // gone, the child still holds the lock.
    let dir = Scratch::new("exec");
    let doomed = Folder::open(&dir.0).unwrap();

    doomed.hold(Kind::Out, "out/host/debug").unwrap();
    doomed.keep_across_exec().unwrap();

    let mut program = std::process::Command::new("sleep")
        .arg("0.5")
        .spawn()
        .unwrap();

    drop(doomed);

    let started = std::time::Instant::now();
    let folder = Folder::open(&dir.0).unwrap();
    let waited = AtomicBool::new(false);
    let claim = folder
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
