//! Runs the hand-written seeds of the targets whose input is not source text
//! (`fuzz/seeds_raw/<target>/`) through their harness, so `cargo test` exercises them without a
//! sanitizer build.
use std::path::Path;

fn run_seeds(target: &str, run: fn(&[u8])) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../seeds_raw")
        .join(target);
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("the target's seed folder")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();

    paths.sort();
    assert!(!paths.is_empty(), "no seeds in {}", dir.display());

    for path in paths {
        eprintln!("running {}", path.display());
        run(&std::fs::read(&path).expect("read seed"));
    }
}

#[test]
fn program_memory() {
    run_seeds("program_memory", jai_fuzz_harness::program_memory);
}

#[test]
fn dap() {
    run_seeds("dap", jai_fuzz_harness::dap);
}

#[test]
fn introspection() {
    run_seeds("introspection", jai_fuzz_harness::introspection);
}
