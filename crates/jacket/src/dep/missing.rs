//! When a library cannot be built for lack of a tool, what else the asked targets lack, so that one run says it all.
use jaic::target::Target;
use jaic_toolchain::linker::find_linker;
use jaic_toolchain::package::{Need, PackageManager};
use jaic_toolchain::{Lookup, Overrides, System as ThisMachine};

use super::DepError;
use crate::recipe::{Recipe, find_libclang, system_of};

/// `error` with a note for each other tool that building `recipes` for `targets` lacks: libclang, which every
/// build reads headers with, `CMake` for the recipes it builds, and each target's compiler, C library or SDK. Only a
/// build that failed is looked at, so a sync that needs none of them is not stopped.
pub(super) fn with_the_rest(
    mut error: DepError,
    recipes: &[(&Recipe, String)],
    targets: &[Target],
) -> DepError {
    let lookup = Lookup::new(&ThisMachine)
        .with_llvm_bins(|| jacket_config::llvm::bin_dirs(None))
        .with_llvm_prefixes(|| jacket_config::llvm::prefixes(None));
    let overrides = Overrides::from_env();
    let mut found = Vec::new();

    // The libclang the build itself looks for: the one the user named, if any.
    if let Err(missing) = find_libclang() {
        found.push(missing);
    }

    let cmake = targets
        .iter()
        .filter_map(|&target| system_of(target).ok())
        .any(|system| {
            recipes.iter().any(|(recipe, version)| {
                recipe
                    .resolve(version, system)
                    .is_ok_and(|resolved| resolved.build.cmake.is_some())
            })
        });

    if cmake && lookup.which("cmake").is_none() {
        let note = Need::CMake.note(lookup.host.os(), PackageManager::detect(&lookup));

        found.push(format!("`cmake` is not installed\n{note}"));
    }

    // WebAssembly headers come with jacket.
    for &target in targets.iter().filter(|target| !target.is_wasm()) {
        if let Err(missing) = find_linker(&lookup, Some(target), &overrides) {
            found.push(missing.to_string());
        }
    }

    let mut said = vec![error.message.clone()];

    for missing in found {
        let text = missing.replace("\nnote: ", "\n");

        // The first line says what is missing; the error may have said it already.
        let what = text
            .lines()
            .find(|line| !line.ends_with("to generate bindings"))
            .unwrap_or(&text);

        if said.iter().any(|said| said.contains(what)) {
            continue;
        }

        error.notes.push(format!("also missing: {text}"));
        said.push(text);
    }

    error
}
