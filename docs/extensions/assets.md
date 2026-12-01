# Assets

`load_asset(path)` loads a file that a program ships with, such as a texture, sound or level, by relative path. It works natively, in `-os wasm` programs and in the browser playground, where the page fetches the file. Usage is in the module's doc comment. This page describes the host protocol.

## Paths and loading

- Only relative paths are accepted: no leading `/`, `..`, empty component, `\`, `:` or NUL. This keeps behaviour the same everywhere.
- Natively, the file is read from the working directory first, then from next to the executable.
- Without an asset host (no `assets` option, or a WASI command), the module falls back to `read_entire_file`.
- Playground bundles list an example's `assets/` folder in the `"assets"` key of its `<name>.json` index.

## Browser setup

Configure the browser side with `createEngine(bytes, { assets: { base, limit } })`.

In the playground, the module calls the host procedure `jai_asset_fetch`. That call suspends the program while the page fetches the file, so it needs JSPI. `engine.mjs` then:

- resolves the path under `assets.base` and refuses results outside it,
- fetches with `credentials: "omit"` and `redirect: "error"`,
- caps the size at `assets.limit` (16 MiB by default).

## Changing it

- The host protocol lives in three places that must agree: `stdlib/Extensions/Assets/module.jai`, `assetFunctions` in `crates/jai-wasm/js/engine.mjs`, and the stubs in `Wasi_Runtime`.
- The path rule is duplicated in `asset_path_is_relative` and `relative` in `engine.mjs`.
- Bundled asset types and size limits are in `tools/browser/build_scripting_wasm.py`, `package_browser_release.py` and `check_browser_release.ts`.
