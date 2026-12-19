//! Output that a user can see must not follow symbol numbers, which depend on which parse thread
//! met a spelling first, nor type or procedure ids. Each program is compiled under several
//! `JAIC_SYM_SCRAMBLE`, `JAIC_TYPE_SCRAMBLE` and `JAIC_PROC_SCRAMBLE` seeds and the output
//! compared (`test_support::determinism`).
use std::path::{Path, PathBuf};

use test_support::determinism::assert_stable;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/fixtures/symbol-order").join(name)
}

fn jaic() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_jaic"))
}

/// Checks `program` and requires a failure whose output holds `first`.
fn first_error(program: &Path, first: &str) {
    let output = assert_stable(&jaic(), program, &["-check"]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains(first), "{stderr}");
}

#[test]
fn the_first_reported_overload_set_is_the_first_declared() {
    first_error(&fixture("overloads.jai"), "overloads.jai:4:1: error");
}

#[test]
fn the_first_reported_using_clash_is_the_first_declared() {
    first_error(&fixture("using-clash.jai"), "`zulu` is already declared");
}

#[test]
fn namespace_suggestions_come_in_declaration_order() {
    let output = assert_stable(&jaic(), &fixture("namespaces.jai"), &["-check"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let at = |text: &str| {
        stderr
            .find(text)
            .unwrap_or_else(|| panic!("{text}\n{stderr}"))
    };

    assert!(at("Zed.min") < at("Alpha.min"), "{stderr}");
    assert!(at("Alpha.min") < at("Yak.min"), "{stderr}");
}

#[test]
fn several_errors_read_the_same_under_every_seed() {
    let output = assert_stable(&jaic(), &fixture("many-errors.jai"), &["-check"]);

    assert!(!output.status.success());
}

#[test]
fn the_type_table_lists_records_in_declaration_order_under_every_seed() {
    let program = root().join("stdlib/Compiler/tests/type-table-declaration-order.jai");
    let output = assert_stable(&jaic(), &program, &["-interp"]);

    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
}

#[test]
fn a_metaprogramming_example_checks_the_same_under_every_seed() {
    let program = root().join("examples/metaprogramming/main.jai");
    let output = assert_stable(&jaic(), &program, &["-check"]);

    assert!(output.status.success());
}

#[test]
fn procedure_messages_dumps_and_reports_read_the_same_under_every_seed() {
    let output = assert_stable(&jaic(), &fixture("procedures.jai"), &["-check"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("body traced\n"), "{stdout}");
    assert!(stdout.contains("Dump of traced"), "{stdout}");
    assert!(
        stdout.contains("polymorph pick calls 2 instances 2\n"),
        "{stdout}"
    );
}

/// The `twice` instances in the LLVM IR of `program`, built with `JAIC_PROC_SCRAMBLE=seed`, as
/// (the parameter the definition takes, the name). An instance is told apart by its types.
fn instance_symbols(program: &str, seed: &str) -> Vec<(String, String)> {
    let dir = std::env::temp_dir().join(format!(
        "jaic-instance-names-{}-{seed}-{program}",
        std::process::id()
    ));
    let ir = dir.join("out.ll");

    std::fs::create_dir_all(&dir).unwrap();
    let output = test_support::command::jaic(jaic())
        .arg(fixture(&format!("{program}.jai")))
        .args(["-serial_parse", "-backend", "llvm", "-output_path"])
        .arg(&dir)
        .arg("-emit_ir")
        .arg(&ir)
        .env("JAIC_PROC_SCRAMBLE", seed)
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    let text = std::fs::read_to_string(&ir).unwrap();
    let mut found: Vec<(String, String)> = text
        .lines()
        .filter(|line| line.starts_with("define"))
        .filter_map(|line| {
            let name = line.split('"').nth(1).filter(|n| n.starts_with("twice#"))?;
            let after = line.split_once(name)?.1;

            Some((after.split(')').next()?.to_string(), name.to_string()))
        })
        .collect();

    found.sort();
    found.dedup();
    std::fs::remove_dir_all(&dir).unwrap();
    found
}

#[test]
fn polymorph_instances_are_named_by_their_types_not_by_the_order_they_were_made_in() {
    let base = instance_symbols("instance-names", "0");

    assert_eq!(base.len(), 2, "{base:?}");
    assert_ne!(base[0].1, base[1].1, "{base:?}");
    assert_eq!(instance_symbols("instance-names", "7"), base);
    // The other program makes the same two instances in the other order. Its file has another
    // name, which the key after the instance's own hash includes, so only the hash is compared.
    let hashes = |symbols: &[(String, String)]| -> Vec<(String, String)> {
        symbols
            .iter()
            .map(|(types, name)| (types.clone(), name.split('.').next().unwrap().to_string()))
            .collect()
    };

    assert_eq!(
        hashes(&instance_symbols("instance-names-swapped", "0")),
        hashes(&base)
    );
}

/// The LLVM IR and the executable of `function-keys.jai`, built with `JAIC_PROC_SCRAMBLE=seed`
/// (`None`: without it), which leaves gaps between function numbers. A symbol name, a stack
/// trace hash or a partition that followed the numbers would differ. Every build of one test
/// goes to the same folder (`tag`), because a Mach-O executable's id covers the paths it was
/// linked from.
fn function_output(tag: &str, seed: Option<&str>) -> (Vec<u8>, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("jaic-function-keys-{}-{tag}", std::process::id()));
    let ir = dir.join("out.ll");
    let mut command = test_support::command::jaic(jaic());

    std::fs::create_dir_all(&dir).unwrap();
    command
        .arg(fixture("function-keys.jai"))
        .args(["-serial_parse", "-threads", "1", "-backend", "llvm"])
        .arg("-output_path")
        .arg(&dir)
        .arg("-emit_ir")
        .arg(&ir);

    match seed {
        Some(seed) => command.env("JAIC_PROC_SCRAMBLE", seed),
        None => command.env_remove("JAIC_PROC_SCRAMBLE"),
    };

    let output = command.output().unwrap();

    assert!(output.status.success(), "{output:?}");
    let built = (
        std::fs::read(&ir).unwrap(),
        std::fs::read(dir.join(format!("function-keys{}", std::env::consts::EXE_SUFFIX))).unwrap(),
    );

    std::fs::remove_dir_all(&dir).unwrap();
    built
}

#[test]
fn function_symbols_and_code_do_not_follow_function_numbers() {
    let base = function_output("scramble", None);

    for seed in ["1", "2", "3", "7"] {
        let scrambled = function_output("scramble", Some(seed));

        assert!(
            base.0 == scrambled.0,
            "the LLVM IR differs under JAIC_PROC_SCRAMBLE={seed}"
        );
        assert!(
            base.1 == scrambled.1,
            "the executable differs under JAIC_PROC_SCRAMBLE={seed}"
        );
    }
}

#[test]
fn global_symbols_carry_a_key_and_no_counter() {
    let (ir, _) = function_output("globals", None);
    let ir = String::from_utf8(ir).unwrap();
    let mut names = Vec::new();

    for stem in ["str.", "const."] {
        for (at, _) in ir.match_indices(&format!("@{stem}")) {
            let rest = &ir[at + 1 + stem.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();

            names.push(format!("{stem}{digits}"));
        }
    }

    assert!(!names.is_empty(), "the fixture has a string or a constant");
    assert!(
        names
            .iter()
            .all(|n| n.split('.').nth(1).unwrap().len() == 16),
        "a global is named by a key, not by a count: {names:?}"
    );
}
