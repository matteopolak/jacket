//! Which tests ran each line, measured on real programs: a unit-test program that runs a batch
//! of tests in one process, and a golden program, natively and interpreted. The module sits
//! beside the programs, so the debug info names it relative to the compile folder. Needs a built
//! `jaic` in the same target directory (`cargo build -p jaic-cli`).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Config, Coverage, Output};
use crate::cli::{CoverageBy, CoverageFormat};

const MODULE: &str = "alpha :: (x: s64) -> s64 {
    return x + 1;
}

beta :: (x: s64) -> s64 {
    y := x * 2;
    return y;
}

gamma :: (x: s64) -> s64 {
    return x - 1;
}

delta :: (x: s64) -> s64 {
    return x * 3;
}
";

const UNIT: &str = "#import \"Extensions/Testing\";
#load \"module.jai\";

one :: (t: *Test) { expect_equal(alpha(1), 2); }
two :: (t: *Test) { expect_equal(beta(2), 4); run(t, \"inner\", inner); }
inner :: (t: *Test) { expect_equal(delta(1), 3); }

main :: () {
    run_tests(.[
        .{ name = \"one\", body = one },
        .{ name = \"two\", body = two },
    ]);
}
";

const GOLDEN: &str = "#import \"Basic\";
#load \"module.jai\";

main :: () {
    assert(alpha(1) == 2);
    assert(gamma(3) == 2);
}
";

/// The `jaic` of this target directory. These tests cannot do without it, so a missing one fails
/// them with the command that builds it.
fn jaic() -> PathBuf {
    let exe = std::env::current_exe().expect("the test binary");
    let name = format!("jaic{}", std::env::consts::EXE_SUFFIX);

    // The profile folder of the target directory, wherever cargo puts test binaries below it.
    exe.ancestors()
        .map(|folder| folder.join(&name))
        .find(|jaic| jaic.is_file())
        .unwrap_or_else(|| {
            panic!(
                "no `jaic` above {}: build it into the same target directory with `cargo build -p jaic-cli`",
                exe.display()
            )
        })
}

fn coverage(jaic: &Path, project: &Path, native: bool) -> Coverage {
    Coverage::new(Config {
        output: Output {
            out: project.join("out.lcov"),
            format: CoverageFormat::Lcov,
            by: CoverageBy::File,
            baseline: None,
            margin: 0.0,
            record: None,
            summary: None,
        },
        dir: project.join("runs"),
        include: vec![jaic::canonicalize(project).unwrap().join("src")],
        exclude: Vec::new(),
        base: project.to_path_buf(),
        jaic: jaic.to_path_buf(),
        stdlib: test_support::repo::stdlib(),
        jaic_flags: Vec::new(),
        native,
    })
    .expect("coverage")
}

/// `jaic` on `file` in `project`, interpreted or built to `program` and run, with `args` after
/// the program's own; the run reports into `run_dir`.
fn run(jaic: &Path, project: &Path, file: &str, interp: bool, args: &[&str], run_dir: &Path) {
    let mut command = Command::new(jaic);
    // As jacket names them: the debug info then has absolute paths.
    let source = jaic::canonicalize(project).unwrap().join("src").join(file);

    command
        .current_dir(project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("JAIC_COVERAGE_FILE", project.join("compile.cov"));

    if interp {
        command
            .arg(&source)
            .args(["-interp", "-quiet", "-coverage", "--"])
            .args(args)
            .env("JAIC_COVERAGE_DIR", run_dir)
            .env_remove("JAIC_COVERAGE_FILE");
        let output = command.output().unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        return;
    }

    let program = project.join(file.replace(".jai", ""));
    let built = command
        .arg(&source)
        .args(["-coverage", "-exe"])
        .arg(&program)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let output = Command::new(&program)
        .args(args)
        .current_dir(project)
        .env("JAIC_COVERAGE_DIR", run_dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The names of the tests that ran each line of `module.jai`, by line.
fn ran(coverage: &Coverage, project: &Path) -> BTreeMap<u32, Vec<String>> {
    coverage.read_programs().expect("read the programs");
    let (names, covered_by) = coverage.attributed();
    let module = jaic::canonicalize(project).unwrap().join("src/module.jai");
    let lines = covered_by
        .get(&module)
        .unwrap_or_else(|| panic!("module.jai is reported: {:?} {names:?}", covered_by.keys()));

    lines
        .iter()
        .map(|(line, tests)| {
            let mut names: Vec<String> = tests.iter().map(|&t| names[t as usize].clone()).collect();

            names.sort();
            (*line, names)
        })
        .collect()
}

fn measure(interp: bool) {
    let jaic = jaic();

    if !interp && test_support::toolchain::require("llvm-dwarfdump").is_none() {
        return;
    }

    let project = test_support::TempDir::new(if interp {
        "cov-by-test-interp"
    } else {
        "cov-by-test-native"
    });

    std::fs::create_dir_all(project.join("src")).unwrap();

    for (name, text) in [
        ("module.jai", MODULE),
        ("unit.jai", UNIT),
        ("golden.jai", GOLDEN),
    ] {
        std::fs::write(project.join("src").join(name), text).unwrap();
    }

    let coverage = coverage(&jaic, &project, !interp);
    let labels: BTreeMap<String, String> = [("one", "one"), ("two", "Unit::two")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let dir = coverage.run_dir();

    // Two tests in one process.
    run(
        &jaic,
        &project,
        "unit.jai",
        interp,
        &["--run", "one", "two"],
        &dir,
    );
    assert_eq!(coverage.collect(&dir, &labels).recorded, 1);

    // A program that is one test.
    let dir = coverage.run_dir();

    run(&jaic, &project, "golden.jai", interp, &[], &dir);
    coverage.collect_once(&dir, Some("tests/golden.jai"));

    let by_line = ran(&coverage, &project);
    let who = |line: u32| by_line.get(&line).cloned().unwrap_or_default();
    let names = ["Unit::two", "Unit::two/inner", "one", "tests/golden.jai"];

    // `alpha` ran in `one` and in the golden program; `beta` only in `two`; `gamma` only in the
    // golden program; `delta` only in the subtest `two/inner`.
    assert_eq!(who(2), [names[2], names[3]], "{by_line:?}");
    assert_eq!(who(6), [names[0]], "{by_line:?}");
    assert_eq!(who(7), [names[0]], "{by_line:?}");
    assert_eq!(who(11), [names[3]], "{by_line:?}");
    assert_eq!(who(15), [names[1]], "{by_line:?}");
    assert!(
        by_line
            .values()
            .flatten()
            .all(|n| names.contains(&n.as_str())),
        "{by_line:?}"
    );
}

#[test]
fn native_lines_say_which_tests_ran_them() {
    if cfg!(windows) {
        test_support::toolchain::skip("native coverage is supported on macOS and Linux hosts only");
        return;
    }

    measure(false);
}

#[test]
fn interpreted_lines_say_which_tests_ran_them() {
    measure(true);
}
