//! The interpreter's opt-in counters: `-profile`, `-profile_ops`, `-profile_runs` and `-interp -coverage`.
use std::path::Path;

use test_support::TempDir;

#[test]
#[cfg(feature = "llvm")]
fn native_build_coverage_records_compile_time_execution() {
    if cfg!(windows) {
        test_support::toolchain::skip(
            "native `-coverage` is supported on macOS and Linux hosts only",
        );
        return;
    }

    let dir = TempDir::new("cli-native-compile-coverage");
    let source = dir.join("compile.jai");

    std::fs::write(
        &source,
        "compute :: () -> int { return 42; }\nVALUE :: #run compute();\n#import \"Basic\";\nmain :: () { assert(VALUE == 42); }\n",
    )
    .unwrap();
    let coverage = dir.join("compile.cov");
    let output = test_support::jaic!()
        .args(["-backend", "llvm"])
        .arg(&source)
        .arg("-coverage")
        .arg("-exe")
        .arg(dir.join("program"))
        .env("JAIC_COVERAGE_FILE", &coverage)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&coverage).expect("the compiler records its #run execution");
    let (_, own) = text
        .split_once(&format!("file {}\n", source.display()))
        .unwrap();

    assert!(
        own.lines()
            .take_while(|line| !line.starts_with("file "))
            .any(|line| line == "1 1"),
        "{text}"
    );
}

/// A program with a hot loop and a few calls, interpreted with the counters on.
fn counting_program(dir: &Path, name: &str, end: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let source = dir.join(name);

    std::fs::write(
        &source,
        format!(
            "#import \"Basic\";\n\
             square :: (x: int) -> int {{ return x * x; }}\n\
             unused :: () -> int {{ return 99; }}\n\
             main :: () {{\n\
             \x20   total := 0;\n\
             \x20   for 0..49 total += square(it);\n\
             \x20   assert(total == 40425);\n\
             {end}\
             }}\n"
        ),
    )
    .unwrap();
    source
}

/// `-profile` prints the procedures that ran most, with the instruction kinds and op pairs;
/// `-profile_ops` counts the straightened code instead.
#[test]
fn profile_reports_counts_per_procedure() {
    let dir = TempDir::new("cli-profile");
    let source = counting_program(&dir, "profile.jai", "");

    for flag in ["-profile", "-profile_ops"] {
        let output = test_support::jaic!()
            .arg("-interp")
            .arg(flag)
            .arg(&source)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{flag}: {stderr}");
        assert!(stderr.contains("interpreter profile: "), "{flag}: {stderr}");
        assert!(stderr.contains("procedure"), "{flag}: {stderr}");
        let square = stderr
            .lines()
            .find(|line| line.trim_end().ends_with("square"))
            .unwrap_or_else(|| panic!("{flag}: no row for `square`:\n{stderr}"));

        assert!(
            square.split_whitespace().any(|field| field == "50"),
            "{flag}: `square` ran 50 times: {square}"
        );
        assert!(stderr.contains("instructions by kind:"), "{flag}: {stderr}");
        assert!(
            stderr.contains("interpreter ops by kind:"),
            "{flag}: {stderr}"
        );
        assert!(
            stderr.contains("op pairs within blocks:"),
            "{flag}: {stderr}"
        );
    }

    let plain = test_support::jaic!()
        .arg("-interp")
        .arg(&source)
        .output()
        .unwrap();

    assert!(
        !String::from_utf8_lossy(&plain.stderr).contains("interpreter profile"),
        "the counters are opt-in"
    );
}

/// `-interp -coverage` writes how often each line of each file ran, in the format native
/// `-coverage` programs write, including when the program ends the process with `exit`.
#[test]
fn coverage_lists_how_often_each_line_ran() {
    let dir = TempDir::new("cli-coverage");

    for (name, end) in [("returns.jai", ""), ("exits.jai", "    exit(0);\n")] {
        let source = counting_program(&dir, name, end);
        let coverage = dir.join(format!("{name}.cov"));
        let _ = std::fs::remove_file(&coverage);
        let output = test_support::jaic!()
            .arg("-interp")
            .arg("-coverage")
            .arg(&source)
            .env("JAIC_COVERAGE_FILE", &coverage)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = std::fs::read_to_string(&coverage).unwrap();

        assert!(
            text.starts_with("jaic-coverage 2\ninterp\n"),
            "{name}: {text}"
        );
        let (_, own) = text
            .split_once(&format!(
                "file {}\n",
                source.canonicalize().unwrap().display()
            ))
            .or_else(|| text.split_once(&format!("file {}\n", source.display())))
            .unwrap_or_else(|| panic!("{name}: no section for the program:\n{text}"));
        let own: Vec<&str> = own
            .lines()
            .take_while(|l| !l.starts_with("file "))
            .collect();

        // `square` is declared on line 2 and ran 50 times; the loop on line 6 started once.
        assert!(own.contains(&"2 50"), "{name}: {own:?}");
        assert!(own.contains(&"7 1"), "{name}: {own:?}");
        // `unused` on line 3 never ran, so no run of it is counted.
        assert!(
            !own.iter()
                .any(|l| l.starts_with("3 ") && !l.ends_with(" 0")),
            "{name}: {own:?}"
        );
    }
}

/// Without `JAIC_COVERAGE_FILE`, the file in `JAIC_COVERAGE_DIR` is named after the program,
/// wherever its name stands among the flags.
#[test]
fn the_coverage_file_is_named_after_the_program() {
    let dir = TempDir::new("cli-coverage-name");
    let source = counting_program(&dir, "named.jai", "");
    let runs = dir.join("runs");

    std::fs::create_dir_all(&runs).unwrap();
    let output = test_support::jaic!()
        .arg("-interp")
        .arg("-coverage")
        .arg(&source)
        .env("JAIC_COVERAGE_DIR", &runs)
        .env_remove("JAIC_COVERAGE_FILE")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let names: Vec<String> = std::fs::read_dir(&runs)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    assert!(
        names.len() == 1 && names[0].starts_with("named.") && names[0].ends_with(".cov"),
        "{names:?}"
    );
}

/// `-profile_runs` lists the top-level compile-time runs by the steps they ran, with their
/// share and place, and prints nothing unless asked.
#[test]
fn profile_runs_lists_compile_time_runs_by_cost() {
    let dir = TempDir::new("cli-profile-runs");
    let source = dir.join("runs.jai");

    std::fs::write(
        &source,
        "count :: (n: int) -> int {\n\
         \x20   total := 0;\n\
         \x20   for 0..n { total += it; }\n\
         \x20   return total;\n\
         }\n\
         #run count(10);\n\
         #run count(30000);\n\
         #run count(10000);\n\
         main :: () {}\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .args(["-check", "-profile_runs"])
        .arg(&source)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("compile-time runs: "), "{stderr}");
    let rows: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("runs.jai:"))
        .collect();

    assert_eq!(rows.len(), 3, "{stderr}");

    // Costliest first: the 30000 loop (line 7), then 10000 (line 8), then 10 (line 6).
    for (row, line) in rows.iter().zip([7, 8, 6]) {
        assert!(row.contains(&format!("runs.jai:{line}:")), "{row}");
    }

    assert!(rows[0].trim_start().starts_with('7'), "{}", rows[0]);
    assert!(
        rows[0].contains('%') && rows[0].contains(" ms"),
        "{}",
        rows[0]
    );
    let plain = test_support::jaic!()
        .arg("-check")
        .arg(&source)
        .output()
        .unwrap();

    assert!(
        !String::from_utf8_lossy(&plain.stderr).contains("compile-time runs"),
        "the cost table is opt-in"
    );
}

/// The standard library's own runs are one summary line after the program's rows, not rows of
/// their own mixed in with them.
#[test]
fn profile_runs_summarizes_the_standard_librarys_runs() {
    let dir = TempDir::new("cli-profile-runs-library");
    let source = dir.join("mine.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         #run print(\"%\\n\", 1);\n\
         main :: () { print(\"%\\n\", 2); }\n",
    )
    .unwrap();
    let output = test_support::jaic!()
        .args(["-check", "-profile_runs"])
        .arg(&source)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    let table: Vec<&str> = stderr
        .lines()
        .skip_while(|line| !line.starts_with("compile-time runs: "))
        .collect();

    assert!(
        table.iter().any(|line| line.contains("mine.jai:2:")),
        "{stderr}"
    );
    assert!(
        table.iter().all(|line| !line.contains("stdlib/")),
        "no row names a library file: {stderr}"
    );
    let last = table.last().unwrap();

    assert!(
        last.contains("standard library (") && last.contains(" runs)"),
        "{stderr}"
    );
}

/// The tables the digest and deflate modules compute at compile time cost a bounded number of interpreter
/// instructions: a program that hashes and compresses once took 30.2 million (the SHA-2 constants by big-number
/// multiplication of every limb, the distance symbols by every distance), 14.0 million now.
#[test]
fn the_compile_time_tables_of_digest_and_deflate_run_within_budget() {
    let dir = TempDir::new("cli-profile-tables");
    let source = dir.join("tables.jai");

    std::fs::write(
        &source,
        r#"#import "Basic";
#import "Extensions/Digest";
#import "Extensions/Deflate";

main :: () {
    text := "hello hello hello hello";
    a := digest(.SHA512, text);
    b := digest(.SHA384, text);
    c := digest(.SHA256, text);
    d := digest(.SHA224, text);
    packed := deflate(xx text);

    print("% % % % %\n", a.bytes[0], b.bytes[0], c.bytes[0], d.bytes[0], packed.count);
}
"#,
    )
    .unwrap();

    let output = test_support::jaic!()
        .args([source.to_str().unwrap(), "-check", "-profile", "-no_color"])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");

    let instructions: u64 = stderr
        .lines()
        .find_map(|line| line.strip_prefix("interpreter profile: "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("no interpreter profile in {stderr}"));

    println!("{instructions} interpreter instructions");
    assert!(
        instructions < 20_000_000,
        "{instructions} interpreter instructions"
    );
}

/// The SHA block procedures are what an interpreted hash spends its time in (the Monte Carlo tests of
/// `Digest` run a million blocks), so each costs a bounded number of interpreter
/// instructions and makes no call per rotation. SHA-256 took 20,600 instructions a block of its own and
/// SHA-512 28,300, each with a call for every rotation; they take 14,400 and 20,600 now, SHA-1 11,000.
#[test]
fn the_sha_blocks_run_within_an_instruction_budget_each() {
    let dir = TempDir::new("cli-profile-sha-blocks");
    let source = dir.join("blocks.jai");

    std::fs::write(
        &source,
        r#"#import "Basic";
#import "Extensions/Digest";

main :: () {
    storage: [128] u8;
    message: [] u8 = storage;

    for 0..99 {
        a := digest(.SHA1, message);
        b := digest(.SHA256, message);
        c := digest(.SHA512, message);

        message[0] = a.bytes[0] ^ b.bytes[0] ^ c.bytes[0];
    }

    print("ok\n");
}
"#,
    )
    .unwrap();

    let output = test_support::jaic!()
        .args([source.to_str().unwrap(), "-interp", "-profile", "-no_color"])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");

    // The row of a procedure: its instructions and its calls.
    let row = |name: &str| -> Option<(u64, u64)> {
        let fields: Vec<&str> = stderr
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .find(|fields| fields.len() == 5 && fields[4] == name)?;

        Some((fields[1].parse().ok()?, fields[3].parse().ok()?))
    };

    for (name, budget) in [
        ("sha1_block", 12_000),
        ("sha256_block", 16_000),
        ("sha512_block", 22_000),
    ] {
        let (instructions, calls) =
            row(name).unwrap_or_else(|| panic!("no row for {name}:\n{stderr}"));
        let each = instructions / calls;

        println!("{name}: {each} interpreter instructions a block");
        assert!(
            each < budget,
            "{name}: {each} interpreter instructions a block"
        );
    }

    assert!(
        !stderr.lines().any(|line| line
            .split_whitespace()
            .last()
            .is_some_and(|name| name.starts_with("rotate_"))),
        "a block calls a procedure for each rotation:\n{stderr}"
    );
}

/// `s128` and `u128` operations run as ops of their own that read and write the two words in place, not through
/// the generic path that fetched each number into a list and returned another.
#[test]
fn wide_integer_operations_run_as_ops_of_their_own() {
    let dir = TempDir::new("cli-profile-wide-integers");
    let source = dir.join("wide.jai");

    std::fs::write(
        &source,
        r#"#import "Basic";

main :: () {
    total: u128;
    x: u128 = 0x1234_5678_9abc_def0_1234_5678_9abc_def1;

    for 1..200 {
        total += x + (cast(u128) it);
        // Where the toolchain lacks the 128-bit routines (Windows), multiplication and shifts are
        // calls into `Runtime_Support`, not operations of their own.
        #if OS != .WINDOWS { total += x * (cast(u128) it) + (x >> 7); }
        if total < x total += 1;
    }

    print("%\n", cast,trunc(u64) total);
}
"#,
    )
    .unwrap();

    let output = test_support::jaic!()
        .args([
            "-interp",
            source.to_str().unwrap(),
            "-profile_ops",
            "-no_color",
        ])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");

    let kinds = stderr
        .lines()
        .find(|line| line.contains("interpreter ops by kind:"))
        .unwrap_or_else(|| panic!("no op kinds in {stderr}"));


    // What stays on the generic path is the `print` at the end, not the loop's 128-bit operations.
    let share = |name: &str| -> f64 {
        let word = format!(" {name} ");

        kinds.split_once(&word).map_or(0.0, |(_, rest)| {
            rest.split('%').next().unwrap().parse().unwrap()
        })
    };

    assert!(share("WideInt") > 10.0 && share("Ir") < 1.0, "{kinds}");
}

/// `-timings_raw`'s `interp` and `total`, in seconds, for a check of `program.jai` in `dir`.
fn interp_and_total(dir: &Path, program: &str) -> (f64, f64) {
    let source = dir.join("program.jai");

    std::fs::write(&source, program).unwrap();
    let output = test_support::jaic!()
        .arg(&source)
        .args(["-check", "-timings_raw"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    let seconds = |phase: &str| {
        stderr
            .lines()
            .find_map(|line| line.strip_prefix(&format!("jaic-timing: {phase} ")))
            .and_then(|rest| rest.split(' ').next()?.parse::<f64>().ok())
            .unwrap_or_else(|| panic!("no {phase} in {stderr}"))
    };

    (seconds("interp"), seconds("total"))
}

#[test]
fn the_time_of_a_run_that_waited_for_a_body_includes_what_it_did_after() {
    let dir = TempDir::new("cli-spent-waited");
    let program = |before: &str| {
        format!(
            "#import \"Basic\";\n\
             late :: () -> int {{ return 1; }}\n\
             spin :: () -> int {{ x := 1; for 1..3_000_000 x = x * 31 + it; return x; }}\n\
             #run {{ {before} assert(spin() != 0); }}\n\
             main :: () {{}}\n"
        )
    };
    let (direct, _) = interp_and_total(&dir, &program(""));
    // The body of a procedure called through a value is compiled when the call reaches it.
    let (waited, _) = interp_and_total(&dir, &program("p := late; assert(p() == 1);"));

    // Both run the same long loop. Only the instant before the wait would be far less.
    assert!(waited > direct / 5.0, "{waited} against {direct}");
}

#[test]
fn the_time_of_compile_time_code_leaves_out_the_workspace_it_waits_for() {
    let dir = TempDir::new("cli-spent-workspace");
    let mut inner = String::from("main :: () {}\n");

    for i in 0..4000 {
        inner.push_str(&format!(
            "p{i} :: (a: int) -> int {{ b := a * {i}; return b + a; }}\n"
        ));
    }

    std::fs::write(dir.join("inner.jai"), inner).unwrap();
    let (interp, total) = interp_and_total(
        &dir,
        "#import \"Compiler\";\n\
         #run {\n\
             w := compiler_create_workspace(\"inner\");\n\
             options := get_build_options();\n\
             options.output_type = .NO_OUTPUT;\n\
             set_build_options(options, w);\n\
             compiler_begin_intercept(w);\n\
             add_build_file(\"inner.jai\", w);\n\
             while true { m := compiler_wait_for_message(); if m.kind == .COMPLETE break; }\n\
             compiler_end_intercept(w);\n\
         }\n\
         main :: () {}\n",
    );

    // Checking the procedures of the workspace is nearly all there is to do.
    assert!(interp < total / 2.0, "{interp} of {total}");
}
