//! What `--coverage` records and where its report goes.

use std::path::{Path, PathBuf};

use super::build::Toolchain;
use super::{coverage, discover, watch};
use crate::cli::{CoverageFormat, TestArgs};

/// The report `--coverage` writes without `--coverage-out`, in the output folder's
/// `out/coverage` (`dir`).
fn default_report(dir: &Path, format: CoverageFormat) -> PathBuf {
    dir.join(match format {
        CoverageFormat::Lcov => "lcov.info",
        CoverageFormat::Html => "coverage.html",
    })
}

/// What `--coverage` records and where it goes, or why this run cannot.
pub(super) fn coverage_for(
    args: &TestArgs,
    cross: bool,
    roots: &[discover::Root],
    toolchain: &Toolchain,
    work: &Path,
    project_dir: &Path,
    output: &crate::output::Session,
) -> Result<Option<coverage::Coverage>, String> {
    if !args.coverage {
        return Ok(None);
    }

    let (flags, jaic) = (&toolchain.flags, &toolchain.jaic);

    if cross {
        return Err("`--coverage` records programs that run on this machine; it does not work with another `-os` or `-cpu`".into());
    }

    let out = match args.coverage_out.clone() {
        Some(out) => out,
        None => default_report(
            &output.hold(jacket_output::Kind::Out, "out/coverage")?,
            args.coverage_format,
        ),
    };
    let canonical = |dir: &Path| watch::canonical(dir);
    let include = roots
        .iter()
        .map(|r| canonical(&r.dir))
        .chain(discover::import_folders(flags))
        .chain(args.coverage_include.iter().map(|dir| canonical(dir)));
    let exclude = roots.iter().map(|r| canonical(&r.dir.join("tests")));

    coverage::Coverage::new(coverage::Config {
        output: coverage::Output {
            out,
            format: args.coverage_format,
            by: args.coverage_by,
            baseline: args.coverage_baseline.clone(),
            margin: args.coverage_margin,
            record: args.coverage_record.clone(),
            summary: args.coverage_summary.clone(),
        },
        dir: work.join("coverage"),
        include: coverage::outermost(include),
        exclude: exclude.collect(),
        base: project_dir.to_path_buf(),
        jaic: jaic.clone(),
        stdlib: toolchain.stdlib.clone(),
        jaic_flags: flags.clone(),
        native: !args.interp,
    })
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_is_named_by_its_format() {
        let dir = Path::new("/p/target/out/coverage");

        assert_eq!(
            default_report(dir, CoverageFormat::Lcov),
            Path::new("/p/target/out/coverage/lcov.info")
        );
        assert_eq!(
            default_report(dir, CoverageFormat::Html),
            Path::new("/p/target/out/coverage/coverage.html")
        );
    }
}
