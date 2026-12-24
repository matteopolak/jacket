# The debugger in VS Code

The debugger is paused until the next release. This branch is not on `next`. It is based on `cloud/feat/debugger`; `cloud/feat/debugger-2` holds a rewritten copy of the core's commits, so merging it needs the extension's commits moved onto it.

## Works (run on Linux with lldb-dap 23)

- F5 with no `launch.json` on a project, an example with its own `main`, or a lone `.jai` file; the Debug lens above `main`.
- `args`, `env`, `cwd` and `bin` settings, with completion and snippets.
- Conditions, hit counts, log points; hover, watch and debug console expressions.
- A failed bounds, null or cast check stops at its line with its message.
- Step Into a macro of the same file, and past an `#insert`.
- A missing `JACKET_LLDB_DAP` file is shown in the editor; an optimizing `jacket.run.arguments` warns.

## Left

- Restart does not rebuild here. `cloud/feat/debugger-2` turns lldb's restart off so that VS Code relaunches; its VS Code test is not written.
- Debugging one test: `jacket debug` cannot build one, so the test lens and the Debug profile say so.
- Attach: `jacket debug` has none.
- Not run: macOS, Windows, several folders in one window. The Windows arguments and `bin` fix is unit-tested only.

## Found by reading the extension, not fixed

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
