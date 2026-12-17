//! A fixed-seed slice of the workspace work checker (see docs/maintainers/tools/lsp-testing.md). The example
//! `workspace_fuzz` runs the same checker over `examples/`, corpus projects and many seeds.
//!
//! The slice checks W1 to W6: a step re-checks only the programs that read what changed (W1, W2),
//! diagnostics need one program compile, progress moves forward and ends, answers equal a fresh
//! server's, and nothing hangs.
use std::path::Path;

use checker::{Config, Seeded, Source};

use crate::workspace_checker as checker;

#[test]
fn generated_workspaces_stay_consistent() {
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let stdlib = checker::stdlib_copy(&stdlib.canonicalize().unwrap());
    let config = Config {
        steps: 10,
        latency_every: 0,
        ..Config::default()
    };
    let mut problems = Vec::new();

    for seed in 0..2u64 {
        let dir = test_support::TempDir::new("wsfuzz");
        let mut choices = Seeded(seed);

        checker::generate(dir.path(), 3, 2, 1, &mut choices);
        let source = Source {
            copy_of: dir.path().to_path_buf(),
            stdlib: stdlib.clone(),
        };
        let report = checker::run(&source, &config, choices);

        problems.extend(report.failures.iter().map(|f| format!("seed {seed}: {f}")));
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
