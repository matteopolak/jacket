//! Finding and starting `lldb-dap`, which jacket uses but does not ship.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use jacket_config::env;

/// The first LLDB whose `lldb-dap` can read memory.
const OLDEST: u32 = 20;

/// How to get an `lldb-dap` that works.
pub(crate) const INSTALL: &str = "note: install LLDB 20 or newer (Debian and Ubuntu: \
    `apt install lldb-20`; Fedora: `dnf install lldb`; macOS: `xcode-select --install`), \
    or set JACKET_LLDB_DAP to its path";

/// `lldb-dap` in `dirs`, else the newest `lldb-dap-N` there with N at least `oldest`.
fn in_dirs(dirs: &[PathBuf], oldest: u32) -> Option<PathBuf> {
    let suffix = std::env::consts::EXE_SUFFIX;
    let plain = format!("lldb-dap{suffix}");

    if let Some(found) = dirs.iter().map(|d| d.join(&plain)).find(|p| p.is_file()) {
        return Some(found);
    }

    let version = |name: &str| {
        name.strip_suffix(suffix)?
            .strip_prefix("lldb-dap-")?
            .parse::<u32>()
            .ok()
    };

    dirs.iter()
        .filter_map(|d| d.read_dir().ok())
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;

            Some((version(entry.file_name().to_str()?)?, entry.path()))
        })
        .filter(|&(version, _)| version >= oldest)
        .max_by_key(|&(version, _)| version)
        .map(|(_, path)| path)
}

/// The `lldb-dap` to start: `named` (the value of `JACKET_LLDB_DAP`), else one on `path`, else
/// one of the LLVM installs, else the one of Xcode.
fn find_in(named: Option<OsString>, path: Option<OsString>) -> Result<PathBuf, String> {
    if let Some(named) = named.filter(|n| !n.is_empty()) {
        let named = PathBuf::from(named);

        return if named.is_file() {
            Ok(named)
        } else {
            Err(format!(
                "{} names `{}`, which is not a file",
                env::LLDB_DAP.name,
                named.display()
            ))
        };
    }

    let dirs: Vec<PathBuf> = path.iter().flat_map(std::env::split_paths).collect();

    // One that is too old is taken last, so that the message can say it is too old.
    in_dirs(&dirs, OLDEST)
        .or_else(|| in_dirs(&jacket_config::llvm::bin_dirs(None), OLDEST))
        .or_else(xcode)
        .or_else(|| in_dirs(&dirs, 0))
        .ok_or_else(|| format!("`lldb-dap` is needed to debug and was not found\n{INSTALL}"))
}

fn xcode() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }

    let found = Command::new("xcrun")
        .args(["-f", "lldb-dap"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let path = Path::new(String::from_utf8(found.stdout).ok()?.trim()).to_path_buf();

    path.is_file().then_some(path)
}

/// The `lldb-dap` of this machine.
///
/// # Errors
/// What to install, when there is none.
pub fn find() -> Result<PathBuf, String> {
    find_in(env::LLDB_DAP.os(), env::PATH.os())
}

/// Starts `adapter` with its streams piped.
///
/// # Errors
/// It cannot be started.
pub fn start(adapter: &Path) -> Result<Child, String> {
    Command::new(adapter)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start `{}`: {e}", adapter.display()))
}

#[cfg(test)]
mod tests {
    use test_support::TempDir;

    use super::*;

    #[test]
    fn a_plain_name_wins_and_versions_compare_as_numbers() {
        let dir = TempDir::new("lldb-dap-find");
        let file = |name: &str| {
            let path = dir
                .path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));

            std::fs::write(&path, "").unwrap();
            path
        };
        let dirs = [dir.path().to_path_buf()];

        file("lldb-dap-9");

        let newest = file("lldb-dap-23");

        assert_eq!(in_dirs(&dirs, OLDEST), Some(newest));
        assert_eq!(in_dirs(&dirs, 24), None);

        let plain = file("lldb-dap");

        assert_eq!(in_dirs(&dirs, OLDEST), Some(plain));
    }

    #[test]
    fn an_override_that_is_no_file_is_an_error_not_a_search() {
        let message = find_in(Some("/no/such/lldb-dap".into()), None).unwrap_err();

        assert!(message.contains("JACKET_LLDB_DAP names"), "{message}");
    }
}
