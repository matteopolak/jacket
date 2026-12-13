//! The rows and verdict `jacket doc` ends with.
use std::path::Path;
use std::process::ExitCode;

use crate::status::Run;

/// What a documentation build found, for the closing rows.
pub(super) struct Counts {
    pub modules: usize,
    pub items: usize,
    pub procedures: usize,
    pub examples: usize,
}

/// The header, `doc` with `check` when the site is only checked.
pub(super) fn begin(check: bool) -> Run {
    Run::begin(
        "doc",
        if check {
            "check"
        } else {
            ""
        },
    )
}

/// Prints the `modules`, `examples` and (unless `check`) `output` rows and the verdict for
/// `code`, the link check's result, and returns it.
///
/// ```text
/// ❯ doc
///   modules    12 · 340 items (50 procedures)
///   examples   4 programs
///   output     target/out/doc
/// ✓ documented in 3.20 s
/// ```
pub(super) fn finish(
    run: Run,
    counts: &Counts,
    output: Option<&Path>,
    cwd: &Path,
    code: ExitCode,
) -> ExitCode {
    run.row(
        "modules",
        &format!(
            "{} · {} items ({} procedures)",
            counts.modules, counts.items, counts.procedures
        ),
    );
    run.row("examples", &format!("{} programs", counts.examples));

    if let Some(out) = output {
        run.row("output", &crate::shown::path(out, cwd));
    }

    let took = crate::status::seconds(run.seconds());

    if code == ExitCode::SUCCESS {
        run.ok(&format!("documented in {took}"));
    } else {
        run.failed(&format!("documented with broken links after {took}"), 0);
    }

    code
}
