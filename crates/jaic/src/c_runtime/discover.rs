//! Finding the Microsoft toolchain on a Windows host without a developer prompt.
//!
//! `jaic` prefers Clang's driver, which locates Visual Studio and the Windows SDK itself.
//! Without one on `PATH`, `link.exe` (or `lld-link`) needs the `LIB` variable that a developer
//! prompt sets. Visual Studio and Windows SDK discovery (`vswhere`, the setup COM API, the
//! registry, the `LIB`/`PATH` values) is the `find-msvc-tools` crate's; this module asks it for
//! `link.exe`, `lib.exe` and `LIB`. It lives here because the interpreter opens import libraries
//! from `LIB`; the rest of linker discovery is `jaic-toolchain`'s (`msvc.rs`).
//! See `docs/targets/windows.md`.

use std::ffi::OsString;
use std::path::PathBuf;

/// The CPU folder name of `cpu` in the MSVC and Windows SDK layouts.
pub fn arch_dir(cpu: crate::target::TargetCpu) -> &'static str {
    match cpu {
        crate::target::TargetCpu::Arm64 => "arm64",
        _ => "x64",
    }
}

/// Whether the Windows SDK's library for the system library `name` has no DLL behind it: a static
/// library of data such as `Uuid.lib`, whose variables are defined in its own objects and are
/// not reached through `__imp_`. Where no such library is found (a cross build, a library the
/// SDK lacks) it is taken to be a DLL's import library.
#[cfg(windows)]
pub fn is_static_data_library(name: &str) -> bool {
    static KNOWN: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());

    let key = name.to_ascii_lowercase();

    if let Ok(known) = KNOWN.lock()
        && let Some((_, answer)) = known.iter().find(|(known, _)| *known == key)
    {
        return *answer;
    }

    let cpu = crate::sema::Options::host().cpu;
    let machine = if cpu == crate::target::TargetCpu::Arm64 {
        0xaa64
    } else {
        0x8664
    };
    let answer = library_dirs(arch_dir(cpu))
        .iter()
        .find_map(|dir| std::fs::read(dir.join(format!("{key}.lib"))).ok())
        .is_some_and(|data| crate::interp::archive_has_no_dll(&data, machine));

    if let Ok(mut known) = KNOWN.lock() {
        known.push((key, answer));
    }

    answer
}

/// See the Windows version: no SDK is read on another host.
#[cfg(not(windows))]
pub fn is_static_data_library(_name: &str) -> bool {
    false
}

fn lib_is_set() -> bool {
    jacket_config::env::LIB.os().is_some_and(|v| !v.is_empty())
}

/// A Microsoft tool found by searching the installation, with the environment to run it with
/// (`LIB`, `PATH`, `INCLUDE`; empty when a developer prompt already set them).
pub struct Tool {
    pub program: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

/// `LIB` for `arch` when the environment does not set it.
pub fn lib_env(arch: &str) -> Option<OsString> {
    if lib_is_set() {
        return None;
    }

    find_tool("link.exe", arch)?
        .env
        .into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("LIB"))
        .map(|(_, value)| value)
}

/// Library directories selected by the same LIB/SDK discovery as native linking.
#[cfg(windows)]
pub(crate) fn library_dirs(arch: &str) -> Vec<PathBuf> {
    let value = jacket_config::env::LIB
        .os()
        .filter(|v| !v.is_empty())
        .or_else(|| lib_env(arch));

    value
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default()
}

/// The process environment as the finder reads it, minus `VCINSTALLDIR` when no
/// `VSCMD_ARG_TGT_ARCH` says which CPU the prompt targets: with only the former, the finder
/// starts the `cl.exe` on `PATH` to learn its target, and a process that compiles nothing is
/// not worth that. The installation is found without it.
struct WithoutCompilerProbe;

/// Whether the finder is told that `name` is unset.
fn hidden(name: &str, target_arch_set: bool) -> bool {
    name == "VCINSTALLDIR" && !target_arch_set
}

impl find_msvc_tools::EnvGetter for WithoutCompilerProbe {
    #[allow(clippy::disallowed_methods)]
    fn get_env(&self, name: &'static str) -> Option<find_msvc_tools::Env> {
        if hidden(name, std::env::var_os("VSCMD_ARG_TGT_ARCH").is_some()) {
            return None;
        }

        std::env::var_os(name).map(find_msvc_tools::Env::Owned)
    }
}

/// Microsoft's `tool` (`link.exe`, `lib.exe`) from a Visual Studio installation, for `arch`.
pub fn find_tool(tool: &str, arch: &str) -> Option<Tool> {
    let found = find_msvc_tools::find_tool_with_env(arch, tool, &WithoutCompilerProbe)?;
    let env = if lib_is_set() {
        Vec::new()
    } else {
        found.env().into_iter().cloned().collect()
    };

    Some(Tool {
        program: found.path().to_path_buf(),
        env,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_marker_is_hidden_only_without_a_target_architecture() {
        assert!(hidden("VCINSTALLDIR", false));
        assert!(!hidden("VCINSTALLDIR", true));
        assert!(!hidden("PATH", false));
    }

    #[test]
    fn cpu_folders_are_named_as_msvc_names_them() {
        assert_eq!(arch_dir(crate::target::TargetCpu::Arm64), "arm64");
        assert_eq!(arch_dir(crate::target::TargetCpu::X64), "x64");
    }
}
