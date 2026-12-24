# Open in the VS Code extension

- Debugging one test: `jacket debug` cannot build one, so the test lens and the Debug profile say so.
- Restart does not rebuild until `jacket debug` stops offering lldb's restart.
- Not run: macOS, Windows, several folders in one window.
- F5 on a file beside `build.jai` names the file, not the build script, as the Debug lens does (not reproduced).
- Run uses a lone file's folder as working folder, Debug the folder of the `jacket.toml` above it.
- "Run test" does not save first, so it can run the old file.
- A failed check's problem in a file without tests stays until the window reloads.
- The test explorer is empty at a `[workspace]` root (traced, not reproduced).
- With several `[test] paths`, "Run test" can add a second explorer item (not reproduced).
- Tests are not listed again after "Download Toolchain".
- `jai.trace.server`, the old name, is not read.
- Restored generated-code tabs may keep the "server is not running" text (not reproduced).
- `docs/tools/debugging-compile-time-code.md` says only files below the project folder start a rebuild; `-import_dir` folders do too.
