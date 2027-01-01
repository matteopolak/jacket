# Development workflow

The Justfile, the hooks, formatting, the dependency policy and CI.

## Justfile

Each dev command has one name, and CI's format and lint steps call the same recipes. `just --list` shows them; the logic lives in `tools/dev/dev.py`.

| Recipe | Does |
| --- | --- |
| `build` | Builds `jaic-cli`, `jai-language-server`, `jailint`, `target/jaifmt` and the native pieces a release archive ships (`--release`, `--native=false`) |
| `fmt` | `jaifmt` on Jai; `cargo fmt` plus `rust-spacing` on Rust (`--check`, `--lang`, `--staged`) |
| `lint` | `jailint -D warnings` on Jai; clippy on Rust (`--fix`, `--lang`, `--staged`) |
| `check` | `fmt --check`, `lint`, `editor`, `nvim-test --unit` (fails without nvim 0.11+) |
| `test` | `cargo nextest run --profile ci` (needs cargo-nextest) plus doctests and the `tools/` unittests (`--suite cargo\|tools\|all`, `--crate`, `--partition slice:K/N`) |
| `repo-checks` | CI's text checks: source style, repo paths, CI sources, stdlib docs, and `format-free` (a format module under `stdlib/Extensions`, one that defines `free_<module>`, declares no public `free` overload), and `foreign-declarations` (no `.jai` under `stdlib` but a generated binding declares a foreign symbol), and `binaries` (no compiled program, object or static library is tracked or staged, but the fixtures listed in `tools/ci/check_committed_binaries.py`) |
| `hooks` | Points `core.hooksPath` at `.githooks` |
| `bump-version X.Y.Z` | The version step of [releases](releases.md) |
| `docs` | Builds the stdlib docs site into `target/doc-site` (`--wasm` for working Run buttons, `--serve --port N` to serve it like GitHub Pages, `--no-test-examples` to skip running the examples) |
| `run-example [NAME] [-- ARGS]` | Builds and runs a program from `examples/` (`chip8`, `http/crud`, `game2d` for `game2d/game`), passing ARGS to it; with no name, lists them |
| `fetch-upstreams`, `wasm`, `vscode` | Fetch the corpus, build the browser engine, build the extension |
| `vscode-try [FOLDER]` | Opens VS Code in a throwaway profile with only the built extension and tools |
| `profile-report PROFILE` | Summarizes a samply profile ([profiling](benchmarks.md#profiling)) |

Every script runs as `python3 tools/<folder>/x.py` from any folder, with or without `just` (module path).

`just build` gives a checkout what a release archive has beside `stdlib/`: it builds the third-party libraries the stdlib binds into `target/native-libs/<platform>` (native libraries; the first run is slow) and the `Bindings_Generator` helpers. Both need the LLVM SDK ([LLVM setup](llvm-setup.md)). A plain `cargo build` only makes the Rust binaries.

To add a recipe, give it a doc comment and a `[group(...)]`, keep the body to one command, and put logic in `dev.py`. Needs just 1.58. `JAI_JOBS` sets the default `--jobs` (3).

## Tests

`cargo nextest run --profile ci`. Settings are in `.config/nextest.toml`, which lists tests left out because they need separately supplied sources; add to `default-filter` to skip another. Nextest does not run doctests, so `just test` runs `cargo test --doc` too. Binaries built from this checkout find its `stdlib/` themselves (prelude selection), so building and running need no `JAIC_STDLIB`. `.cargo/config.toml` still sets it for cargo-run tests, which read the path from the environment; a value already in the environment wins. The compiler and stdlib test tools are in [testing](testing.md).

Each crate's integration tests build as one binary, `integration`, from `tests/main.rs`: every file in `tests/` is a module there, so the compiler is linked once per crate rather than once per file. The crates set `autotests = false`, so cargo no longer finds a new file by itself. Add it to `tests/main.rs`:

```rust
#[path = "new_feature.rs"]
mod new_feature;
```

`every_test_file_is_built` in each `main.rs` fails, naming the line to add, when a file is missing (`test_support::layout`). A file another test declares with `mod name;` is a support module and needs no line. Tests CI runs on their own (`native`, `stdlib_targets`, `scale`, ...) stay separate `[[test]]` targets in `Cargo.toml`. Select tests by module, not binary: `cargo nextest run -p jaic -E 'test(/^modules::/)'`, or `--test integration modules::`.

`jaic` and `jaic-syntax` are built with `opt-level` 1 and 2 in the `dev` and `test` profiles (`Cargo.toml`). Unoptimized, the lexer, parser and checker spend most of their instructions in iterator and slice helpers: the test that compiles every library module runs about a quarter of the instructions, and the example sweep about a third, with this setting. Measure a change to the compiler's cost in instructions (`/usr/bin/time -l` on macOS prints them), not seconds.

## Build slot

Several agents and hooks building at once swap a 16 GiB machine. Heavy cargo jobs therefore take a machine-wide slot first: a file lock (`flock`, or `msvcrt.locking` on Windows) on one of `slot-0` .. `slot-N-1` under `$XDG_CACHE_HOME/jacket/build-slots/` (default `~/.cache/jacket/build-slots/`), shared by every checkout and session. The default is 2 slots.

The pre-commit hook (only around its builds), `tools/dev/pre_push_clippy.py check` and `tools/dev/cargo-slot` take one. Use the wrapper for any build, test or lint:

```bash
tools/dev/cargo-slot nextest run -p jaic modules::
tools/dev/cargo-slot clippy --all-targets --locked -- -D warnings
```

CI sets `CARGO_BUILD_WARNINGS=deny`, so a compiler warning in our crates fails every CI build, Windows and wasm included. Set it locally to check a build the same way. Code for one platform goes in a private module with one `#[cfg]` (`#[cfg(unix)] mod sys { ... }`), not in items gated one by one.

While every slot is held, a job prints one line, such as `waiting for a build slot (all 2 held by pid 123: build_slot.py run -- cargo build; ...)`, and waits with no time limit. The slot is released when the job exits, however it ends; the kernel drops the lock if the job is killed. `SIGTERM` and `SIGHUP` reach the wrapped command before the wrapper exits, so a slot is not freed while its job still runs. On Windows the command runs in a job object instead: it and every process it started end when the wrapper does. A job started inside a job that holds a slot (a hook run by `cargo-slot`) uses that slot instead of waiting for another, through `JACKET_BUILD_SLOT_HELD`.

| Variable | Effect |
| --- | --- |
| `JACKET_BUILD_SLOTS=N` | Number of slots (default 2); must be a positive number |
| `JACKET_BUILD_SLOT_DIR=DIR` | Folder for the slot files; tests use it to stay off the machine's slots |

To use a slot from Python: `with build_slot.slot(): ...` (`tools/dev/build_slot.py`); `slot(wait=False)` raises `SlotBusy` instead of waiting. Tests: `python3 tools/run_tests.py -p tools/dev/test_build_slot.py`.

## Tests that crash on purpose

On macOS each crash makes `ReportCrash` symbolicate and save a report. Test harnesses start programs that may crash (failed checks, sanitizer reports) through `jaic_toolchain::quiet_crash::quiet`, which clears the child's Mach exception ports (`task_set_exception_ports` between `fork` and `exec`). The crash is still a signal in the exit status; only that child loses its report, and system-wide crash reporting is unchanged. It does nothing on other systems. The `jacket test` runner (`crates/jacket/src/test/exec.rs`) and the native tests in `crates/jaic-cli/tests/native` use it; wrap any new harness that runs a program that can crash.

## Pre-commit hook

`.githooks/pre-commit` runs `python3 tools/dev/dev.py precommit`. Enable it with `just hooks`; skip once with `--no-verify`. It checks the staged contents exported to a temp directory, so a partly staged file is checked as staged. The hook path is relative, so each worktree runs its own hooks. Steps that build with cargo (`jaic`, `jailint`, `rust-spacing`) need a target directory only this checkout uses: `CARGO_TARGET_DIR`, or cargo's default `target/` inside the checkout. When cargo's configured `build.target-dir` lies outside the checkout and `CARGO_TARGET_DIR` is unset, the hook fails and asks for a per-job `CARGO_TARGET_DIR`, since a shared directory holds whichever checkout built last. The hook takes a build slot only around its cargo and jaifmt builds. `git commit -- <paths>` holds `.git/index.lock` while the hook runs, so a build that finds every slot held fails the hook (`commit again when a build slot is free`) instead of waiting, and a second commit in the worktree is never blocked behind it. It fails with an install hint when `python3` is missing; use `--no-verify` to skip it.

| Staged files | Check |
| --- | --- |
| `*.jai` | `jaifmt --check`; `jailint -D warnings` on the staged files that the root `jacket.toml`'s `[lint] exclude` and the negative-fixture notes leave in, as a folder scan does |
| `crates/**/*.rs` | `rustfmt --check`; `rust-spacing --check` |
| shell scripts | `shellcheck` (skipped if not installed) |
| `tools/**/*.py`, `.github/**/*.py` | `ruff check` with `ruff.toml`, as CI does (skipped if not installed) |
| `.github/workflows/*.yml` | `actionlint` (skipped if not installed) |
| anything | `just repo-checks` |
| `Cargo.toml`, `Cargo.lock` | `cargo metadata --locked --offline` for the workspace and `fuzz/` |
| `crates/**`, `editors/vscode/**` | the VS Code grammar and schema checks (needs node 24) |

Tools are built from this checkout (`jailint` through cargo, optimized as `dev.py build` makes it, since a debug build lints about ten times slower; `jaifmt` rebuilt when `jaic` or its sources are newer), since a shared target directory can hold another checkout's binaries. It checks an export of the staged files (in a merge, only those that differ from the merged branch, whose files were checked there), with every tracked `jacket.toml` beside them, so a folder's own `[format]` (the doc theme's) applies. `jaic` runs with this checkout's `JAIC_STDLIB`, since a `jaic` left in a shared target directory by a deleted worktree has that worktree's stdlib path built in. When `jaifmt` is missing it is built, as `dev.py ensure-jaifmt` does. If the build fails the hook fails and prints the compiler's output; it never falls back to the stale `jaifmt`. It never uses an installed `jaifmt`, whose rules may be older. A check never passes by not running: when a tool it needs is missing and cannot be built (`jaifmt` or `jailint` with `JAI_HOOK_NO_BUILD`, `rustfmt`, `shellcheck`, `ruff`, `actionlint`, node 24 for the editor check), the hook fails and says how to get it. Name a check in `JAI_HOOK_SKIP` to leave it out on purpose.

| Variable | Effect |
| --- | --- |
| `JAI_HOOK_SKIP` | Space-separated checks to skip: `jaifmt jailint rustfmt spacing shellcheck ruff actionlint repo locks editor` (pre-commit); `actions clippy` (pre-push) |
| `JAI_HOOK_NO_BUILD=1` | Never build a tool; use what exists |
| `JAI_HOOK_VERBOSE=1` | Say which checks run |
| `JACKET_JAIFMT=PATH` | Use the `jaifmt` at `PATH` as is, with no staleness or origin check; for a job whose prebuilt toolchain matches this checkout |
| `JACKET_HOOK_BUILD_TIMEOUT=SECONDS` | How long a build in the hook may run before it is stopped and the hook fails (default 1800). A build that stays silent is usually waiting for cargo's lock on a target directory another build holds |
| `JACKET_HOOKS_NO_CARGO=1` | For jobs with only a prebuilt toolchain and no Rust: skip the cargo steps (below) |

Cargo is needed to build `jaic`, `jailint` and `rust-spacing`, run `rustfmt` and check lock files. When it is missing the hook fails with an install hint. Set `JACKET_HOOKS_NO_CARGO=1` to opt out: those steps are skipped, nothing is built, and `jaifmt` (`target/jaifmt` or `JACKET_JAIFMT`), `jailint` and `target/debug/rust-spacing` must already exist (otherwise the hook fails, as above). Everything else still runs: shellcheck, actionlint, repo checks, the editor check. No CI job runs the hooks today; a job that does and has no Rust should set it.

A new per-system file under `stdlib/internal` (imports `windows-api`, a part of `posix`, X11, or `#assert`s an OS) must be listed in `[lint.portability.platforms]` in `jacket.toml`, or the `platform_leak` check fails. Tests: `tools/ci/test_pre_commit_hook.py`.

## Pre-push hook

`.githooks/pre-push` runs two checks (`actions` and `clippy`; the generated native bindings are checked as part of `clippy`). Skip either with `--no-verify` or `JAI_HOOK_SKIP`.

- `actions`: `tools/ci/check_action_pins.py` (action pins), only when the pushed commits add or change a `uses:` line that names another repository's action, not one of ours (`./`); CI checks the pins on every push. A broken or unreachable check blocks the push, except that a repository GitHub cannot be asked about passes when all its pins are already on `origin/main` or `origin/next`; available updates are only printed.
- `clippy`: checks that CI's clippy has passed for the packages whose Rust or `Cargo.toml` files the pushed commit changes against `origin/main` (every package for a workspace-wide file such as `rust-toolchain.toml` or `Cargo.lock`), that `fuzz/` still compiles when a crate it builds changed, and that the tests of the stdlib modules whose `.jai` files it changes have passed, via `tools/dev/pre_push_clippy.py`. It never runs cargo itself: git holds the SSH connection to GitHub while the hook runs, and GitHub closes it after a few idle minutes, so a cold or lock-blocked clippy broke the push. Run the lint first:

```bash
python3 tools/dev/pre_push_clippy.py check
```

`check` fails when a changed manifest left `Cargo.lock` or `fuzz/Cargo.lock` behind, lints the packages HEAD changes against `origin/main` (`jaic` for Windows and macOS as well, which needs their Rust targets: `rustup target add x86_64-pc-windows-msvc aarch64-apple-darwin`), runs `cargo check` on the `fuzz/` workspace when a crate it builds, or its own Rust, changed (no build of the main workspace compiles it), runs `jacket test --path` on the stdlib modules it changes (debug `jaic` and `jacket`; the stdlib runtime tests are not part of `cargo nextest`), and, when all pass, records HEAD's tree in `.git/jacket-clippy-ok` (the latest 20 trees, each with what it covered: the packages, `fuzz-check` and `stdlib-tests`). Before the tests, `check` builds the native libraries they link against when their sources changed: the stdlib libraries, the binding probes (`target/production-bindings/native`, only the probes the tested modules link, since they build from downloaded source archives), the window drivers (`target/window-native`) and the audio output (`audio-native` in the cargo target folder), and puts them on `JAIC_NATIVE_LIBS`; a failed build stops the check. The tests that draw text run with `--needs test_font`: `check` downloads the pinned DejaVu Sans (`tools/conformance/font/fetch.py`) once, as CI does, and uses it whatever `JAIC_TEST_FONT_PATH` says; it fails with that command when the download fails. Only the changed modules' own tests run, in seconds; the tests in other modules that a change reaches run in CI (`--changed` would compile every root with the debug compiler first, about four minutes). The hook fails, with that command in its message, when a pushed commit changes Rust or the stdlib and its tree has no record covering it. Any change to the tree, including an amend or rebase, needs a new `check` (a warm build is quick). Uncommitted Rust or stdlib changes are checked but not recorded. `check` fails, rather than skipping, when `cargo` is missing or `cargo metadata` fails.

With `JACKET_HOOKS_NO_CARGO=1` the clippy check is skipped in both modes; without it, missing `cargo` fails as above.

The hook fails when `python3` is missing, unless both checks are skipped.

## Formatting

Rust uses `rustfmt.toml`, whose unstable options need the pinned nightly `rustfmt` (see [Rust toolchains](#rust-toolchains)); `just fmt` runs it. A new crate must be added to `members` in the root `Cargo.toml`, or it escapes formatting. Jai uses [jaifmt](../../tools/jaifmt.md) with `[format]` in `jacket.toml`. Format-only commits contain nothing else and use the message `style: format with jaifmt` (or `rustfmt`).

Rust lints live in the root `[workspace.lints]`, thresholds in `clippy.toml`. `std::collections::{HashMap, HashSet}` are banned; use `jaic::fxhash`.

## Finding where memory goes

`jaic -dev_alloc_stats` samples the heap as it compiles. On stderr it prints, for each phase, the live bytes and resident set when the phase ends (`jaic-mem:`), and the call stacks that held the most bytes when the live total last reached a new high in that phase (`jaic-peak:` and `jaic-peak-stack:` lines). About one allocation in every 16 KiB requested is sampled: a block of 16 KiB or more is always in it, and smaller ones are counted in proportion.

Stacks come from frame pointers, so profile a build made for it, and let `tools/dev/alloc_peak.py` read the output:

```sh
RUSTFLAGS=-Cforce-frame-pointers=yes CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    tools/dev/cargo-slot build --release -p jaic-cli
jaic -dev_alloc_stats -threads 1 main.jai 2> stats.txt
tools/dev/alloc_peak.py stats.txt --phase codegen --func --depth 0
```

Stacks are recorded on Linux and macOS, and `alloc_peak.py` resolves them on Linux. `-threads 1` shows one thread's share; the default thread count adds what the parallel stages hold at once. Sampling slows the compile, so read bytes from it, not time.

## Finding a pointer kept across a growth

In a build with `--features move-realloc`, `JAIC_MOVE_REALLOC=<n>` makes every `realloc` after the first `n` move its block to a new place and fill the old one with `0xDD`, so code that kept a pointer into a `Vec` or `String` across a push reads garbage at once instead of working while the allocator happens to grow in place. `JAIC_MOVE_REALLOC=0` moves them all; the largest `n` that breaks a program names the `realloc` that matters. `crates/jaic-syntax/tests/move_realloc.rs` parses the standard library's `Basic` under it.

## Output directory

Build products, downloads and scratch output go under `target/`. `playground/` is also ignored, for local experiments; never commit it. Use `tools/repo_output.py` (`output_dir`, `shared_output_dir`) or `tools/repo_output.ts` instead of hard-coding a path. `JACKET_OUTPUT_DIR` relocates the tree (a relative path is below the checkout, not the working directory); `shared_output_dir` resolves to the main checkout so worktrees reuse native builds.

## Dependency policy

Cargo only selects crate versions published at least 14 days ago, direct and transitive. A git dependency must pin a full commit hash that is at least 14 days old. The same rule applies to npm packages in `editors/vscode` (pnpm's `minimumReleaseAge`).

`.cargo/config.toml` enables `min-publish-age`, but cargo accepts young entries already in a lockfile, so `python3 tools/ci/check_dependency_age.py [--lockfile PATH]` checks every locked crate against the crates.io sparse index (`index.crates.io`, which lists each version's publish time and yank state) and fails on unknown sources, yanked releases, young versions and versions the index doesn't list. It runs before any build in the workflows. It reads the index rather than the crates.io API because the API allows one request a second, which parallel CI jobs exceeded.

When a new LLVM is in no crates.io release of `inkwell` yet, pin it to a git commit at least 14 days old (`rev = "<full hash>"`) and set `cargoLock.allowBuiltinFetchGit = true` in `nix/jaic.nix`; switch back to a registry version once one is 14 days old. Put shared dependencies in `[workspace.dependencies]`, prefer exact versions, and never weaken the age policy to resolve a conflict.

`cargo machete`, `cargo deny` and `tools/ci/check_unused_exports.py` run in the `checks` job; `deny.toml` holds the license and source policy.

## Dead code

The workspace warns on `unreachable_pub`: a `pub` item no other crate can reach is `pub(crate)`, so `dead_code` sees it unused. `tools/ci/check_unused_exports.py` covers what a crate does export. It reads the `rust-analyzer scip` index of the whole workspace and fails on a `pub` item of a library crate that is written nowhere else in the workspace. Test code, trait impls, members and `#[no_mangle]` items are skipped; an item kept as public API on purpose goes in `ALLOWED` in the script. It needs the `rust-analyzer` rustup component:

```bash
python3 tools/ci/check_unused_exports.py
```

## Fixing reported bugs

A fix is done when a test fails before it and passes after it, on a machine CI has.

1. Explain every line of the reporter's output from the cause you name. A line that doesn't fit means the cause is wrong.
2. Reproduce first. For hardware- or driver-specific bugs, make the code take those calls as replaceable procedures and write a stand-in that behaves like the reporter's environment.
3. Check the new path ran (assert, or print and check).
4. Before adding a compile error that rejects code jaic used to accept, run the upstream corpus smoke checks ([upstream corpus](upstream-corpus.md)).
5. For bugs only seen on setups we can't run, label the issue `needs confirmation` and leave it open.

## Continuous integration

| Workflow | Runs |
| --- | --- |
| `ci.yml` | pushes to `main`, pull requests, nightly and manual runs |
| `fuzz.yml` | nightly fuzzing (fuzzing) |
| `http-conformance.yml`, `pg-conformance.yml` | weekly, and when their own module or harness is edited |
| `float-corpus.yml` | nightly: the whole float parsing corpus (`JACKET_FLOAT_FULL=1`) |
| `websocket-conformance.yml`, `protobuf-conformance.yml` | nightly, and when their own module or harness is edited |
| `recipes.yml` | nightly and pull requests; a push that edits a recipe fills an installation on Linux |
| `perf-gate.yml` | pushes and pull requests that change what the compiler does or compiles |
| `release.yml` | tags ([releases](releases.md)) |
| `compile-bench.yml`, `browser-release.yml` | manual only |

`ci.yml` starts with a `changes` job running `tools/ci/ci_changes.py`, which lists the jobs that run and their legs. There are two tiers:

- Pushes and pull requests run the fast tier. A push starts at most 30 machines over all workflows, a few more when it edits several modules that have a conformance suite, and each has to finish within 30 minutes. `test_ci_changes.py` checks the number.
- The nightly run and manual runs run the full tier, which adds everything else: the other CPUs, `-O2` and interpreted tests on Windows, the stdlib under ASan, coverage, packaging, windowed programs and the upstream projects. Run it on `main` before a release: `gh workflow run ci.yml --ref main -f tier=full`.

A change that only touches prose runs only the `checks` job; docs that a test or generator reads count as code (`READ_BY_TESTS`).

Jobs of the fast tier: `checks` (linters of the tools, dependencies), `test` (Rust tests in nextest shards, format, lint, repo checks, differential testing, stdlib target checks), `editors` (the VS Code, Neovim and Emacs extensions), `stdlib-runtime` and `windows-stdlib` ([stdlib runtime tests](testing.md#stdlib-runtime-tests)), `sanitizers` ([sanitizers](../../targets/sanitizers.md)), `fuzz-regressions`, `direct` and `windows-native`. `FULL_ONLY` in the script lists the jobs the full tier adds. To run one of them on a branch, name it: `gh workflow run ci.yml --ref BRANCH -f tier=fast -f jobs=nix`.

A new test goes in a job that exists. When a job passes 30 minutes, move work that rarely fails to the full tier before adding a leg.

Things to know when editing workflows:

- Every action is pinned by commit SHA with a version comment; keep `permissions: contents: read`. `tools/ci/check_action_pins.py` verifies the pins and applies updates (action pins).
- Keep each check's step id paired with its `steps.<id>.outcome` test in the job's final enforcement step, or failures are silently ignored.
- Tool versions the workflows download live in `.github/pins.json`; `python3 tools/ci/pins.py check` fails when a workflow disagrees, `pins.py sync` rewrites them.
- Workflows call scripts in `tools/ci/` instead of carrying shell logic. A `test_*.py` under `tools/` is picked up by the Python test step; Node tests are added to the job by hand.
- Apt setup goes through `apt_configure` in `tools/ci/apt_lib.sh`, which isolates the runner's vendor feeds. Register a new required repository there; don't ignore update errors.
- GitHub runs only five macOS jobs at a time per account, so macOS jobs are merged and the fast tier has three.
- A newer push to a pull request cancels its older run. On `main` the run in progress finishes and only the newest waiting push runs after it. Nightly and manual runs are never cancelled by a push.
- Long sweeps split with `--shard K/N`; Rust tests with nextest `--partition slice:K/N`. To change the count edit `shards(N)` in `test_matrix`/`stdlib_matrix`.
- `release.yml` has one non-cancelling concurrency group per tag.

### Caches

The expensive cache is `target/native-libs` (`.github/actions/native-libs-cache`, which also fetches the pinned wgpu-native into it for every job that uses the action), keyed on OS, CPU, LLVM version and a hash of every library's inputs (`build_native_libs.py --print-cache-key`), and saved from `main` only. When that hash changes, the newest older entry is restored, `build_native_libs.py --prune` drops the libraries whose inputs changed, and `--missing` rebuilds only those. An input the scripts do not import goes in `BUILDER_INPUTS`. The helper libraries `ci_native_deps.sh full` builds are a second entry per OS, CPU and LLVM version; when its hash changes, the newest older entry is restored and each helper's stamp decides whether it is rebuilt. Cargo builds use `rust-cache`, the upstream projects `upstream-cache`: each job keeps its own entry of mirrors and fetched files, saved from `main` right after the fetch even when the job later fails. Ubuntu packages are cached per package set (`.github/actions/apt-cache`); a job that needs more packages passes them to `setup-unix` as `apt-packages`, so they install in the same apt run and land in the cache, instead of a later `apt_install.sh` step that updates the index again and downloads from the mirror every run. A package set with no cache yet restores the base set's cache (the label's first word), so only its extra packages come from the mirror. When an apt attempt fails or stalls, `apt_lib.sh` drops the first mirror from `/etc/apt/apt-mirrors.txt` before the next attempt. The compiler-rt archives for the board tests are built by `jacket toolchain add` and cached per host and per hash of `crates/jaic-toolchain/data/compiler-rt.txt`. Downloads from GitHub (`tools/toolkit/download.py`, the llvm-project clone) authenticate with the job's read-only `GITHUB_TOKEN`, since GitHub refuses anonymous ones from shared runners at times; the token is dropped on redirects off GitHub's hosts and left out of the corpus sandbox's environment. The pinned-downloads cache (`.github/actions/pinned-downloads-cache`) is keyed per job and matrix leg; a leg with no entry yet restores the newest entry of any leg of the same job, and only missing files are downloaded. Keep tool output out of `target/<profile>/`, which is cached.

## Rust toolchains

The workspace builds, tests and lints on the stable release named in `rust-toolchain.toml`; rustup installs it on the first `cargo` run. Three tools need a nightly, and all use the one pinned in `.github/pins.json` as `rust_nightly`:

| Tool | Why | Where |
| --- | --- | --- |
| `rustfmt` | `rustfmt.toml` sets unstable options (import groups, doc-example formatting, impl item order) | `just fmt`, the hooks, CI's format check |
| Miri | needs compiler internals | `tools/ci/run_miri.py`, the `miri` job of `sanitizers.yml`; `repo-checks miri-skips` fails on a skip that names no test |
| cargo-fuzz and the sanitizers | `-Zsanitizer` and `-Zbuild-std` | `tools/fuzz/fuzz.py`, `fuzz.yml`, `fuzz-weekly.yml`, `sanitizers.yml` |

The scripts select the nightly themselves (`tools/toolkit/rust.py`), so the default toolchain stays stable. Install it once with `rustup toolchain install "$(python3 tools/ci/pins.py get rust_nightly)" --profile minimal --component rustfmt --component miri --component rust-src --component llvm-tools-preview`. CI installs it with `tools/ci/install_pinned.py rust --nightly`; `--activate` also makes it the job's default for the later steps. A nightly bump changes only `rust_nightly`.

## Required tools

[just](https://github.com/casey/just) 1.58+, `python3`, the pinned stable Rust toolchain (and the pinned nightly `rustfmt`), `pnpm` (for `just vscode`, `just site-assets` and `just tools-scripts`), and the repo-built `jaifmt` and `jailint`.

## Investigating jacket CI partitions

`tools/ci/stdlib_jacket_test.sh` runs native, interpreted and O2 tests on each native
platform; `WASM=true` additionally runs interpreted and built wasm on Linux x64.
`JACKET_TEST_CHANGED` narrows discovery first and fails open to all tests if selection
fails; `JACKET_TEST_PARTITION` then selects `all` or `time:K/N`. Never substitute one mode
or producer suite for another when moving work between jobs.

Matrix assignments live in `tools/ci/ci_changes.py`; coverage invariants are tested in
`test_ci_changes.py`. The shell runner owns execution, and the workflow owns
runner setup. Prefer existing jobs when testing new assignments.
