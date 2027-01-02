# Development

For a checkout that [builds](../../building.md).

## Commands

The `Justfile` names each command, and the logic is in `tools/dev/*.py`, which runs the same on Windows, macOS and Linux. CI's format, lint and test steps call the same recipes. `just --list` shows them all.

| Command | Does |
| --- | --- |
| `just setup` | Checks the prerequisites and installs what can be installed without administrator rights |
| `just build` | Builds the tools, `target/jaifmt`, the native libraries and the `Bindings_Generator` helpers (`--release true`, `--native false`) |
| `just jaic <args>` | Builds `jaic` and runs it in the folder you are in |
| `just cargo <args>` | Runs cargo with the build variables set, in a [build slot](#build-slot) |
| `just fmt` | Formats Jai and Rust (`--check true`, `--lang jai\|rust`, `--staged true`, paths) |
| `just lint` | `jailint -D warnings` and clippy (`--fix true`, `--lang jai\|rust`, paths) |
| `just test` | The cargo tests, doctests and the tools' Python tests ([testing](testing.md)) |
| `just check` | What CI's format and lint steps run, plus the editor checks (needs Neovim 0.11 or newer) |
| `just repo-checks` | CI's text checks: source style, paths named in docs, committed binaries and the like |
| `just hooks` | Turns on the git hooks |
| `just run-example` | Lists and runs the programs in `examples/` |
| `just docs` | Builds the standard library's documentation site (`--wasm true`, `--serve true`) |
| `just vscode`, `just vscode-try` | Builds the VS Code extension; opens it in a throwaway profile (needs pnpm) |

Scripts also run directly, from any folder: `python3 tools/<folder>/<script>.py` (`python` on Windows). To add a recipe, give it a comment and a `[group(...)]`, keep its body to one command and put the logic in Python.

## Build slot

Heavy cargo jobs share a machine-wide limit, so that several checkouts don't build at once. `tools/dev/cargo-slot <cargo arguments>` and `just cargo` wait for a free slot, print who holds it while waiting, and release it when the command exits. Give each job its own `CARGO_TARGET_DIR`.

## Build variables

`tools/toolkit/devenv.py` sets what a build needs, for `just` and the hooks: where LLVM is, and on Windows the `--target`, the static C runtime and the `PATH` entries. A variable you set wins. A plain `cargo build` needs them set by hand on Windows, so it stops and says to use `just`.

`jaic` finds LLVM's programs (`clang`, `wasm-ld`, `llvm-symbolizer`) in the order the `jacket_config::llvm` module documents, which `tools/toolkit/llvm.py` follows.

Build products, downloads and scratch files go under `target/`; `JACKET_OUTPUT_DIR` moves them. Scripts take paths from `tools/repo_output.py` rather than writing `target/`. `playground/` is ignored by git, for local experiments.

## Formatting and lints

Rust is formatted with the unstable options of `rustfmt.toml`, which need a pinned nightly `rustfmt`; `just setup` installs it. A new crate goes in `members` of the root `Cargo.toml`, or nothing formats it. Jai is formatted by [jaifmt](../../tools/jaifmt.md) with the `[format]` of `jacket.toml`. A format-only commit contains nothing else.

Rust lints are in the root `[workspace.lints]`, thresholds in `clippy.toml`. Use `jaic::fxhash`, not `std::collections::{HashMap, HashSet}`. Code for one platform goes in a private module under one `#[cfg]`. CI denies compiler warnings (`CARGO_BUILD_WARNINGS=deny`).

The workspace warns on `unreachable_pub`. `tools/ci/check_unused_exports.py` finds `pub` items no other crate uses.

A new file under `stdlib/internal` that only one system can compile goes in `[lint.portability.platforms]` of `jacket.toml`, or the `platform_leak` lint fails.

## Pre-commit hook

`just hooks` sets `core.hooksPath` to `.githooks`, for this clone and its worktrees. The hooks run under the `sh` that git ships, on Windows too, from any shell. `git commit --no-verify` skips them once.

The pre-commit hook checks the staged contents, so a partly staged file is checked as staged:

| Staged files | Check | Needs |
| --- | --- | --- |
| `*.jai` | `jaifmt --check`, `jailint -D warnings` | built from this checkout by the hook |
| `crates/**/*.rs` | `rustfmt --check`, `rust-spacing --check` | the nightly `rustfmt` of `just setup` |
| shell scripts | `shellcheck` | shellcheck |
| `tools/**/*.py`, `.github/**/*.py` | `ruff check` | ruff |
| `.github/workflows/*.yml` | `actionlint` | actionlint |
| `Cargo.toml`, `Cargo.lock` | both lock files are up to date | cargo |
| `crates/**`, `editors/vscode/**` | the VS Code grammar is current | Node 24 or newer |
| any | `just repo-checks` | |

A check never passes by not running: when its tool is missing, the hook fails and says how to get it. `just setup` lists the missing ones.

| Variable | Effect |
| --- | --- |
| `JAI_HOOK_SKIP` | Checks to leave out: `jaifmt jailint rustfmt spacing shellcheck ruff actionlint repo locks editor`, and `actions clippy` for pre-push |
| `JAI_HOOK_NO_BUILD=1` | Build nothing; use the tools already built from this checkout |
| `JAI_HOOK_VERBOSE=1` | Say which checks run |
| `JACKET_JAIFMT=PATH` | Use this `jaifmt`, which must match the checkout |
| `JACKET_HOOKS_NO_CARGO=1` | For a machine with no Rust: skip the steps that need cargo |
| `JACKET_HOOK_BUILD_TIMEOUT` | Seconds a build in the hook may take (1800) |

The hook builds into this checkout's target directory. If your cargo config puts `build.target-dir` outside the checkout, set `CARGO_TARGET_DIR`: a directory shared with another checkout may hold its binaries.

## Pre-push hook

Git keeps the connection to the server open while a hook runs, so the pre-push hook runs no cargo. Lint first:

```sh
python3 tools/dev/pre_push_clippy.py check
```

It runs clippy on the packages your commits change, checks the fuzz workspace and runs the tests of the standard library modules you changed, then records the tree. The hook fails for a pushed commit that changes Rust or the standard library and has no record; any change to the tree needs a new `check`. The hook also verifies action pins when a commit changes a `uses:` line.

## Dependencies

Cargo and npm packages, direct and transitive, must have been published at least 14 days ago. A git dependency pins a full commit hash at least as old. `python3 tools/ci/check_dependency_age.py` checks the lock files, and CI runs it before any build. Shared dependencies go in `[workspace.dependencies]`, with exact versions where possible. Never weaken the age rule to resolve a conflict.

Every download that a script or workflow makes is pinned with a checksum, in `.github/pins.json` for tools. `deny.toml` holds the license and source policy, which `cargo deny` checks in CI.

## Rust toolchains

`rust-toolchain.toml` names the stable Rust that builds, tests and lints the workspace. `rustfmt`, Miri, cargo-fuzz and the sanitizers use the one nightly of `rust_nightly` in `.github/pins.json`. The scripts select it themselves. For Miri and the sanitizers, add the components:

```sh
python3 tools/ci/install_pinned.py rust --nightly --component miri --component rust-src --component llvm-tools-preview
```

## LLVM versions

The version is `llvm` in `.github/pins.json` and is spelled out nowhere else. For a patch release, change it and the archive checksums beside it (`llvm_sha256_*`). A new major or minor version also changes:

- the `inkwell` feature (`llvm23-1`), then `cargo update -p inkwell`;
- `crates/jacket-config/src/llvm/version.rs`;
- the apt key fingerprint in `tools/ci/install_ci_llvm_linux.sh`;
- the Homebrew formula step in `release.yml`, and `llvmPackages_NN` in `flake.nix` and `nix/jaic.nix`;
- the commands in [building from source](../../building.md);
- the Windows preparation in `tools/toolkit/llvm_release.py` and `tools/ci/windows-llvm/`.

Then search for `LLVM_SYS_`, `llvm@` and `llvm-[0-9]` for the rest.

## Fixing reported bugs

A fix is done when a test fails without it and passes with it, on a system CI has. Explain every line of the reporter's output from the cause you name; a line that does not fit means the cause is wrong. Before adding an error that rejects code `jaic` used to accept, run the [upstream corpus](upstream-corpus.md) smoke tests.

## VS Code extension

From `editors/vscode/`:

```sh
corepack enable && pnpm install
pnpm run build && pnpm run lint && pnpm test
JAILSP=../../target/debug/jailsp JAIC=../../target/debug/jaic JACKET=../../target/debug/jacket pnpm run test:e2e
pnpm run package        # the .vsix
```

`just vscode-try` opens VS Code with a throwaway profile that uses the tools and standard library of this checkout. `pnpm run test:latency`, with `JAILSP` naming a release build, opens a generated project, types in it and reports how long hints, completion and diagnostics take to update. Don't run it beside a build.

The `vscode` job of `release.yml` packages the extension, attaches it to the release and publishes it to both extension stores, skipping the stores when their tokens are missing.

## Compile timings

`jaic -timings_raw` prints where a compile went, one record a line: `jaic-timing` for phases, `jaic-codegen-input` and `jaic-codegen-stage` for code generation (`span` is wall time across parallel units, `summed` adds every unit's), `jaic-alloc` for Rust allocations, `jaic-stat` for counts of repeated front-end work and, for `direct` builds, `jaic-slow-function`. The `jaic-stat` counts are the same on every run, so they compare well across changes.

## Continuous integration

`ci.yml` starts with `tools/ci/ci_changes.py`, which picks the jobs from the changed files. A change to prose alone runs only the `checks` job.

- Pushes and pull requests run the fast tier. It has a limit on the number of machines, which `test_ci_changes.py` checks.
- The nightly and manual runs add the full tier (`FULL_ONLY` in the script): more CPUs and optimization levels, sanitizers, packaging, windowed programs and upstream projects. `gh workflow run ci.yml --ref <branch> -f tier=full`.
- To run one job of the full tier on a branch: `-f tier=fast -f jobs=<name>`.

Put a new test in an existing job. The other workflows are scheduled conformance suites, fuzzing, benchmarks and [releases](releases.md).

When editing workflows:

- Pin every action by commit SHA with a version comment, and keep `permissions: contents: read`. `tools/ci/check_action_pins.py` checks and updates the pins.
- Each check's step id needs its `steps.<id>.outcome` test in the job's last step, or its failure is ignored.
- Tool versions are in `.github/pins.json`: `tools/ci/pins.py check` compares, `pins.py sync` rewrites.
- Put shell logic in a script under `tools/ci/`. A `test_*.py` under `tools/` runs with the Python tests.
- The native library cache (`.github/actions/native-libs-cache`) is keyed on every library's inputs; an input the build scripts do not import goes in `BUILDER_INPUTS`.
