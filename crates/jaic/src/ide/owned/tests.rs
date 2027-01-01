//! The lists of facts by owner: what taking one owner's back leaves.
use super::*;

fn body(n: u32) -> Owner {
    Owner::Body(ProcId(n))
}

impl Located for char {
    fn location(&self) -> Option<Span> {
        None
    }
}

#[test]
fn a_key_many_owners_record_keeps_one_contribution_of_each_in_order() {
    let key = Span {
        file: FileId(0),
        start: 1,
        end: 2,
    };
    let mut notes = Contributions::default();
    let add = |notes: &mut Contributions<Span, u32>, owner, n| {
        notes.record(body(owner), key, n, |old, new| *old += new);
    };

    for owner in 0..200 {
        add(&mut notes, owner, owner);
    }

    // An owner that recorded the key before, early or late, adds to what it had.
    add(&mut notes, 3, 1000);
    add(&mut notes, 199, 1000);

    for owner in (0..200).filter(|owner| owner % 2 == 0) {
        notes.retract(body(owner));
    }

    // A retracted owner starts again, at the end.
    add(&mut notes, 4, 4);
    add(&mut notes, 3, 1);

    let mut expected: Vec<u32> = (0..200).filter(|owner| owner % 2 == 1).collect();

    expected[1] = 1004;
    *expected.last_mut().unwrap() = 1199;
    expected.push(4);
    assert_eq!(
        notes.contributions(&key).copied().collect::<Vec<_>>(),
        expected
    );

    for owner in 0..200 {
        notes.retract(body(owner));
    }

    assert!(notes.is_empty());
}

#[test]
fn a_log_finds_the_facts_of_a_stretch_of_a_file() {
    let at = |file, start| Span {
        file: FileId(file),
        start,
        end: start + 1,
    };
    let mut log = OwnedLog::default();

    for (owner, span) in [
        (1, at(0, 10)),
        (1, at(0, 20)),
        (1, at(1, 15)),
        (2, at(0, 50)),
        (1, at(0, 12)),
    ] {
        log.push(body(owner), span);
    }

    let near = |log: &OwnedLog<Span>, file, within| {
        log.within(FileId(file), within)
            .filter(|s| s.file == FileId(file))
            .map(|s| s.start)
            .collect::<Vec<_>>()
    };

    // The stretches that cannot touch the bytes asked about are skipped, and what is left
    // reads in recording order.
    assert_eq!(near(&log, 0, 0..25), [10, 20, 12]);
    assert_eq!(near(&log, 0, 30..40), Vec::<u32>::new());
    assert_eq!(near(&log, 1, 0..100), [15]);
    assert_eq!(log.within(FileId(0), 40..60).count(), 1);

    // The stretches either side of a retracted owner join, each keeping its own place.
    log.retract(body(2));
    assert_eq!(near(&log, 0, 0..100), [10, 20, 12]);
    assert_eq!(near(&log, 1, 0..100), [15]);

    // A rewrite of one file's stretches moves them, and leaves the other file's facts be.
    log.rewrite(
        &mut (),
        |(), file| file == Some(FileId(0)),
        |(), s| {
            s.file = FileId(1);
            s.start += 100;
            s.end += 100;
        },
    );
    assert_eq!(near(&log, 0, 0..1000), Vec::<u32>::new());
    assert_eq!(near(&log, 1, 0..1000), [110, 120, 15, 112]);
    assert_eq!(near(&log, 1, 100..120), [110, 120, 112]);
}

/// Facts of ten files, each a few bytes long and recorded by an owner of its own, so the
/// log has as many stretches as facts.
fn spread_log(count: u32) -> OwnedLog<Span> {
    let mut log = OwnedLog::default();

    for i in 0..count {
        let start = (i / 10) * 8;

        log.push(
            body(i),
            Span {
                file: FileId(i % 10),
                start,
                end: start + 4,
            },
        );
    }

    log
}

fn touching(log: &OwnedLog<Span>, file: u32, within: Range<u32>) -> Vec<Span> {
    log.within(FileId(file), within.clone())
        .filter(|s| s.file == FileId(file) && s.start <= within.end && within.start <= s.end)
        .copied()
        .collect()
}

#[test]
fn a_long_log_finds_the_facts_at_a_position_by_reading_few() {
    let log = spread_log(20_000);

    for (file, within) in [(3, 0..0), (3, 7..9), (0, 7_990..8_000), (9, 1_000..1_020)] {
        let mut visited = 0;
        let found = log.touching(FileId(file), &within, &mut visited).unwrap();
        let expected: Vec<usize> = (0..log.len())
            .filter(|&at| {
                let s = log[at];

                s.file == FileId(file) && s.start <= within.end && within.start <= s.end
            })
            .collect();

        assert_eq!(found, expected, "file {file}, {within:?}");
        // Two thousand facts are in the file: reading all of them would be the scan this avoids.
        assert!(
            visited < 64,
            "{visited} entries read in file {file} at {within:?}"
        );
    }
}

#[test]
fn a_long_log_follows_the_facts_recorded_and_taken_back_since() {
    let mut log = spread_log(2_000);
    let at = |start| Span {
        file: FileId(1),
        start,
        end: start + 1,
    };

    assert_eq!(touching(&log, 1, 0..3).len(), 1);

    // A fact recorded after the index was made is found with the others, in order.
    log.push(body(5_000), at(1));
    log.push(body(5_001), at(2));
    assert_eq!(touching(&log, 1, 0..3).len(), 3);
    assert_eq!(touching(&log, 1, 0..3)[1..], [at(1), at(2)]);

    // A fact taken back is gone, and the log goes on finding the rest.
    log.retract(body(5_000));
    assert_eq!(touching(&log, 1, 0..3), [log[1], at(2)]);

    // So are the facts of a file rewritten to another place.
    log.rewrite(
        &mut (),
        |(), file| file == Some(FileId(1)),
        |(), s| {
            s.start += 1_000_000;
            s.end += 1_000_000;
        },
    );
    assert_eq!(touching(&log, 1, 0..3), Vec::<Span>::new());
    assert_eq!(touching(&log, 1, 1_000_000..1_000_003).len(), 2);

    log.truncate(10);
    assert_eq!(touching(&log, 1, 1_000_000..1_000_003).len(), 1);
}

#[test]
fn a_log_reads_in_recording_order_and_gives_an_owners_facts_back() {
    let mut log = OwnedLog::default();

    log.push(body(1), 'a');
    log.push(body(1), 'b');
    log.push(body(2), 'c');
    log.push(body(1), 'd');
    log.push(Owner::Top, 'e');
    assert_eq!(&log[..], ['a', 'b', 'c', 'd', 'e']);

    assert_eq!(log.retract(body(1)), ['a', 'b', 'd']);
    assert_eq!(&log[..], ['c', 'e']);
    assert!(!log.has(body(1)));

    // What is recorded after keeps going in order, and truncating drops a tail.
    log.push(body(1), 'f');
    log.push(body(1), 'g');
    assert_eq!(&log[..], ['c', 'e', 'f', 'g']);
    log.truncate(3);
    assert_eq!(&log[..], ['c', 'e', 'f']);
    log.retract(body(1));
    assert_eq!(&log[..], ['c', 'e']);
}

#[test]
fn retracting_an_owner_joins_the_stretches_around_it() {
    let mut log = OwnedLog::default();

    for (owner, item) in [(2, 'a'), (1, 'b'), (2, 'c'), (1, 'd'), (3, 'e'), (1, 'f')] {
        log.push(body(owner), item);
    }

    assert_eq!(log.retract(body(1)), ['b', 'd', 'f']);
    assert_eq!(&log[..], ['a', 'c', 'e']);
    assert_eq!(log.of(body(2)).collect::<Vec<_>>(), [&'a', &'c']);
    assert_eq!(log.count_before(|by| by == body(2), 2), 2);
    assert_eq!(log.count_before(|by| by == body(3), 3), 1);

    // What is recorded next for the last owner joins its stretch.
    log.push(body(3), 'g');
    assert_eq!(log.retract(body(3)), ['e', 'g']);
    assert_eq!(log.retract(body(2)), ['a', 'c']);
    assert!(log.is_empty());
}

#[test]
fn retracting_owners_together_leaves_what_retracting_each_does() {
    let owners = [2, 1, 2, 3, 1, 1, 4, 3, 2, 4, 1];
    let recorded = || {
        let mut log = OwnedLog::default();

        for (item, owner) in ('a'..).zip(owners) {
            log.push(body(owner), item);
        }

        log
    };
    let left = |log: &OwnedLog<char>| {
        (
            log.iter_owned()
                .map(|(by, &item)| (by, item))
                .collect::<Vec<_>>(),
            log.runs
                .iter()
                .map(|run| (run.owner, run.start))
                .collect::<Vec<_>>(),
        )
    };

    // Every set of the four owners.
    for set in 0..16u32 {
        let gone = |by| (1..=4).any(|n| set & (1 << (n - 1)) != 0 && by == body(n));
        let (mut together, mut each) = (recorded(), recorded());
        let mut removed = together.retract_all(gone);
        let mut one_by_one: Vec<char> = (1..=4)
            .filter(|&n| gone(body(n)))
            .flat_map(|n| each.retract(body(n)))
            .collect();

        removed.sort_unstable();
        one_by_one.sort_unstable();
        assert_eq!(removed, one_by_one);
        assert_eq!(left(&together), left(&each), "{set:b}");
    }
}

#[test]
fn a_set_member_stays_while_any_owner_holds_it() {
    let mut set: OwnedSet<u32> = OwnedSet::default();

    set.insert(body(1), 5);
    set.insert(body(2), 5);
    set.insert(body(2), 6);
    assert_eq!(set.len(), 2);

    set.retract(body(1));
    assert!(set.contains(&5) && set.contains(&6));
    set.retract(body(2));
    assert!(set.is_empty());
}

#[test]
fn removing_one_fact_keeps_the_owners_of_the_rest() {
    let mut log = OwnedLog::default();

    for (owner, item) in [(1, 'a'), (2, 'b'), (2, 'c'), (1, 'd')] {
        log.push(body(owner), item);
    }

    assert_eq!(log.remove(1), 'b');
    assert_eq!(log.remove(0), 'a');
    assert_eq!(log.retract(body(2)), vec!['c']);
    assert_eq!(&*log, &['d']);
    assert_eq!(log.retract(body(1)), vec!['d']);
    assert!(log.is_empty());
}

#[test]
fn contributions_are_kept_per_owner_and_retracted_whole() {
    let mut facts: Contributions<u32, u32> = Contributions::default();
    let add = |old: &mut u32, new: u32| *old += new;

    facts.record(body(1), 7, 10, add);
    facts.record(body(2), 7, 20, add);
    facts.record(body(1), 7, 1, add);
    facts.record(body(2), 8, 5, add);
    assert_eq!(
        facts.contributions(&7).copied().collect::<Vec<_>>(),
        [11, 20]
    );
    assert_eq!(facts.len(), 2);

    facts.retract(body(1));
    assert_eq!(facts.contributions(&7).copied().collect::<Vec<_>>(), [20]);
    facts.retract(body(2));
    assert!(facts.is_empty());
    assert!(!facts.has(body(2)));
}

#[test]
fn taking_back_without_a_kept_index_leaves_what_a_kept_one_leaves() {
    let at = |n: u32| Span {
        file: FileId(n % 3),
        start: n,
        end: n + 1,
    };
    let mut kept = Contributions::default();
    let mut asked = Contributions::default();

    asked.index_owners_when_asked();

    for notes in [&mut kept, &mut asked] {
        for n in 0..90 {
            notes.record(body(n % 5), at(n % 40), n, |old, new| *old += new);
        }
    }

    assert!(asked.has(body(1)) && !asked.has(body(7)));

    // The first take-back reads the index out of the table; recording goes on keeping it.
    for notes in [&mut kept, &mut asked] {
        notes.retract(body(1));
        notes.record(body(6), at(3), 1, |old, new| *old += new);
        notes.retract(body(2));
        notes.retract(body(6));
    }

    assert_eq!(kept.len(), asked.len());

    for n in 0..40 {
        assert_eq!(
            kept.contributions(&at(n)).collect::<Vec<_>>(),
            asked.contributions(&at(n)).collect::<Vec<_>>()
        );
    }
}
