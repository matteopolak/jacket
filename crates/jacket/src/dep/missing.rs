//! When a library cannot be built for lack of a tool, what else the asked targets lack, so that one run says it all.
use jaic::target::Target;
use jaic_toolchain::linker::find_linker;
use jaic_toolchain::{Lookup, Overrides, System as ThisMachine, libclang};

use super::DepError;

/// `error` with a note for each other tool that one of `targets` lacks: libclang, which every build reads headers
/// with, and each target's compiler, C library or SDK. Only a build that failed is looked at, so a sync that needs
/// none of them is not stopped.
pub(super) fn with_the_rest(mut error: DepError, targets: &[Target]) -> DepError {
    let lookup = Lookup::new(&ThisMachine)
        .with_llvm_bins(|| jacket_config::llvm::bin_dirs(None))
        .with_llvm_prefixes(|| jacket_config::llvm::prefixes(None));
    let overrides = Overrides::from_env();
    let mut found = Vec::new();

    if let Err(missing) = libclang::find(&lookup, None) {
        found.push(missing);
    }

    // WebAssembly headers come with jacket.
    for &target in targets.iter().filter(|target| !target.is_wasm()) {
        if let Err(missing) = find_linker(&lookup, Some(target), &overrides) {
            found.push(missing);
        }
    }

    let mut said = vec![error.message.clone()];

    for missing in found {
        if said.iter().any(|text| text.contains(&missing.what)) {
            continue;
        }

        let text = missing.to_string().replace("\nnote: ", "\n");

        error.notes.push(format!("also missing: {text}"));
        said.push(text);
    }

    error
}
