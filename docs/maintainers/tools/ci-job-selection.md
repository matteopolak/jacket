# CI job selection

`tools/ci/ci_changes.py` decides which path-gated jobs of `ci.yml` run for a push or pull request. It keeps no path list per job: `tools/ci/job_inputs.py` computes each job's inputs from the job itself, so a new `#import`, crate dependency or script selects the right jobs with no edit under `tools/ci/`.

## Computing a job's inputs

For a gated job, `job_inputs.inputs()` collects:

- every path in the job's `run:` lines and `with:` values, and in the composite actions it uses;
- `.gitattributes` policies (root and nested), when a step uses `actions/checkout`, because checkout can change file bytes. Script literals and `env`/`with` keys named `uses` are not action references;
- the closure of those scripts (Python imports, path strings and exact sibling data/license/entry-source filenames; paths named in shell, PowerShell and Nix files);
- for each `cargo build|test -p NAME`, the crate and its path dependencies, plus `Cargo.toml`, `Cargo.lock` and `rust-toolchain.toml` (dev-dependencies only for jobs that run tests);
- for each `.jai` file a step compiles, the stdlib modules it reads (from `jaic -deps` if a binary exists, else a static scan).

A Python literal naming an existing sibling file follows that file too (`HERE / "pin.json"`, a license, a Jai entry source). The graph uses indexed filenames: `git add -N` new inputs before inspecting a local graph.

`ci_changes.py` matches the changed files against each area's patterns and writes the `jobs=` and `<area>=` outputs `ci.yml` reads. If the computation fails, everything runs.

Hand-written policy in `ci_changes.py`:

| Table | Meaning |
| --- | --- |
| `NARROW` | The macOS sanitizer leg runs on pushes only for codegen, driver, sweep, native tooling and shared checkout-policy inputs. |
| `NARROW["tpde"]` | The `tpde` job (the `tpde` native and debug-information tests, on Linux x64) runs for `crates/tpde-sys`, `jaic-tpde`, `jaic-dwarf`, `jaic-native`, `jaic-cli` and the TPDE vendoring script, not for every crate the compiler depends on. |
| `NARROW["direct"]` | The `direct` job (the `direct` native and debug-information tests and the whole-program tests of `jaic-direct`, on Linux x64 with arm64 under qemu) runs for `jaic-direct`, `jaic-asm`, `jaic-object`, `jaic-codeview`, `jaic-dwarf`, `jaic-native`, `jaic-cli` and `test-support`. |
| `direct_default_matrix` | The `direct-default` job (the suite built with `-backend direct` through each runner's options, `tools/ci/direct_default.py`; non-blocking) runs where its computed inputs change: Linux x64 on pull requests and pushes, and Linux arm64, macOS arm64 and Windows x64 and arm64 too in the full tier. |
| `MANUAL_ONLY` | Focused acceptance jobs such as `images-ui-intel` run only when explicitly named in a manual `jobs=` request. |
| `OWN_PATHS_ONLY` | `sdl3` does not run for a workflow edit. |
| `PROSE`, `READ_BY_TESTS` | Docs-only changes skip the code jobs, except docs a test reads. Checkout policies are code inputs even under `docs/`. |

## Splitting work across jobs

**Compiler target checks.** Full-tier macOS (Apple silicon and Intel) divides the stdlib module/target checks and the cross-OS doc checks between its `rust` and `checks` jobs (`targets_part=2/2` and `1/2`). Objective-C selectors run only in the first share. `matrix.shard` still selects the whole native Rust suite on each full-tier Mac Rust job; the target steps use `matrix.targets_part` when set, else `matrix.shard`. When changing the matrix, update both target-step environment values together and keep a complete, disjoint set of shares per platform. `test_ci_changes.py` checks the shares.

**Producer suites.** Full-tier Intel macOS runs `tooling` and `bindings` on its catalogue job; the other producer suites stay with the native/interpreted/O2 Jacket run. Tooling rebuilds native tools that bindings reads, so keep them together (`check_stdlib_suites.py` runs them in one resource group). The `suites` matrix field selects the drivers. Keep each producer suite exactly once, keep the independent catalogue, Jacket and WebGPU coverage, and update `test_ci_changes.py` with the matrix.

**Jacket partitions.** `jacket_test` gives each platform a complete, disjoint set of `time:K/N` shares, balanced by the seconds in `tools/ci/test-times.json` (restored from the CI cache, see [jacket test](../../tools/jacket-test.md#partitions)); `all` is one full share. The job-count limits of the fast and full tiers still apply.

**Compiler build.** `stdlib-build` builds `jaic`, `jacket`, `jailint` and `jaifmt` once per platform in `stdlib_platforms` (debug and release) and uploads them as `stdlib-compiler-<platform>`; each `stdlib-runtime` leg downloads them into `target/` (the artifact's paths start there) and marks them executable. Add a program a leg needs to the artifact's `path` list, not to a leg's own `cargo build`. `stdlib_platforms` is empty when `stdlib-runtime` is not selected, which skips the build.

## Narrowing the stdlib tests

## Test times

`time:K/N` partitions deal the tests by the seconds each took, from a table the run restores from the Actions cache. Every test leg uploads the JUnit files of its `jacket test` runs as `jacket-test-times-<platform>-<leg>`, whatever happened to the rest of the run. `record-test-times` runs on `main` after the legs, cancelled or failed runs included, merges the files that exist with `tools/ci/test_times.py` over the table the run started with (so a run that lost legs, or ran only some tests, keeps the old time of the others) and saves the result. Unix legs and Windows legs have a table each, `test-times.json` and `test-times-windows.json`; Windows uses the Unix one before it has recorded its own. With no table every test weighs the same.

The Windows legs also pass `--partition-reserve`: the seconds each shard spends on steps that are not `jacket test` (the stdlib runtime step, the audio, TOML and example tests), averaged from two CI runs, so the shards finish together. Measure them again when those steps change. With no table they are converted to tests at about 0.76 s each.

**Windows compiler build.** `windows-stdlib-build` builds `jaic.exe` and `jacket.exe` once per CPU and uploads them as `windows-stdlib-compiler-<cpu>`; the `windows-stdlib` legs start with it, set up as it compiles, and fetch the artifact with `tools/ci/wait_for_compiler.py` (failing if the build job fails or takes over 40 minutes) into `target/<triple>/release/`. The list of builds is `windows_stdlib_builds` in `ci_changes.py`.

**macOS pushes.** The fast tier has one `stdlib-runtime` job per Mac (`platform_only`): the catalogue, the producer suites and `jacket test` limited to the modules written for macOS. `tools/ci/platform_modules.py` lists them: a module whose sources outside `tests/` name macOS APIs or `.MACOS`. The rest of the stdlib behaves the same on every host and Linux x64 runs it. The full tier runs everything on every Mac.

The `stdlib-runtime` legs run `jacket test` over the whole standard library (`tools/ci/stdlib_jacket_test.sh`). When a pull request, or a push to a branch other than `main` or `staging`, changes only stdlib `.jai` files (module sources and tests, which hold their golden outputs), at most 100 files, `ci_changes.py` writes them as the JSON `stdlib_changed` output. The leg passes it as `JACKET_TEST_CHANGED`, and `tools/ci/select_tests.py` asks `jacket test --list --list-target --changed FILE...` with each mode's exact arguments; the dependency graph is what each test program read when `jacket test` last compiled it, so CI keeps no module map. The `jacket test` compiles record those lists in the [dependency store](../changing/tools/jacket-test.md#dependency-store); the stdlib step caches that folder (`JACKET_TEST_DEPS_DIR`, saved on `main`, restored elsewhere), and a program with no entry is compiled once, in parallel, to fill it. The store is keyed by the `jaic` binary, so a change to the compiler starts it over. Each mode uses its own names as `--exact` filters before `--partition`. An empty native selection skips only that mode, since target-only WASM declarations may still be affected. A failed query runs the whole mode.

Everything else runs every test: any file outside those patterns (compiler, runtime, tools, CI config, a stdlib `.c`/`.h`/data file), pushes to `main`/`staging`, scheduled and manual runs, an undiffable range, and any failure of `jacket` or the script (exit 3). To force a full run on a branch, include a non-stdlib file in the change or run the workflow by hand. `Basic` and other widely imported modules select nearly everything on their own. The Windows and sanitizer `jacket test` steps and the `sdl3` jobs are not narrowed this way (`sdl3` stays own-paths-only).

## Wall time

Wall time is push to the last job finishing, queueing included. GitHub runs 40 jobs at once, 5 of them on macOS, so a run with more jobs than that queues, and a macOS job holds a cap slot during its setup as well as its tests.

- Keep the macOS legs few and long. Add to `stdlib_matrix(False)` in `tools/ci/ci_changes.py` with that in mind (`test_ci_changes.py` checks the count).
- Build once, download in the legs: `stdlib-build` restores the Rust cache of `stdlib-runtime` (`rust-cache-key`) so it starts warm.
- The native helper-library cache is its own entry per OS, CPU and LLVM version and restores the newest older entry when its key changes; each helper has an input stamp, so a change under `stdlib/internal/**` or `tools/` rebuilds only the helpers it affects.
- To measure a change: `gh workflow run ci.yml --ref BRANCH -f tier=fast`, then read each job's `created_at`, `started_at` and `completed_at` from `gh api repos/OWNER/REPO/actions/runs/ID/jobs`. Queue time is `started_at - created_at`.

## Changing job gating

- Gate another job: add its id to `GATED` in `job_inputs.py` and to an area in `ci_changes.py`; `ci.yml` gates it with `contains(fromJSON(needs.changes.outputs.jobs), 'ID')`.
- A path a step reaches only at run time: add it to `EXTRA`. Checkout policies belong to the shared `CHECKOUT_INPUTS` dependency instead of a fixture-specific exception. The action scanner follows block-style step mappings and local composite actions (`action.yml` or `action.yaml`), including nested composites; extend its focused controls if workflow step syntax changes.
- A new `cargo -p` crate in a gated job: add it to `CRATES` (the drift test says which).
- Inspect a job's inputs: `python3 tools/ci/job_inputs.py --print [JOB ...]`.
- Which diffs narrow the stdlib tests: `NARROW_STDLIB`, `FULL_REFS` and `NARROW_STDLIB_LIMIT` in `ci_changes.py`. How a test depends on a file is `crates/jacket/src/test/deps.rs`.
- What `platform_only` runs is whatever `platform_modules.py` finds; extend `PATTERNS` there for another OS's APIs.
- Tests: `test_job_inputs.py`, `test_ci_changes.py` and `test_select_tests.py`.

## Environment variables and tests

`ci_changes.py` reads the GitHub event variables (`GITHUB_EVENT_NAME`, `EVENT_BEFORE`, `SHA`, the pull request base). A push is diffed from `TESTED_SHA`, the branch's last commit whose check passed, when that commit is an ancestor; a newer push cancels a running check, so the cancelled push's files are still tested by the next one. Without it the diff starts at `EVENT_BEFORE`. `JAIC_DEPS_JAIC` names a `jaic` for the stdlib closure. `GITHUB_REF` decides the branch rule above; `JACKET_TEST_CHANGED` is read by `stdlib_jacket_test.sh`. `JACKET_TEST_DEPS_DIR` is the cached dependency store of the stdlib `jacket test` step. `JACKET_TEST_PLATFORM_ONLY` (set from the leg's `platform_only`) limits `stdlib_jacket_test.sh` to the host's modules.

The first Linux x64 TOML tooling leg runs `test_pins.py`, `test_job_inputs.py` and `test_ci_changes.py` once with its pinned Python, so pin, input-closure and matrix regressions have a job that needs no compiler matrix. Extend those modules when changing the matching CI behavior.

## Manual image jobs

`images-ui-intel` and `image-conformance` are manual-only: they run only when named in a `jobs=` request, never on push, pull request or nightly, and upload no artifacts.

```sh
gh workflow run ci.yml --ref BRANCH -f tier=fast -f jobs=test,stdlib-runtime,windows-native,scripting-wasm,docs,images-ui-intel,image-conformance
```

`images-ui-intel` runs on `macos-15-intel` (60 minutes) with the usual tool and native-library setup, in separate steps: runtime SIMD dispatch and cross-target Web macros, the portable foundation producer, filename-to-ICO native/WASI execution and UI image readback. `tools/ci/check_images_ui.py` runs the CPU and doc checks locally (`--jaic`, `--jacket`, `--output-root`): it records the host architecture, checks Linux/macOS/Windows x64 and ARM64 macros, runs dispatch interpreted and native O0/O2, and checks the three Web doc examples for each native OS. Extend its test list when the stage boundary changes. The UI runner skips explicitly when no hosted Metal adapter exists; that is build evidence, not GPU acceptance.

`image-conformance` runs the complete pinned image inventories on Linux in sanitized native, optimized native and WASI modes, plus independent encoder checks, with the pinned JPEG reference built from source. See [image codec coverage](image-conformance.md).
