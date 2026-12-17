//! Reading debug info: which lines a block of a `jaic -coverage` program holds. See `mod.rs`.
use std::path::{Path, PathBuf};

pub(super) use jacket_dep::coverage_run::lines::{
    Row, Sites, block_lines, block_sites, parse_line_table,
};

/// The file that holds a program's debug info: the `.dSYM` next to it on macOS.
pub(super) fn debug_file(program: &Path) -> PathBuf {
    let name = program.file_name().unwrap_or_default();
    let mut dsym = program.as_os_str().to_owned();

    dsym.push(".dSYM/Contents/Resources/DWARF");
    let dsym = PathBuf::from(dsym).join(name);

    if dsym.is_file() {
        dsym
    } else {
        program.to_path_buf()
    }
}

/// `llvm-dwarfdump` as the toolchain lookup finds an LLVM program: the LLVM installs jaic knows
/// (`jacket_config::llvm::bin_dirs`, which `LLVM_PREFIX` leads), then `PATH`.
pub(super) fn find_dwarfdump() -> Result<PathBuf, String> {
    crate::toolchain::lookup()
        .llvm_tool("llvm-dwarfdump")
        .ok_or_else(|| {
            format!(
                "{}, or set LLVM_PREFIX",
                crate::prerequisite::missing(
                    &jaic_toolchain::package::Need::Clang,
                    "llvm-dwarfdump",
                    "jacket test --coverage"
                )
            )
        })
}

pub(super) fn line_table(dwarfdump: &Path, debug_file: &Path) -> Result<Vec<Row>, String> {
    let output = std::process::Command::new(dwarfdump)
        .args(["--debug-info", "--recurse-depth=0", "--debug-line"])
        .arg(debug_file)
        .output()
        .map_err(|e| {
            crate::prerequisite::spawn_error(
                &e,
                &jaic_toolchain::package::Need::Clang,
                &dwarfdump.display().to_string(),
                "jacket test --coverage",
            )
        })?;

    if !output.status.success() {
        return Err(format!(
            "`llvm-dwarfdump` failed on {}: {}",
            debug_file.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    Ok(parse_line_table(&String::from_utf8_lossy(&output.stdout)))
}
