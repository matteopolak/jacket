//! The project output folder (`docs/tools/output-folder.md`): where `jacket build` and `run` put
//! their output, the size limit, and `jacket clean`, with a compiler that records its arguments
//! and writes an executable and an object file where they say.
// Unix only: the stand-in compiler is a shell script, and Windows starts only an `.exe` by the
// name `jaic`.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use test_support::TempDir;

/// A stand-in `jaic`: logs its arguments, then writes `<stem>` (a script that prints `ran`,
/// padded to `$PAD` bytes; `$OWN_OUT` stands in for a build program's own `output_path`, and a
/// `-cache` folder gets a line per run) to `-output_path` and `<stem>.o` to `-intermediate_path`, and reports
/// the executable through `JAIC_REPORT_EXE`.
const COMPILER: &str = r#"#!/bin/sh
for a in "$@"; do printf '%s\n' "$a"; done > "$TARGET_LOG"
out=.; inter=; src=; cache=
while [ $# -gt 0 ]; do
  case "$1" in
    -output_path) out="$2"; shift ;;
    -intermediate_path) inter="$2"; shift ;;
    -cache) cache="$2"; shift ;;
    *.jai) src="$1" ;;
  esac
  shift
done
stem=$(basename "$src" .jai)
# A build program that sets its own output_path.
if [ -n "$OWN_OUT" ]; then out="$OWN_OUT"; fi
if [ -n "$cache" ]; then mkdir -p "$cache"; echo run >> "$cache/runs"; fi
mkdir -p "$out"
printf '#!/bin/sh\necho ran\n#' > "$out/$stem"
head -c "${PAD:-0}" /dev/zero | tr '\0' x >> "$out/$stem"
chmod +x "$out/$stem"
if [ -n "$inter" ]; then mkdir -p "$inter"; printf object > "$inter/$stem.o"; fi
if [ -n "$JAIC_REPORT_EXE" ]; then printf '%s\n' "$out/$stem" > "$JAIC_REPORT_EXE"; fi
"#;

fn project(toml: &str) -> (TempDir, PathBuf) {
    let root = TempDir::new("output-folder");

    std::fs::write(root.join("jacket.toml"), toml).unwrap();
    std::fs::write(root.join("m.jai"), "main :: () {}\n").unwrap();
    let compiler = root.join("jaic");

    test_support::program::write(&compiler, COMPILER);
    let jacket = root.join("jacket");

    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), &jacket);
    (root, jacket)
}

fn jacket(root: &Path, bin: &Path, args: &[&str], env: &[(&str, &str)]) -> (Output, Vec<String>) {
    let log = root.join("args.txt");
    let _ = std::fs::remove_file(&log);
    let output = Command::new(bin)
        .current_dir(root)
        .args(args)
        .env("TARGET_LOG", &log)
        .env_remove("JACKET_TARGET_DIR")
        .env_remove("JACKET_TARGET_MAX_SIZE")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let seen = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();

    (output, seen)
}

/// The value after `flag` among the compiler's arguments.
fn value<'a>(seen: &'a [String], flag: &str) -> Option<&'a str> {
    seen.iter()
        .position(|a| a == flag)
        .map(|i| seen[i + 1].as_str())
}

/// The folders in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });

    names.sort();
    names
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap()
}

#[test]
fn a_build_writes_to_the_project_output_folder() {
    let (root, bin) = project("");
    let (output, seen) = jacket(&root, &bin, &["build", "m.jai"], &[]);

    assert!(output.status.success(), "{output:?}");
    let target = canonical(&root.join("target"));
    let out = value(&seen, "-output_path").unwrap();
    let objects = value(&seen, "-intermediate_path").unwrap();

    assert_eq!(canonical(Path::new(out)), target.join("out/host/debug"));
    assert!(Path::new(objects).starts_with(target.join("cache/build")));
    // What the compiler keeps about the library sits beside the builds' entries.
    let units = Path::new(value(&seen, "-cache").unwrap());

    assert_eq!(canonical(units.parent().unwrap()), target.join("cache"));
    assert_eq!(units.file_name().unwrap(), "units");
    assert!(target.join("out/host/debug/m").is_file());
    assert!(Path::new(objects).join("m.o").is_file());
    assert_eq!(
        std::fs::read_to_string(target.join(".gitignore")).unwrap(),
        "*\n"
    );
    assert!(target.join("CACHEDIR.TAG").is_file());
    assert!(target.join("lock").is_dir());
    // Nothing lands beside the source.
    assert!(!root.join("m").exists());
}

#[test]
fn the_profile_and_platform_name_the_products_folder() {
    let (root, bin) = project("[target.pico]\ntriple = \"thumbv6m-none-eabi\"\n");
    let (_, seen) = jacket(&root, &bin, &["build", "m.jai", "--release"], &[]);

    assert!(
        value(&seen, "-output_path")
            .unwrap()
            .ends_with("target/out/host/release")
    );

    let (_, seen) = jacket(&root, &bin, &["build", "m.jai", "--target", "pico"], &[]);

    assert!(
        value(&seen, "-output_path")
            .unwrap()
            .ends_with("target/out/pico/debug")
    );

    // A profile of the project's own names its folder too.
    std::fs::write(
        root.join("jacket.toml"),
        "[profile.lto]\ninherits = \"release\"\n",
    )
    .unwrap();
    let (_, seen) = jacket(&root, &bin, &["build", "m.jai", "--profile", "lto"], &[]);

    assert!(
        value(&seen, "-output_path")
            .unwrap()
            .ends_with("target/out/host/lto")
    );

    // Each configuration has intermediates of its own.
    assert_eq!(names(&root.join("target/cache/build")).len(), 3);
}

#[test]
fn the_folder_follows_the_file_and_the_variable() {
    let (root, bin) = project("[output]\ndir = \"build-out\"\n");
    let (_, seen) = jacket(&root, &bin, &["build", "m.jai"], &[]);

    assert!(
        value(&seen, "-output_path")
            .unwrap()
            .contains("/build-out/out/host/debug")
    );
    assert!(!root.join("target").exists());

    let elsewhere = TempDir::new("output-folder-elsewhere");
    let (_, seen) = jacket(
        &root,
        &bin,
        &["build", "m.jai"],
        &[("JACKET_TARGET_DIR", elsewhere.to_str().unwrap())],
    );

    assert_eq!(
        canonical(Path::new(value(&seen, "-output_path").unwrap())),
        canonical(&elsewhere.join("out/host/debug"))
    );
}

#[test]
fn an_output_the_arguments_place_is_left_to_them() {
    let (root, bin) = project("");

    for args in [
        &["build", "m.jai", "-output_path", "bin"][..],
        &["build", "m.jai", "-exe", "bin/app"],
        &["check", "m.jai"],
    ] {
        let (output, seen) = jacket(&root, &bin, args, &[]);

        let written: Vec<&String> = seen.iter().filter(|a| *a == "-output_path").collect();
        let expected = usize::from(args.contains(&"-output_path"));

        assert!(output.status.success(), "{args:?}: {output:?}");
        assert_eq!(written.len(), expected, "{args:?}: {seen:?}");
        assert!(
            !seen
                .iter()
                .any(|a| a == "-intermediate_path" || a == "-cache"),
            "{args:?}: {seen:?}"
        );
    }

    assert!(!root.join("target").exists());
}

#[test]
fn a_folder_without_a_project_file_keeps_its_cache_beside_the_entry() {
    let (root, bin) = project("");

    std::fs::remove_file(root.join("jacket.toml")).unwrap();
    std::fs::rename(root.join("m.jai"), root.join("first.jai")).unwrap();

    let (output, seen) = jacket(&root, &bin, &["build"], &[]);

    assert!(output.status.success(), "{output:?}");
    let target = canonical(&root.join("target"));
    let units = Path::new(value(&seen, "-cache").unwrap());

    assert_eq!(canonical(units), target.join("cache/units"));
    assert_eq!(
        canonical(Path::new(value(&seen, "-output_path").unwrap())),
        target.join("out/host/debug")
    );
    assert!(target.join("out/host/debug/first").is_file());
    assert_eq!(
        std::fs::read_to_string(target.join(".gitignore")).unwrap(),
        "*\n"
    );
    assert!(target.join("CACHEDIR.TAG").is_file());
    // Nothing lands beside the source.
    assert!(!root.join("first").exists());

    // The second build is given the same cache, which still holds the first build's entries.
    let (output, seen) = jacket(&root, &bin, &["build"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        canonical(Path::new(value(&seen, "-cache").unwrap())),
        target.join("cache/units")
    );
    assert_eq!(
        std::fs::read_to_string(target.join("cache/units/runs"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[test]
fn a_named_file_puts_the_folder_beside_it() {
    let (root, bin) = project("");

    std::fs::remove_file(root.join("jacket.toml")).unwrap();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::rename(root.join("m.jai"), root.join("sub/m.jai")).unwrap();

    let (output, _) = jacket(&root, &bin, &["build", "sub/m.jai"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(root.join("sub/target/cache/units").is_dir());
    assert!(!root.join("target").exists());
}

#[test]
fn a_plain_folder_leaves_arguments_that_place_the_output_alone() {
    let (root, bin) = project("");

    std::fs::remove_file(root.join("jacket.toml")).unwrap();

    for args in [
        &["check", "m.jai"][..],
        &["build", "m.jai", "-output_path", "bin"],
    ] {
        let (output, seen) = jacket(&root, &bin, args, &[]);

        assert!(output.status.success(), "{args:?}: {output:?}");
        assert!(!seen.iter().any(|a| a == "-cache"), "{args:?}: {seen:?}");
    }

    assert!(!root.join("target").exists());
}

#[test]
fn a_build_program_that_sets_its_own_output_path_still_writes_there() {
    let (root, bin) = project("");

    std::fs::remove_file(root.join("jacket.toml")).unwrap();
    let own = root.join("build_debug");
    let (output, _) = jacket(
        &root,
        &bin,
        &["run", "m.jai"],
        &[("OWN_OUT", own.to_str().unwrap())],
    );

    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n");
    assert!(own.join("m").is_file());
    assert!(root.join("target/cache/units").is_dir());
}

#[test]
fn clean_empties_a_plain_folders_cache() {
    let (root, bin) = project("");

    std::fs::remove_file(root.join("jacket.toml")).unwrap();
    jacket(&root, &bin, &["build", "m.jai"], &[]);
    assert!(root.join("target/cache/units/runs").is_file());

    let (output, _) = jacket(&root, &bin, &["clean"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(!root.join("target").exists());
}

#[test]
fn run_starts_the_program_from_the_output_folder() {
    let (root, bin) = project("");
    let (output, _) = jacket(&root, &bin, &["run", "m.jai"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n");
}

#[test]
fn the_size_limit_evicts_the_least_recently_used_build() {
    let (root, bin) = project("[output]\nmax-size = \"0\"\n");

    // Without a limit, two configurations' builds both stay.
    jacket(
        &root,
        &bin,
        &["build", "m.jai", "-D", "A"],
        &[("PAD", "4000")],
    );
    jacket(
        &root,
        &bin,
        &["build", "m.jai", "-D", "B"],
        &[("PAD", "4000")],
    );
    assert_eq!(names(&root.join("target/cache/build")).len(), 2);

    // A limit below what the folder holds removes the oldest entries; the build that just ran
    // keeps its own. The files go in a detached process, so wait for it.
    let (output, _) = jacket(
        &root,
        &bin,
        &["build", "m.jai", "--release"],
        &[("PAD", "100"), ("JACKET_TARGET_MAX_SIZE", "1 KB")],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("least recently used entr"), "{stderr}");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);

    while root.join("target/out/host/debug").exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // The 4 kB debug products were over the limit on their own; the release build stays.
    assert!(!root.join("target/out/host/debug").exists());
    assert!(root.join("target/out/host/release/m").is_file());
    assert!(names(&root.join("target/cache/build")).len() < 3);
}

#[test]
fn a_bad_size_limit_is_an_error_naming_where_it_came_from() {
    let (root, bin) = project("[output]\nmax-size = \"5 G\"\n");
    let (output, seen) = jacket(&root, &bin, &["build", "m.jai"], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(
        stderr.contains("`[output] max-size` in jacket.toml: `5 G` is not a size"),
        "{stderr}"
    );
    assert!(seen.is_empty(), "the compiler ran: {seen:?}");
}

#[test]
fn clean_reports_sizes_then_removes_the_folder() {
    let (root, bin) = project("");

    jacket(&root, &bin, &["build", "m.jai"], &[("PAD", "2000")]);

    let (output, _) = jacket(&root, &bin, &["clean", "--dry-run"], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{output:?}");
    assert!(stderr.contains("  out "), "{stderr}");
    assert!(stderr.contains("  cache/build "), "{stderr}");
    assert!(stderr.contains("would remove"), "{stderr}");
    assert!(stderr.contains(" from target"), "{stderr}");
    assert!(root.join("target/out/host/debug/m").is_file());

    let (output, _) = jacket(&root, &bin, &["clean"], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{output:?}");
    assert!(stderr.contains("removed "), "{stderr}");
    assert!(!stderr.contains("would remove"), "{stderr}");
    assert!(!root.join("target").exists());

    let (output, _) = jacket(&root, &bin, &["clean"], &[]);

    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no jacket output in target"),
        "{output:?}"
    );
}

#[test]
fn clean_leaves_another_tools_files_in_a_shared_folder() {
    let (root, bin) = project("");

    std::fs::create_dir_all(root.join("target/debug")).unwrap();
    std::fs::write(root.join("target/debug/cargo-thing"), "x").unwrap();
    jacket(&root, &bin, &["build", "m.jai"], &[]);
    jacket(&root, &bin, &["clean"], &[]);

    assert_eq!(
        names(&root.join("target")),
        [".gitignore", "CACHEDIR.TAG", "debug"]
    );
}

#[test]
fn clean_by_kind_keeps_the_rest() {
    let (root, bin) = project("");

    jacket(&root, &bin, &["build", "m.jai"], &[]);
    let (output, _) = jacket(&root, &bin, &["clean", "--kind", "build"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(
        !root
            .join("target/cache/build")
            .read_dir()
            .is_ok_and(|mut d| d.next().is_some())
    );
    assert!(root.join("target/out/host/debug/m").is_file());

    let (output, _) = jacket(&root, &bin, &["clean", "--kind", "bogus"], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains("`--kind bogus` is not a kind of output"),
        "{stderr}"
    );
}

#[test]
fn a_folder_that_holds_the_project_is_refused_and_nothing_is_removed() {
    for dir in [".", "", "..", "sub/.."] {
        let (root, bin) = project(&format!("[output]\ndir = \"{dir}\"\n"));
        let kept = root.join("out/notes.txt");

        std::fs::create_dir_all(root.join("out")).unwrap();
        std::fs::write(&kept, "mine").unwrap();

        for args in [&["build", "m.jai"][..], &["clean"][..]] {
            let (output, seen) = jacket(&root, &bin, args, &[]);
            let errors = String::from_utf8_lossy(&output.stderr);

            assert_eq!(output.status.code(), Some(2), "{dir:?} {args:?}: {errors}");
            assert!(seen.is_empty(), "{seen:?}");
            assert!(errors.contains("holds the project"), "{errors}");
        }

        assert!(kept.is_file());
        assert!(!root.join(".gitignore").exists());
        assert!(!root.join("lock").exists());
    }

    let (root, bin) = project("");
    let (output, _) = jacket(
        &root,
        &bin,
        &["build", "m.jai"],
        &[("JACKET_TARGET_DIR", ".")],
    );
    let errors = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert!(errors.contains("JACKET_TARGET_DIR"), "{errors}");
    assert!(!root.join(".gitignore").exists());
}
