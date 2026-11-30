//! The `Toolchain` line `jacket build` and `jacket run` print before compiling:
//! `   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin`. The code generator is on
//! jaic's `Backend` line, printed once it is chosen, since a Cranelift build can fall back to LLVM. See
//! `docs/tools/jacket.md#output-style`.
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use jacket_config::profile::Resolved;

use crate::status::{self, Verb};

/// Prints the line for a build jacket starts with `argv`, in the colour jaic's `Backend` and
/// `Linker` lines use, unless `-quiet` or the output rules hide status lines. Prints nothing when
/// `jaic` does not say its version: starting it will report why.
pub(crate) fn print(jaic: &Path, argv: &[OsString], profile: &Resolved) {
    let Some(color) = status::lines(argv) else {
        return;
    };
    let Some(version) = version(jaic) else {
        return;
    };

    status::print(
        Verb::Info,
        "Toolchain",
        &describe(&version, profile, &triple(argv)),
        color,
    );
}

/// `jaic 0.42.0, debug profile, aarch64-apple-darwin`.
fn describe(version: &str, profile: &Resolved, triple: &str) -> String {
    format!("jaic {version}, {} profile, {triple}", profile.name)
}

/// The target of the build: the one `-target` names, else this machine's.
fn triple(argv: &[OsString]) -> String {
    let flags: Vec<&OsString> = argv
        .iter()
        .take_while(|a| *a != "-" && *a != "--")
        .collect();
    let named = flags
        .windows(2)
        .rfind(|pair| pair[0] == "-target")
        .and_then(|pair| pair[1].to_str());

    match named {
        Some(name) => jaic::target::Target::parse(name)
            .map_or_else(|_| name.to_string(), |target| target.to_string()),
        None => jaic::target::Target::host().to_string(),
    }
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

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn profile(name: &str, flags: &[&str]) -> Resolved {
        let base = jacket_config::profile::resolve(&jacket_config::Config::default(), name)
            .expect("built-in profile");

        base.with_flags(flags, &jacket_config::profile::Origin::CommandLine)
    }

    #[test]
    fn the_line_names_the_version_profile_and_target() {
        assert_eq!(
            describe("0.42.0", &profile("debug", &[]), "aarch64-apple-darwin"),
            "jaic 0.42.0, debug profile, aarch64-apple-darwin"
        );
        assert_eq!(
            describe(
                "0.42.0",
                &profile("release", &[]),
                "x86_64-unknown-linux-gnu"
            ),
            "jaic 0.42.0, release profile, x86_64-unknown-linux-gnu"
        );
    }

    #[test]
    fn the_target_is_the_named_one_or_this_machine() {
        let host = jaic::target::Target::host().to_string();

        assert_eq!(
            triple(&os(&["-target", "wasm32-unknown-unknown", "a.jai"])),
            "wasm32-unknown-unknown"
        );
        assert_eq!(triple(&os(&["a.jai"])), host);
        assert_eq!(
            triple(&os(&["a.jai", "--", "-target", "wasm32-unknown-unknown"])),
            host
        );
    }
}
