//! What the cache keeps on disk is read back by the next run, whole or not at all.
//! Ours: the cache's files between runs
use jaic::sema::unit_cache::disk::{DiskStore, Kind, Written, clear};

fn open(root: &std::path::Path, state: u64, limit: u64) -> DiskStore {
    DiskStore::open(root, 7, "aarch64-macos", state, limit).expect("the folder is made")
}

fn entry<'a>(kind: Kind, key: &'a str, payload: Option<&'a [u8]>) -> Written<'a> {
    Written {
        kind,
        key,
        payload,
    }
}

#[test]
fn entries_written_by_one_run_are_read_by_the_next_and_the_newest_wins() {
    let dir = test_support::TempDir::new("unit-disk-basic");
    let first = open(&dir, 1, 1 << 20);

    assert!(first.is_empty());
    first
        .write(
            &[
                entry(Kind::Body, "a", Some(b"one")),
                entry(Kind::Unit, "a", Some(b"unit")),
                entry(Kind::Run, "gone", None),
            ],
            &[],
        )
        .unwrap();
    first
        .write(&[entry(Kind::Body, "a", Some(b"two"))], &[])
        .unwrap();

    let next = open(&dir, 1, 1 << 20);

    assert_eq!(next.get(Kind::Body, "a"), Some(Some(&b"two"[..])));
    assert_eq!(next.get(Kind::Unit, "a"), Some(Some(&b"unit"[..])));
    // A refusal is kept, and is not a missing entry.
    assert_eq!(next.get(Kind::Run, "gone"), Some(None));
    assert_eq!(next.get(Kind::Run, "never"), None);
    // Another library state is another folder.
    assert!(open(&dir, 2, 1 << 20).is_empty());
}

#[test]
fn many_segments_are_merged_and_nothing_is_lost() {
    let dir = test_support::TempDir::new("unit-disk-merge");
    let store = open(&dir, 1, 1 << 20);

    for n in 0..40 {
        let key = format!("key-{n}");
        let payload = format!("value-{n}");

        store
            .write(&[entry(Kind::Body, &key, Some(payload.as_bytes()))], &[])
            .unwrap();
    }

    let segments = std::fs::read_dir(
        dir.join(format!("{:016x}-aarch64-macos", 7))
            .join(format!("{:016x}", 1)),
    )
    .unwrap()
    .count();

    assert!(segments < 20, "{segments} files");

    let next = open(&dir, 1, 1 << 20);

    for n in 0..40 {
        let payload = format!("value-{n}");

        assert_eq!(
            next.get(Kind::Body, &format!("key-{n}")),
            Some(Some(payload.as_bytes()))
        );
    }
}

#[test]
fn a_file_that_is_not_a_segment_or_ends_early_is_skipped() {
    let dir = test_support::TempDir::new("unit-disk-corrupt");
    let store = open(&dir, 1, 1 << 20);

    store
        .write(&[entry(Kind::Body, "kept", Some(b"yes"))], &[])
        .unwrap();

    let folder = dir
        .join(format!("{:016x}-aarch64-macos", 7))
        .join(format!("{:016x}", 1));

    std::fs::write(folder.join("seg-0000-junk.jcs"), b"not a segment").unwrap();
    std::fs::write(
        folder.join("seg-0001-short.jcs"),
        b"JCSEG\x01\x01\x01\xff\xff\xff\xff",
    )
    .unwrap();

    let next = open(&dir, 1, 1 << 20);

    assert_eq!(next.get(Kind::Body, "kept"), Some(Some(&b"yes"[..])));
    assert_eq!(next.get(Kind::Body, "other"), None);
}

#[test]
fn compiles_writing_at_once_all_leave_their_entries() {
    let dir = test_support::TempDir::new("unit-disk-concurrent");
    let root = dir.to_path_buf();

    std::thread::scope(|scope| {
        for thread in 0..8 {
            let root = root.clone();

            scope.spawn(move || {
                let store = open(&root, 1, 1 << 20);

                for n in 0..10 {
                    let key = format!("t{thread}-{n}");

                    store
                        .write(&[entry(Kind::Body, &key, Some(key.as_bytes()))], &[])
                        .unwrap();
                }
            });
        }
    });

    let next = open(&dir, 1, 1 << 20);

    for thread in 0..8 {
        for n in 0..10 {
            let key = format!("t{thread}-{n}");

            assert_eq!(
                next.get(Kind::Body, &key),
                Some(Some(key.as_bytes())),
                "{key}"
            );
        }
    }
}

#[test]
fn the_folder_stays_under_its_bound_and_clear_removes_it() {
    let dir = test_support::TempDir::new("unit-disk-bound");
    let store = open(&dir, 1, 4096);
    let big = vec![7_u8; 1500];

    for n in 0..10 {
        store
            .write(&[entry(Kind::Body, &format!("big-{n}"), Some(&big))], &[])
            .unwrap();
    }

    let folder = dir
        .join(format!("{:016x}-aarch64-macos", 7))
        .join(format!("{:016x}", 1));
    let total: u64 = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();

    // The newest is always kept, so the bound holds to one segment over.
    assert!(total <= 4096 + 1600, "{total} bytes");

    let next = open(&dir, 1, 4096);

    assert_eq!(
        next.get(Kind::Body, "big-9").map(|v| v.map(<[u8]>::len)),
        Some(Some(1500))
    );

    clear(&dir).unwrap();
    assert!(!dir.exists());
    clear(&dir).unwrap();
}

#[test]
fn a_segment_is_not_used_once_a_library_file_it_was_made_from_has_changed() {
    let dir = test_support::TempDir::new("unit-disk-library");
    let library = dir.join("Basic.jai");

    std::fs::write(&library, "one").unwrap();

    let store = open(&dir, 1, 1 << 20);

    store
        .write(
            &[entry(Kind::Body, "a", Some(b"made from one"))],
            std::slice::from_ref(&library),
        )
        .unwrap();
    assert_eq!(
        open(&dir, 1, 1 << 20).get(Kind::Body, "a"),
        Some(Some(&b"made from one"[..]))
    );

    std::fs::write(&library, "another length").unwrap();

    let after = open(&dir, 1, 1 << 20);

    assert!(after.is_empty());
    assert_eq!(after.get(Kind::Body, "a"), None);
}

#[test]
fn a_rebuilt_compiler_is_another_build_whatever_the_size_and_time_of_its_file() {
    use jaic::sema::unit_cache::disk::content_stamp;

    let dir = test_support::TempDir::new("unit-disk-build");
    let old = dir.join("jaic-old");
    let new = dir.join("jaic-new");

    std::fs::write(&old, vec![1_u8; 3 << 20]).unwrap();

    let mut changed = vec![1_u8; 3 << 20];

    // The same length, the same bytes but one, deep in the file.
    changed[2 << 20] = 2;
    std::fs::write(&new, changed).unwrap();

    // The same time too, as copying a build or a coarse clock gives.
    let time = std::fs::metadata(&old).unwrap().modified().unwrap();

    std::fs::File::options()
        .write(true)
        .open(&new)
        .unwrap()
        .set_modified(time)
        .unwrap();

    assert_eq!(
        std::fs::metadata(&old).unwrap().len(),
        std::fs::metadata(&new).unwrap().len()
    );
    assert_ne!(content_stamp(&old), content_stamp(&new));
    assert_eq!(content_stamp(&old), content_stamp(&old));
    assert_eq!(content_stamp(&dir.join("missing")), None);

    // What one build kept, another build does not read.
    let root = dir.join("cache");
    let (a, b) = (content_stamp(&old).unwrap(), content_stamp(&new).unwrap());
    let first = DiskStore::open(&root, a, "t", 1, 1 << 20).unwrap();

    first
        .write(&[entry(Kind::Body, "x", Some(b"kept"))], &[])
        .unwrap();
    assert_eq!(
        DiskStore::open(&root, a, "t", 1, 1 << 20)
            .unwrap()
            .get(Kind::Body, "x"),
        Some(Some(&b"kept"[..]))
    );
    assert!(
        DiskStore::open(&root, b, "t", 1, 1 << 20)
            .unwrap()
            .is_empty()
    );
}
