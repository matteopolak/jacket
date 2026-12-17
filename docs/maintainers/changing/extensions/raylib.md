# Changing Raylib

Notes for changing the code behind [Raylib](../../../extensions/raylib.md).

- Upgrade raylib: change the `raylib` pin and hash in `tools/bindings/sources.json`, replace `LICENSE.txt` if it changed, regenerate, and update the version in `tests/headless.jai`.
- Tests: `tests/headless.jai` links the library and calls procedures that need no window. `tests/window-check.jai` opens a window and draws; CI has no display, so it is only type-checked.
