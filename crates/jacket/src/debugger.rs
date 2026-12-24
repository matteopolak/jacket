//! `jacket debugger`: where this installation's debugger visualizers are, and the line that
//! loads each one (docs/targets/debugger-visualizers.md).
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::commands::fail;

/// The files a `debugger/` folder must hold.
const FILES: [&str; 4] = ["jai_lldb.py", "jai_gdb.py", "jai_values.py", "jai.natvis"];

pub(crate) fn run() -> ExitCode {
    match folder() {
        Ok(dir) => {
            jaic::stdout::write_or_exit(&instructions(&dir), 1);
            ExitCode::SUCCESS
        }
        Err(error) => fail(error),
    }
}

/// The `debugger/` folder beside the running `jacket` (after following links, as a Homebrew
/// install has them).
fn folder() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .and_then(jaic::canonicalize)
        .map_err(|e| format!("cannot find the running jacket: {e}"))?;
    let dir = exe
        .parent()
        .ok_or("the running jacket has no folder")?
        .join("debugger");

    check(&dir)?;
    Ok(dir)
}

fn check(dir: &Path) -> Result<(), String> {
    let Some(missing) = missing_file(dir) else {
        return Ok(());
    };
    // Cargo puts `jacket` under the checkout's `target/`, without the visualizers.
    let checkout = dir
        .ancestors()
        .map(|ancestor| ancestor.join("editors/debugger"))
        .find(|folder| missing_file(folder).is_none());
    let help = match checkout {
        Some(folder) => format!(
            "this jacket was built with cargo, which puts no visualizers beside it: load them from {}",
            folder.display()
        ),
        None => "a release archive has them in `debugger/`; in a source checkout they are in `editors/debugger/`".to_owned(),
    };

    Err(format!(
        "the debugger visualizers are not beside jacket (no {})\nhelp: {help}",
        dir.join(missing).display()
    ))
}

fn missing_file(dir: &Path) -> Option<&'static str> {
    FILES.into_iter().find(|name| !dir.join(name).is_file())
}

/// What `jacket debugger` prints for the visualizers in `dir`.
fn instructions(dir: &Path) -> String {
    let file = |name: &str| dir.join(name).display().to_string();

    format!(
        "LLDB: add to ~/.lldbinit\n    command script import {}\nGDB: add to ~/.gdbinit\n    source {}\nVisual Studio, WinDbg, cdb: jaic puts the natvis in every PDB; to load it by hand\n    .nvload {}\n",
        file("jai_lldb.py"),
        file("jai_gdb.py"),
        file("jai.natvis"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checked_in_folder_is_complete() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editors/debugger");

        check(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_named() {
        let error = check(Path::new("/nonexistent/debugger")).unwrap_err();

        assert!(error.contains("jai_lldb.py") && error.contains("editors/debugger"));
    }

    #[test]
    fn a_cargo_build_is_told_where_the_checkout_keeps_them() {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = checkout.join("target/debug/debugger");
        let error = check(&dir).unwrap_err().replace('\\', "/");

        assert!(error.contains("built with cargo"), "{error}");
        assert!(error.contains("../../editors/debugger"), "{error}");
    }

    #[test]
    fn instructions_name_each_file() {
        // Windows joins with `\`.
        let text = instructions(Path::new("/opt/jacket/debugger")).replace('\\', "/");

        assert!(text.contains("command script import /opt/jacket/debugger/jai_lldb.py"));
        assert!(text.contains("source /opt/jacket/debugger/jai_gdb.py"));
        assert!(text.contains(".nvload /opt/jacket/debugger/jai.natvis"));
    }
}
