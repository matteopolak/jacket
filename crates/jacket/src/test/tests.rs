use jaic::fxhash::HashMap;

use super::partition::keep_part;
use super::partition::{parse, partition, time_part, time_parts};
use super::*;

#[test]
fn a_run_without_a_seed_draws_a_short_one() {
    assert!(random_seed() < 1_000_000_000);
}

pub(super) fn case(name: &str, kind: Kind) -> Case {
    Case {
        name: name.into(),
        local: name.rsplit("::").next().unwrap_or(name).into(),
        kind,
        root: 0,
        file: PathBuf::from("/t.jai"),
        line: 1,
        notes: Vec::new(),
        options: TestOptions::default(),
        run_as: Vec::new(),
        doc: None,
        cases: Vec::new(),
    }
}

#[test]
fn filters_select_tests_and_subtests() {
    let table = case("A::table", Kind::Test);
    let none: [String; 0] = [];

    let one = |name: &str| Some(vec![name.to_string()]);

    assert_eq!(select(&table, &none, false), one("table"));
    assert_eq!(select(&table, &["tab".into()], false), one("table"));
    assert_eq!(select(&table, &["tab".into()], true), None);
    assert_eq!(
        select(&table, &["A::table/two".into()], true),
        one("table/two")
    );
    assert_eq!(
        select(
            &table,
            &[
                "A::table/one".into(),
                "A::table/two".into(),
                "A::table/one".into()
            ],
            true
        ),
        Some(vec!["table/one".to_string(), "table/two".to_string()])
    );
    assert_eq!(select(&table, &["other".into()], false), None);
    let golden = case("A::compile_fail/bad", Kind::CompileFail);

    assert!(select(&golden, &["compile_fail/bad".into()], false).is_some());
}

#[test]
fn paths_among_the_flags_are_resolved_from_the_current_directory() {
    let args = TestArgs {
        path: vec![PathBuf::from("lib")],
        junit: Some(PathBuf::from("out.xml")),
        jaic_args: [
            "-O2",
            "-import_dir",
            "vendor",
            "-emit_ir=x.ll",
            "-add",
            "-output_path",
            "-output_path=out",
            "-os",
            "wasm",
        ]
        .map(String::from)
        .into(),
        ..<TestArgs as clap::Args>::augment_args(clap::Command::new("t"))
            .try_get_matches_from(["t"])
            .map(|m| <TestArgs as clap::FromArgMatches>::from_arg_matches(&m).unwrap())
            .unwrap()
    };
    let resolved = resolve_paths(&args, Path::new("/w"));

    // Windows joins with `\`.
    let cwd = Path::new("/w");
    let slashes: Vec<String> = resolved
        .jaic_args
        .iter()
        .map(|a| a.replace('\\', "/"))
        .collect();

    assert_eq!(resolved.path, [cwd.join("lib")]);
    assert_eq!(resolved.junit, Some(cwd.join("out.xml")));
    assert_eq!(
        slashes,
        [
            "-O2",
            "-import_dir",
            "/w/vendor",
            "-emit_ir=/w/x.ll",
            "-add",
            "-output_path",
            "-output_path=/w/out",
            "-os",
            "wasm"
        ]
    );

    for boundary in ["-", "--", "+Plugin"] {
        let mut bounded = args.clone();

        bounded.jaic_args = [boundary, "-import_dir", "keep-relative"]
            .map(String::from)
            .into();
        assert_eq!(
            resolve_paths(&bounded, Path::new("/w")).jaic_args,
            bounded.jaic_args
        );
    }
}

#[test]
fn time_parts_count_the_reserved_seconds_of_a_part_as_load() {
    let times: HashMap<String, f64> = [("a", 5.0), ("b", 5.0), ("c", 5.0), ("d", 5.0)]
        .into_iter()
        .map(|(name, seconds)| (name.to_string(), seconds))
        .collect();
    let names = ["a", "b", "c", "d"];
    let parts = time_parts(&names, &times, &[100.0, 0.0], 2);
    let in_part = |part: usize| parts.iter().filter(|p| **p == part).count();

    // Part 0 already has more other work than all four tests together, so part 1 takes them.
    assert_eq!(in_part(0), 0);
    assert_eq!(in_part(1), 4);
}

#[test]
fn time_parts_split_the_recorded_time_evenly_and_cover_every_test_once() {
    let times: HashMap<String, f64> = [
        ("slow", 10.0),
        ("mid_a", 4.0),
        ("mid_b", 4.0),
        ("quick_a", 1.0),
        ("quick_b", 1.0),
    ]
    .into_iter()
    .map(|(name, seconds)| (name.to_string(), seconds))
    .collect();
    let names = ["quick_a", "slow", "mid_a", "quick_b", "mid_b", "unrecorded"];
    let parts = time_parts(&names, &times, &[], 2);

    // Each test lands in one part, whatever order the names are listed in.
    assert_eq!(parts.len(), names.len());
    assert!(parts.iter().all(|part| *part < 2));
    let mut reversed = names;

    reversed.reverse();
    let again = time_parts(&reversed, &times, &[], 2);

    for (name, part) in names.iter().zip(&parts) {
        let other = reversed.iter().position(|n| n == name).unwrap();

        assert_eq!(*part, again[other], "{name}");
    }

    // The slow test fills one part alone; the rest share the other (10 against 10 plus the median).
    let load = |part: usize| {
        names
            .iter()
            .zip(&parts)
            .filter(|(_, p)| **p == part)
            .map(|(name, _)| times.get(*name).copied().unwrap_or(4.0))
            .sum::<f64>()
    };

    assert!(
        (load(0) - load(1)).abs() <= 4.0,
        "{} against {}",
        load(0),
        load(1)
    );
    assert_eq!(time_part("time:1/2"), Ok((0, 2)));
    assert!(time_part("time:3/2").is_err());
    assert!(time_part("hash:1/2").is_err());
}

#[test]
fn partitions_cover_every_test_once() {
    let names = ["a", "b", "c", "d", "e"];

    for how in ["hash", "count"] {
        let parts: Vec<_> = (1..=3)
            .map(|k| partition(&format!("{how}:{k}/3")).unwrap())
            .collect();

        for (i, name) in names.iter().enumerate() {
            assert_eq!(
                parts.iter().filter(|p| p(i, name)).count(),
                1,
                "{how} {name}"
            );
        }
    }

    assert!(partition("hash:0/3").is_err());
    assert!(partition("count:4/3").is_err());
    assert!(partition("mod:1/2").is_err());
}

#[test]
fn a_times_file_goes_only_with_a_time_split() {
    let times = std::path::Path::new("times.json");
    let error = parse(Some("time:1/2"), None, &[])
        .err()
        .expect("time needs the file");

    assert!(error.contains("--partition-times"), "{error}");
    let error = parse(Some("hash:1/2"), Some(times), &[])
        .err()
        .expect("hash takes no file");

    assert!(error.contains("only with `time:K/N`"), "{error}");
    let error = parse(None, Some(times), &[])
        .err()
        .expect("no split takes no file");

    assert!(error.contains("only with `time:K/N`"), "{error}");
    assert!(parse(Some("hash:1/2"), None, &[]).is_ok());
}

#[test]
fn a_board_skips_the_cases_that_run_a_host_program() {
    let skip = |kind| case("A::x", kind).board_skip(&[], false);

    assert!(skip(Kind::Golden).is_some());
    assert!(skip(Kind::Test).is_none());
    assert!(skip(Kind::Bench).is_none());
    // A compile-fail test needs no runner, so it is not skipped.
    assert!(skip(Kind::CompileFail).is_none());
    assert!(case("A::x", Kind::Golden).board_skip(&[], true).is_none());
}

#[test]
fn each_root_is_type_checked_whole_by_one_part() {
    let in_file = |name: &str, file: &str| Case {
        file: PathBuf::from(file),
        ..case(name, Kind::Test)
    };
    let selected: Vec<Case> = (0..6)
        .map(|i| {
            in_file(
                &format!("t{i}"),
                if i % 2 == 0 {
                    "/a.jai"
                } else {
                    "/b.jai"
                },
            )
        })
        .collect();

    for how in ["hash", "count"] {
        let mut checked = Vec::new();

        for k in 1..=3 {
            let in_part = partition(&format!("{how}:{k}/3")).unwrap();
            let kept = keep_part(selected.clone(), Some(&in_part), None);

            checked.extend(checked_roots(&selected, &kept));
        }

        checked.sort_unstable();
        assert_eq!(checked, [0], "{how}");
    }
}

#[test]
fn the_flag_and_the_environment_make_the_capabilities_and_the_list_is_split_on_commas() {
    assert_eq!(
        declared_needs(&["gpu".into(), "gpu".into()], &["network".into()]),
        ["gpu"]
    );
    assert_eq!(
        split_needs("display, gpu,,audio_device "),
        ["display", "gpu", "audio_device"]
    );
    assert!(split_needs("").is_empty());
}
