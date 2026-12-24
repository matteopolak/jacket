//! Parsing keeps no pointer into a buffer across the buffer growing: every `realloc` here moves
//! its block and poisons the old one (`jaic_syntax::move_alloc`), so a pointer kept across a
//! growth reads garbage and the parse differs.
use std::alloc::System;
use std::path::Path;
use std::sync::Arc;

use jaic_syntax::ast::{Expr, ExprKind, StmtKind};
use jaic_syntax::move_alloc::{MoveOnRealloc, enable};
use jaic_syntax::parser::{PlatformTarget, parse_file, parse_file_for_target};
use jaic_syntax::source::FileId;

#[global_allocator]
static ALLOCATOR: MoveOnRealloc<System> = MoveOnRealloc(System);

const TARGET: PlatformTarget = PlatformTarget {
    os: "LINUX",
    cpu: "X64",
    architecture: "X64",
};

fn stdlib_files() -> Vec<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut files: Vec<_> = std::fs::read_dir(root.join("Basic"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "jai"))
        .collect();

    assert!(!files.is_empty(), "no `.jai` files in stdlib/Basic");
    files.sort();
    files
}

#[test]
fn library_files_parse_the_same_when_every_realloc_moves() {
    enable();

    for path in stdlib_files() {
        let text: Arc<str> = std::fs::read_to_string(&path).unwrap().into();
        let whole = parse_file(FileId(1), &text).unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
        let deferred = parse_file_for_target(FileId(1), &text, TARGET)
            .unwrap_or_else(|e| panic!("{path:?} deferred: {e:?}"));

        assert_eq!(whole.stmts.len(), deferred.stmts.len(), "{path:?}");

        // Constants and bodies the parser stepped over are parsed when read.
        for stmt in &deferred.stmts {
            if let StmtKind::Decl(decl) = &stmt.kind {
                let value = decl.value.get();

                assert!(
                    decl.value.findings().error.is_none(),
                    "{path:?}: {:?}",
                    decl.value.findings().error
                );

                if let Some(Expr {
                    kind: ExprKind::Proc(lit),
                    ..
                }) = value
                {
                    assert!(lit.body_findings().error.is_none(), "{path:?}");
                }
            }
        }
    }
}
