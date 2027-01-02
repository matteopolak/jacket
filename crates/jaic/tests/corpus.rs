//! Corpus sweep: `JAIC_CORPUS_ROOT=<repo> JAIC_CORPUS_STAGE=lex|parse cargo test -p jaic --test integration corpus:: -- --ignored --nocapture`.
//! Walks public upstream projects and standard-library sources and reports failures. Upstream sources are
//! untrusted: sweep them only inside the `tools/bench` sandbox.
//!
//! Ours: Jacket's own tooling and the compiler/library contract
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[test]
#[ignore = "sweeps whole corpora; run explicitly"]
fn corpus_sweep() {
    // `JAIC_CORPUS_ROOT` points the sweep at another checkout (the corpora are gitignored).
    let root = jacket_config::env::CORPUS_ROOT.os().map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    );
    let mut files = Vec::new();

    for dir in ["corpus/upstream", "stdlib"] {
        files.extend(jaic::paths::jai_files_under(&root.join(dir), &mut |_| {
            false
        }));
    }

    files.sort();
    let stage = jacket_config::env::CORPUS_STAGE
        .get()
        .unwrap_or_else(|| "parse".into());
    let mut sources = jaic::source::SourceMap::default();
    let mut failures = Vec::new();

    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        let text: Arc<str> = String::from_utf8_lossy(&bytes).into();
        let id = sources.add(path.as_path(), text.clone());
        let result = if stage == "lex" {
            jaic::lexer::lex(id, &text).map(|_| ())
        } else {
            jaic::parser::parse_file(id, &text).map(|_| ())
        };

        if let Err(diagnostic) = result {
            failures.push(diagnostic.render(&sources));
        }
    }

    for failure in &failures {
        eprint!("{failure}");
    }

    eprintln!(
        "{stage}: {} / {} files ok",
        files.len() - failures.len(),
        files.len()
    );
}
