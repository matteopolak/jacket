//! A fixed-seed slice of the workspace work checker (see docs/tools/lsp-fuzzing.md). The example
//! `workspace_fuzz` runs the same checker over `examples/`, corpus projects and many seeds.
//!
//! The slice checks W3 to W6 (diagnostics need one program compile, progress moves forward and
//! ends, answers equal a fresh server's, nothing hangs). W1 and W2, how much a step re-checks, are
//! reported by the example and not enforced here until invalidation is made precise.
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
        scope: false,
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
