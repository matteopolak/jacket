# Changing Assets

Notes for changing the code behind [Assets](../../../extensions/assets.md).

- The host protocol lives in three places that must agree: `stdlib/Extensions/Assets/module.jai`, `assetFunctions` in `crates/jai-wasm/js/engine.mjs`, and the stubs in `Wasi_Runtime`.
- The path rule is duplicated in `asset_path_is_relative` and `relative` in `engine.mjs`.
- Bundled asset types and size limits are in `tools/browser/build_scripting_wasm.py`, `package_browser_release.py` and `check_browser_release.ts`.
- `free_package` is in `module.jai`. The readers in `stdlib/Simple_Package` set `Load_Package.owns_data`; a new reader that allocates `data` must set it.
