//! Private worker for `tools/lsp/scale_sandbox.py`, never a direct untrusted-input runner.
//! The registered scale test always delegates confinement to the owning bench launcher.
use std::path::PathBuf;

use jai_language_server::{DocumentUri, Limits};

/// What opening Focus must cost, in work done rather than seconds: one compile, kept, that reads
/// about 300 files. The regression this guards compiled the program over and over, so any extra
/// compile or a read of far more files fails on every machine and under any load. The file limit
/// leaves room for the corpus moving to a newer pinned revision.
const COMPILES: (usize, usize) = (1, 1);
const MAX_FILES_READ: usize = 350;

/// Run the unchanged measured case on the launcher's canonical selected inputs.
fn run() {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().expect("expected selected source"));
    let stdlib = PathBuf::from(args.next().expect("expected selected stdlib"));

    assert!(args.next().is_none(), "expected exactly source and stdlib");
    assert!(
        root.is_absolute() && root.is_file(),
        "invalid selected source"
    );
    assert!(
        stdlib.is_absolute() && stdlib.is_dir(),
        "invalid selected stdlib"
    );
    // Missing stdlib grants must fail the harness, not masquerade as expected diagnostics.
    assert!(
        !std::fs::read(stdlib.join("prelude/module.jai"))
            .expect("sandbox grants the selected stdlib spelling")
            .is_empty()
    );
    let text = std::fs::read_to_string(&root).unwrap();
    let mut s = jai_language_server::Session::with_environment(
        Limits::default(),
        test_support::lsp::environment_at(stdlib, None),
    );
    let uri = DocumentUri::from_path(&root.canonicalize().unwrap()).unwrap();

    s.open(uri.clone(), 1, text).unwrap();
    let diagnostics = s.diagnostics(&uri).unwrap();

    assert_ne!(diagnostics, [] as [jai_language_server::Diagnostic; 0]);
    let checked = s.compile_counts();
    let coverage = s
        .semantic_coverage(&uri)
        .unwrap()
        .expect("checked Focus context");

    assert!(
        coverage.source_loaded,
        "the checked context must load the selected source"
    );
    assert_eq!(
        s.compile_counts(),
        checked,
        "coverage must reuse the measured analysis"
    );
    let files_read: usize = s
        .compile_log()
        .iter()
        .map(|record| record.files.len())
        .sum();

    assert_eq!(
        checked, COMPILES,
        "opening the project must compile it once and keep that compile"
    );
    assert!(
        files_read <= MAX_FILES_READ,
        "the compile read {files_read} files, over the limit of {MAX_FILES_READ}"
    );
    eprintln!("scale work: compiles {checked:?}, files read {files_read}");
    eprintln!(
        "Focus coverage: loaded={}, errors={}, references={}, diagnostics={:?}",
        coverage.source_loaded,
        coverage.program_errors,
        coverage.recorded_references,
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
}

fn main() {
    // Match the original test-thread stack policy, including RUST_MIN_STACK when configured.
    std::thread::spawn(run)
        .join()
        .expect("sandboxed scale worker failed");
}
