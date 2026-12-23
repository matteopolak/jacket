//! Linking WebAssembly modules with `wasm-ld` (see `docs/targets/wasm-target.md`).
//!
//! A module has 32-bit memory (`wasm32`) or Memory64 (`wasm64`), as the target says. A
//! foreign procedure the program does not define becomes an import (`lower.rs` names its
//! module), so the link needs no `--allow-undefined`; anything else left undefined, such as a
//! compiler-rt helper, is a link error.
use std::path::{Path, PathBuf};

use jaic::ir::Library;
use jaic_toolchain::Overrides;
use jaic_toolchain::linker::find_linker;

use crate::toolchain::{command, lookup};

/// Stack reserved below the data (`--stack-first`): the 8 MiB native programs get. An overflow
/// then runs off the bottom of memory and traps instead of overwriting globals.
const STACK_SIZE: u64 = 8 << 20;

/// The libraries `tools/bindings/sources.json` builds from source. A wasm program links each from an archive: no
/// page or WASI runtime provides one as a host import.
pub(crate) const BUILT_FROM_SOURCE: &[&str] = &[
    "SDL2",
    "binding_callback_context",
    "freetype",
    "harfbuzz",
    "imgui",
    "jai_audio_output",
    "lz4",
    "mbedtls",
    "meshoptimizer",
    "mimalloc",
    "mojoshader",
    "pl_mpeg",
    "portable_clipboard",
    "rpmalloc",
    "rpmalloc2",
    "stb_image",
    "stb_image_resize",
    "stb_image_write",
    "stb_vorbis",
    "xxhash070",
];

/// Those of [`BUILT_FROM_SOURCE`] with a WebAssembly build.
const WITH_WASM_BUILD: &[&str] = &["freetype", "harfbuzz"];

/// How a wasm module is linked.
pub struct WasmLink<'a> {
    pub objects: &'a [PathBuf],
    /// Memory64 (`wasm64`) rather than 32-bit memory.
    pub memory64: bool,
    pub libraries: &'a [Library],
    /// Where third-party archives built for this wasm target are (`native-libs/wasm-wasm32`).
    pub library_dirs: &'a [PathBuf],
    pub output: &'a Path,
    /// Whether the program defines `_start` (a WASI command, as `Wasi_Runtime` provides).
    /// Without one the module is a library (`--no-entry`) the host calls through its exports.
    pub has_start: bool,
    /// Drop DWARF from the module.
    pub strip_debug: bool,
    /// `additional_linker_arguments`, after jaic's own, so they can override them.
    pub extra_args: &'a [std::ffi::OsString],
}

/// Link wasm objects into a module with `wasm-ld`.
pub fn link_wasm(link: &WasmLink) -> Result<(), String> {
    let target = jaic::target::Target::parse(if link.memory64 {
        "wasm64-unknown-unknown"
    } else {
        "wasm32-unknown-unknown"
    })?;
    let lookup = lookup()?;
    let wasm_ld = find_linker(&lookup, Some(target), &Overrides::from_env())
        .map_err(|missing| missing.to_string())?;

    crate::toolchain::report("Linker", &wasm_ld, &lookup, Some(target));
    let mut cmd = command(&wasm_ld);

    cmd.arg(if link.memory64 {
        "-mwasm64"
    } else {
        "-mwasm32"
    })
    .args(link.objects)
    .arg("-o")
    .arg(link.output);

    if !link.has_start {
        cmd.arg("--no-entry");
    }

    cmd.arg("--stack-first")
        .arg("-z")
        .arg(format!("stack-size={STACK_SIZE}"));

    if link.strip_debug {
        cmd.arg("--strip-debug");
    }

    // A library beside its module, else one built for this target. Any other (the WASI calls,
    // the page's host procedures) is imported by name and has no archive.
    for lib in link.libraries {
        if let Some(path) = crate::linker::static_library_file(lib)
            .or_else(|| built_archive(lib, link.library_dirs))
        {
            cmd.arg(path);
        } else if let Some(problem) = missing_archive(lib, link) {
            return Err(problem);
        }
    }

    cmd.args(link.extra_args);
    let out =
        crate::linker::run_captured(&mut cmd).map_err(|e| crate::linker_not_run(&wasm_ld, &e))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(crate::link_failure(&wasm_ld.program, &out))
    }
}

/// Why a library with no archive cannot be an import: it is one jacket builds from source. `None` for any other,
/// and when the linker arguments name it, which then supply it.
fn missing_archive(lib: &Library, link: &WasmLink) -> Option<String> {
    let name = bare_name(lib)?;

    if !BUILT_FROM_SOURCE.contains(&name.as_str()) {
        return None;
    }

    let supplied = [format!("-l{name}"), format!("lib{name}.a")];

    if link.extra_args.iter().any(|arg| {
        Path::new(arg)
            .file_name()
            .is_some_and(|file| supplied.iter().any(|s| file == s.as_str()))
    }) {
        return None;
    }

    let width = if link.memory64 {
        "wasm64"
    } else {
        "wasm32"
    };

    Some(if WITH_WASM_BUILD.contains(&name.as_str()) {
        format!(
            "the WebAssembly build of `{name}` is missing: no native-libs/wasm-{width}/lib{name}.a\n\
             note: a release ships it; in a checkout run `python3 tools/native_libs/build_native_libs.py \
             --platform wasm-{width}`"
        )
    } else {
        format!("`{name}` has no WebAssembly build, so a wasm program cannot use it")
    })
}

/// The library's name without folders or a `lib` prefix.
fn bare_name(lib: &Library) -> Option<String> {
    let name = Path::new(&lib.name).file_name()?.to_string_lossy();

    Some(name.strip_prefix("lib").unwrap_or(&name).to_owned())
}

/// The archive `lib<name>.a` of a library built for the target (`build_native_libs.py --platform
/// wasm-wasm32`), from the first of `dirs` that has it.
fn built_archive(lib: &Library, dirs: &[PathBuf]) -> Option<PathBuf> {
    let bare = bare_name(lib)?;

    dirs.iter()
        .map(|dir| dir.join(format!("lib{bare}.a")))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_libraries_built_from_source_are_those_of_the_manifest() {
        let text = include_str!("../../../tools/bindings/sources.json");
        let manifest: serde_json::Value = serde_json::from_str(text).unwrap();
        let libraries = manifest["libraries"].as_object().unwrap();
        let mut names: Vec<&str> = libraries.keys().map(String::as_str).collect();

        names.sort_unstable();
        assert_eq!(names, BUILT_FROM_SOURCE);

        names.retain(|name| libraries[*name].get("wasm").is_some());
        assert_eq!(names, WITH_WASM_BUILD);
    }
}
