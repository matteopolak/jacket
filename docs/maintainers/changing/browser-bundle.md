# Changing the browser bundle

Notes for changing the code behind [The browser bundle](../browser-bundle.md).

- **Target or options:** `options()` in `play.rs`.
- **More host services:** `SandboxHost::foreign` in `crates/jaic/src/interp/`.
- **Result shape:** change `PlayResult::to_json`, `engine.mjs` and the portfolio's `src/lib/jai/engine.ts` together.
- **Bundle contents:** `BUNDLED_GLUE` in `build_scripting_wasm.py`, `REQUIRED` and `MAX_FILES` in `package_browser_release.py` and `BUNDLE_FILES` in `check_browser_release.ts` must agree. Coordinate with the portfolio. Probes must run staged files, not the source tree.
