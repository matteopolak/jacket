//! The `toolchain` row `jacket build` and `jacket run` ask jaic to show under its header, only
//! when the `jaic` they start is not the one released with this jacket (a pinned or overridden
//! toolchain). jaic prints the row itself (`JACKET_TOOLCHAIN`), after its header. See
//! `docs/tools/jacket.md#output-style`.
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// The `JACKET_TOOLCHAIN` entry for the `jaic` at `jaic`, when its version is not jacket's own.
/// `None` when it is, or when `jaic` does not say its version: starting it will report why.
pub(crate) fn env(jaic: &Path) -> Option<(&'static str, OsString)> {
    let version = version(jaic)?;

    note(&version, env!("CARGO_PKG_VERSION"))
        .map(|text| (jacket_config::env::TOOLCHAIN.name, OsString::from(text)))
}

/// What differs: `jaic 0.44.0, not jacket's 0.45.0`.
fn note(jaic: &str, jacket: &str) -> Option<String> {
    (jaic != jacket).then(|| format!("jaic {jaic}, not jacket's {jacket}"))
}

/// `0.42.0` from `jaic -version`.
fn version(jaic: &Path) -> Option<String> {
    let output = Command::new(jaic).arg("-version").output().ok()?;

    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8(output.stdout).ok()?;

    text.trim().strip_prefix("jaic ").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_jaic_that_differs_from_jackets_version_is_noted() {
        assert_eq!(note("0.45.0", "0.45.0"), None);
        assert_eq!(
            note("0.44.0", "0.45.0").as_deref(),
            Some("jaic 0.44.0, not jacket's 0.45.0")
        );
    }
}
