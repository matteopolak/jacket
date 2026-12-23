//! Where `jacket doc` gets the browser compiler bundle its Run buttons and playground need.
//!
//! A release archive holds it in `playground/`, beside `jacket` and `stdlib/`, and `jacket doc`
//! finds it there the way `jaic` finds its standard library: next to the real executable, after
//! following links. A build from a checkout of the repository has none beside it and uses the
//! checkout's own bundle (`target/doc-runtime`), building it there when it is missing.
use std::path::{Path, PathBuf};
use std::process::Command;

/// The folder beside the executable that holds the bundle in a release archive.
const INSTALLED: &str = "playground";

/// Where a checkout keeps the bundle it builds, below its root.
const CHECKOUT_BUNDLE: &str = "target/doc-runtime";

/// The script that builds a bundle, below a checkout's root.
const BUILD_SCRIPT: &str = "tools/browser/build_scripting_wasm.py";

/// What a `jacket doc` run asks of the bundle.
pub(super) enum Choice<'a> {
    /// `--no-playground`: none, and the Run buttons say so.
    None,
    /// `--runtime DIR`: a bundle the user built.
    Given(&'a Path),
    /// This installation's own.
    Default,
}

/// Whether the site has a playground, and the folder of the bundle it copies: the one
/// `--runtime` names, none with `--no-playground`, else this jacket's own ([`resolve`]).
/// `--check` writes no site, so it has a playground without getting the bundle: nothing is
/// looked up or built.
pub(super) fn for_site(args: &super::DocArgs) -> Result<(bool, Option<PathBuf>), String> {
    let choice = match (&args.runtime, args.no_playground) {
        (Some(dir), _) => Choice::Given(dir),
        (None, true) => Choice::None,
        (None, false) => Choice::Default,
    };

    if args.check && matches!(choice, Choice::Default) {
        return Ok((true, None));
    }

    let exe = std::env::current_exe()
        .and_then(jaic::canonicalize)
        .map_err(|e| format!("cannot find where jacket is installed: {e}"))?;
    let source =
        jaic::paths::source_stdlib().and_then(|stdlib| stdlib.parent().map(Path::to_path_buf));
    let dir = resolve(
        &choice,
        exe.parent().unwrap_or(Path::new("")),
        source.as_deref(),
        &build_checkout,
    )?;

    Ok((dir.is_some(), dir))
}

/// The folder of the bundle `choice` names, or none for `--no-playground`.
///
/// The default is `playground/` in `installed`, the folder of the real executable. Without one
/// there, a build from a checkout (`source` is its root) uses the checkout's bundle, which
/// `build` makes when it is missing. Anything else is a broken install and an error that says
/// where the files should be.
pub(super) fn resolve(
    choice: &Choice,
    installed: &Path,
    source: Option<&Path>,
    build: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    match choice {
        Choice::None => Ok(None),
        Choice::Given(dir) => Ok(Some((*dir).to_path_buf())),
        Choice::Default => {
            let beside = installed.join(INSTALLED);
            let Err(missing) = super::playground::bundle(&beside) else {
                return Ok(Some(beside));
            };

            match source.filter(|root| root.join(BUILD_SCRIPT).is_file()) {
                Some(root) => checkout(root, build).map(Some),
                None => Err(format!(
                    "the playground is not installed: expected it in {} ({missing})\nhelp: reinstall jacket, or pass `--no-playground` to build the site without it",
                    beside.display()
                )),
            }
        }
    }
}

/// The bundle of the checkout at `root`: `target/doc-runtime`, made with `build` when it is
/// missing.
fn checkout(root: &Path, build: &dyn Fn(&Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let bundle = root.join(CHECKOUT_BUNDLE);

    if super::playground::bundle(&bundle).is_err() {
        build(root)?;
        super::playground::bundle(&bundle)
            .map_err(|e| format!("the checkout's bundle is not complete after building it: {e}"))?;
    }

    Ok(bundle)
}

/// Builds the bundle of the checkout at `root` with its own script, which needs `python3`, the
/// pinned Rust toolchain and its `wasm32-unknown-unknown` target.
fn build_checkout(root: &Path) -> Result<(), String> {
    let python = crate::prerequisite::require(
        &jaic_toolchain::package::Need::Python,
        "python3",
        "jacket doc",
    )?;

    eprintln!(
        "jacket doc: building the playground from this checkout (first run only, several minutes)"
    );
    let status = Command::new(python)
        .arg(BUILD_SCRIPT)
        .args(["--release", "--output", CHECKOUT_BUNDLE])
        .current_dir(root)
        .status()
        .map_err(|e| {
            format!(
                "cannot start {BUILD_SCRIPT}: {}\nhelp: or pass `--no-playground`",
                jaic::io_reason(&e)
            )
        })?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{BUILD_SCRIPT} failed ({status})\nhelp: it needs the pinned Rust toolchain with `rustup target add wasm32-unknown-unknown`; or pass `--no-playground`"
        ))
    }
}

#[cfg(test)]
#[path = "asset_tests.rs"]
mod tests;
