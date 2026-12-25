#!/usr/bin/env python3
"""Decide which path-gated CI jobs run, and write `<area>=true|false` lines to $GITHUB_OUTPUT.

Pushes diff the pushed range, pull requests diff against their base, anything else (manual
runs, a new branch, a range that cannot be diffed) runs every area. An area is true when a changed
file is one of the inputs of its jobs, which job_inputs.py computes from ci.yml: the paths the
steps name, the scripts and Jai sources those read, and the crates they build (no path is listed
here). A change to ci.yml runs every area except those in OWN_PATHS_ONLY; a change to a composite
action runs the jobs that use it. `*` matches within a directory, `**` across them.
NARROW holds policy that narrows an area's computed inputs to the listed paths (`direct`,
`bindings`, and the macOS sanitizer leg, which runs on pushes only for the code that decides what the
sanitized binaries are). Windows never runs on pull requests (see main).
`stdlib_changed` is the JSON list of changed files when only stdlib module sources and golden
outputs changed on a pull request or a branch push (select_tests.py narrows the stdlib `jacket
test` runs to the tests they can affect), else empty. `code` is false when every changed file is prose (PROSE, minus the docs some test reads), so a
docs-only push skips the build and test jobs.

It also writes `full=true|false` (the tier, see test_matrix) and the `test_matrix` and
`stdlib_matrix` JSON the `test` and `stdlib-runtime` jobs expand, and `jobs=<JSON array>`: the ids in JOBS that run, which are the jobs whose area is true
(or that have none), narrowed to the comma-separated `$JOBS` of a manual run. MANUAL_ONLY
jobs require their explicit name even when every area runs. Every job of ci.yml
tests `contains(fromJSON(needs.changes.outputs.jobs), '<id>')`; a new job gets a row in JOBS, and
a gated one is added to job_inputs.GATED.

    python3 tools/ci/ci_changes.py          # reads GITHUB_EVENT_NAME, JOBS, EVENT_BEFORE, TESTED_SHA, BASE_SHA, SHA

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
| `NARROW["sanitizers-macos"]` | The macOS sanitizer leg runs on pushes only for codegen, driver, sweep, native tooling and shared checkout-policy inputs. |
| `NARROW["direct"]` | The `direct` job (the `direct` native and debug-information tests and the whole-program tests of `jaic-direct`, on Linux x64 with arm64 under qemu) runs for `jaic-direct`, `jaic-asm`, `jaic-isa`, `jaic-object`, `jaic-codeview`, `jaic-dwarf`, `jaic-native`, `jaic-cli` and `test-support`. |
| `NARROW["bindings"]` | The `bindings` job reads `tools/bindings`, `tools/developer_checks`, the stdlib `declarations*.jai` files, `bindings/any` and `stdlib/Bindings_Generator`. |
| `direct_default_matrix` | The `direct-default` job (the suite built with `-backend direct` through each runner's options, `tools/ci/direct_default.py`; only the Linux x64, Linux arm64 and macOS arm64 legs fail the run) runs where its computed inputs change: Linux x64 on pull requests and pushes, and Linux arm64, macOS arm64 and Windows x64 and arm64 too in the full tier. |
| `MANUAL_ONLY` | `images-ui-intel` and `image-conformance` run only when explicitly named in a manual `jobs=` request. |
| `OWN_PATHS_ONLY` | `bindings` does not run for a workflow edit. |
| `PROSE`, `READ_BY_TESTS` | Docs-only changes skip the code jobs, except docs a test reads. Checkout policies are code inputs even under `docs/`. |
| `PAGES` | A change to the extension pages and no other code runs only the `test` leg `jai`, whose policy tests build and run their programs. |

## Splitting work across jobs

**Compiler target checks.** A check runs once for each answer it can give. `jaic -check -os <os> -cpu <cpu>` over the stdlib (`stdlib_targets`) names its CPU, so Linux x64 covers every target; the full tier's Macs check the `macos-*` targets alone (`JACKET_STDLIB_TARGETS_OS`), where compile-time code can call macOS, and the Objective-C selectors against its runtime. `jacket test --check-only --os <os>` checks for the host's CPU, so it runs on Linux x64 and Linux arm64. The Jai lint of the other targets (`lint-windows`, `lint-macos`) runs on Linux x64, and `lint-macos` also on Linux arm64 for macOS on arm64. `test_ci_changes.py` checks the shares and where each runs.

**Producer suites.** Full-tier Intel macOS runs `tooling` and `bindings` on its catalogue job; the other producer suites stay with the native/interpreted/O2 Jacket run. Tooling rebuilds native tools that bindings reads, so keep them together (`check_stdlib_suites.py` runs them in one resource group). The `suites` matrix field selects the drivers. Keep each producer suite exactly once, keep the independent catalogue, Jacket and WebGPU coverage, and update `test_ci_changes.py` with the matrix.

**Jacket partitions.** `jacket_test` gives each platform a complete, disjoint set of `time:K/N` shares, balanced by the seconds in the test-times table (restored from the CI cache, see Test times); `all` is one full share. The job-count limits of the fast and full tiers still apply.

**Compiler build.** `stdlib-build` (the job named "stdlib compiler build") builds `jaic`, `jacket`, `jailint` and `jaifmt` (`tools/ci/build_stdlib_compiler.sh`) once per platform in `stdlib_platforms` (Linux, and Intel macOS in the full tier) and uploads them as `stdlib-compiler-<platform>`. The Linux `stdlib-runtime` legs start with it and fetch the artifact with `tools/ci/wait_for_compiler.py` into `target/`; they do not wait for another platform's build. An arm64 Mac leg runs the script itself: a build job of its own would queue for one of the few Macs before the leg queues again. The Intel legs (`stdlib_intel_matrix`) are the job `stdlib-runtime-intel`, with the same steps and `needs: stdlib-build`: the build does not fit their time limit. Add a program a leg needs to the artifact's `path` list and to the script, not to a leg's own `cargo build`. `stdlib_platforms` is empty when `stdlib-runtime` is not selected, which skips the build.

**Windows compiler build.** `windows-stdlib-build` builds `jaic.exe` and `jacket.exe` once per CPU and uploads them as `windows-stdlib-compiler-<cpu>`; the `windows-stdlib` legs start with it, set up as it compiles, and fetch the artifact with `tools/ci/wait_for_compiler.py` (failing if the build job fails or takes over 40 minutes) into `target/<triple>/release/`. The list of builds is `windows_stdlib_builds` in `ci_changes.py`.

**macOS pushes.** The fast tier has one `stdlib-runtime` job per Mac (`platform_only`): the catalogue, the producer suites and `jacket test` limited to the modules written for macOS. `tools/ci/platform_modules.py` lists them: a module whose sources outside `tests/` name macOS APIs or `.MACOS`. The rest of the stdlib behaves the same on every host and Linux x64 runs it. The full tier runs everything on every Mac. On Intel it splits `jacket test` between the `suites` job and a job of its own (`time:1/2` and `time:2/2`): together they were more than one job's time limit.

## Test times

`time:K/N` partitions deal the tests by the seconds each took, from a table the run restores from the Actions cache. Every test leg uploads the JUnit files of its `jacket test` runs as `jacket-test-times-<platform>-<leg>`, whatever happened to the rest of the run. `record-test-times` runs on `main` after the legs, cancelled or failed runs included, merges the files that exist with `tools/ci/test_times.py` over the table the run started with (so a run that lost legs, or ran only some tests, keeps the old time of the others) and saves the result. Unix legs and Windows legs have a table each, `test-times.json` and `test-times-windows.json`; Windows uses the Unix one before it has recorded its own. With no table every test weighs the same.

The Windows legs also pass `--partition-reserve`: the seconds each shard spends on steps that are not `jacket test` (the stdlib runtime step, the audio, TOML and example tests), so the shards finish together. The values are in the `windows-stdlib` job of `ci.yml`; measure them again when those steps change.

## Narrowing the stdlib tests

The `stdlib-runtime` legs run `jacket test` over the whole standard library (`tools/ci/stdlib_jacket_test.sh`). When a pull request, or a push to a branch other than `main` or `staging`, changes only stdlib `.jai` files (module sources and tests, which hold their golden outputs), at most 100 files, `ci_changes.py` writes them as the JSON `stdlib_changed` output. The leg passes it as `JACKET_TEST_CHANGED`, and `tools/ci/select_tests.py` asks `jacket test --list --list-target --changed FILE...` with each mode's exact arguments; the dependency graph is what each test program read when `jacket test` last compiled it, so CI keeps no module map. The `jacket test` compiles record those lists in the dependency store; the stdlib step caches that folder (`JACKET_TEST_DEPS_DIR`, saved on `main`, restored elsewhere), and a program with no entry is compiled once, in parallel, to fill it. The store is keyed by the `jaic` binary, so a change to the compiler starts it over. Each mode uses its own names as `--exact` filters before `--partition`. An empty native selection skips only that mode, since target-only WASM declarations may still be affected. A failed query runs the whole mode.

Everything else runs every test: any file outside those patterns (compiler, runtime, tools, CI config, a stdlib `.c`/`.h`/data file), pushes to `main`/`staging`, scheduled and manual runs, an undiffable range, and any failure of `jacket` or the script (exit 3). To force a full run on a branch, include a non-stdlib file in the change or run the workflow by hand. `Basic` and other widely imported modules select nearly everything on their own. The Windows and sanitizer `jacket test` steps are not narrowed this way.

## Wall time

Wall time is push to the last job finishing, queueing included. GitHub caps the jobs that run at once, macOS jobs more tightly, so a run with more jobs than the cap queues, and a macOS job holds a cap slot during its setup as well as its tests.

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
`images-ui-intel` runs on `macos-15-intel` with the usual tool and native-library setup, in separate steps: runtime SIMD dispatch and cross-target Web macros, the portable foundation producer, filename-to-ICO native/WASI execution and UI image readback. `tools/ci/check_images_ui.py` runs the CPU and doc checks locally (`--jaic`, `--jacket`, `--output-root`): it records the host architecture, checks Linux/macOS/Windows x64 and ARM64 macros, runs dispatch interpreted and native O0/O2, and checks the three Web doc examples for each native OS.

`image-conformance` runs the complete pinned image inventories on Linux in sanitized native, optimized native and WASI modes, plus independent encoder checks, with the pinned JPEG reference built from source.
"""

import json
import os
import re
import subprocess
import sys

import job_inputs
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.platforms import WINDOWS_TRIPLES

# A change to the workflow runs every area but OWN_PATHS_ONLY; the actions a job uses are among
# its inputs.
SELF = r".github/workflows/ci\.yml"

# Every job of ci.yml with the area that gates it (None: always, subject to a manual run's list).
JOBS = {
    "docs": None,
    "fuzz-regressions": "code",
    "dependency-hygiene": "code",
    "scripting-wasm": "code",
    "test": "code",
    "vscode-extension": "code",
    "doc-site-assets": "site-assets",
    "tools-scripts": "tools-scripts",
    "neovim-plugin": "code",
    "emacs-package": "code",
    "stdlib-runtime": "code",
    "images-ui-intel": None,
    "image-conformance": None,
    "grpc-interop": "grpc",
    "upstream-smoke": "code",
    "sanitizers": "code",
    # Not a job of its own: the macOS leg of `sanitizers`.
    "sanitizers-macos": "sanitizers-macos",
    "direct": "direct",
    "direct-default": "direct-default",
    "bindings-macos": "bindings",
    "clipboard-linux": "clipboard",
    "nix": "nix",
    "shellcheck": "shell",
    "install-sh": "packaging",
    "install-ps1": "packaging",
    "homebrew": "packaging",
    "scoop": "packaging",
    "windows-cross": "windows",
    "windows-run-cross": None,
    "windows-native": "windows",
    "windows-stdlib": "windows",
    "windows-smoke": "windows",
    "windows-gui": "windows",
    "linux-gui": "linux-gui",
    "macos-gui": "macos-gui",
}

# Focused acceptance jobs require an explicit jobs= request, never default push/PR work.
MANUAL_ONLY = {"images-ui-intel", "image-conformance"}

# The two tiers. Pushes and pull requests run the fast tier, which aims to finish in ten minutes:
# platform-neutral work runs once, on Linux x64, and the long suites are spread over several jobs.
# The nightly run (and a manual run, unless its `tier` input is `fast`) is the full tier, which adds
# everything the fast tier leaves out: Linux arm64 and macOS Intel, -O2 sweeps, sanitizer -O2, the
# macOS tooling and language-server tests, and the native tests built in four parts.
X64 = {"platform": "linux-x64", "runner": "ubuntu-24.04", "architecture": "x86_64"}
ARM = {"platform": "linux-arm64", "runner": "ubuntu-24.04-arm", "architecture": "aarch64"}
MAC = {"platform": "macos-arm64", "runner": "macos-15", "architecture": "arm64"}
INTEL = {"platform": "macos-x64", "runner": "macos-15-intel", "architecture": "x86_64"}

# On macOS the fast tier runs only the crates whose tests depend on the host: the compiler, its
# backend and the test runner.
HOST_CRATES = "package(jaic-cli) | package(jaic-llvm) | package(jaic-native) | package(jaic-backend) | package(jaic) | package(jaic-syntax) | package(jaic-isa) | package(jacket)"
# The WebAssembly target tests run node on whatever the host is and build the same modules everywhere,
# so only the Linux x64 legs run them.
NOT_WASM = "not test(wasm_target)"


def shards(count):
    return [f"{k}/{count}" for k in range(1, count + 1)]


# GitHub runs only a few macOS jobs at once, and every job repeats the setup and the build, so each
# macOS host runs few, long jobs: one job per host takes the work that shares a build (below). The
# timeout is the job's, in minutes.
MACOS_TIMEOUT = 150


# Linux checks the stdlib for every target and type-checks its tests for every OS in this many
# parts, each about 30 minutes on CI against the job's 45.
TARGETS_PARTS = 5


def leg(host, part, shard="1/1", parts=None, **extra):
    """A leg of the `test` job. `parts` lists the parts whose steps the leg runs, as ",a,b," (the
    steps test `contains(matrix.parts, ',a,')`); it is the leg's own `part` unless a leg merges several."""
    return dict(host, part=part, shard=shard, parts=f",{parts or part},", **extra)


def test_matrix(full):
    """The legs of the `test` job: `part` names the leg and `parts` picks its steps, `shard` is the
    share of the tests. The other hosts leave out what does not depend on the host: the WebAssembly
    target tests (NOT_WASM), the policy tests and Jai format check (the `jai` leg) and the native
    tests built in four parts (`split`, on Linux arm64 only). A macOS host runs two jobs: `rust`
    (the whole test suite, formatted and linted once) and `checks` (the stdlib check for the macOS
    targets and the backend agreement, which share one debug build of jaic).

    What a check says depends on the host only as far as the code it runs at compile time does, or the
    CPU it is left to choose, so each runs where it says something new. The stdlib target check names
    every CPU: Linux x64 runs it whole, and a Mac runs the macOS targets, where compile-time code can
    call macOS. Tests and doc examples are checked for the host's CPU: Linux x64 and Linux arm64. The
    Jai lint of a macOS CPU is `lint-macos` on the Linux of that CPU."""
    # The language server's scale and editor-session budgets take about eight minutes, so they run on the last share:
    # the first one also formats, lints and checks the debuggers.
    legs = [leg(X64, "rust", s, **({"lsp_budgets": True} if s == "6/6" else {})) for s in shards(6)]
    legs += [leg(X64, "targets", s) for s in shards(TARGETS_PARTS)]
    parts = ("jai", "lint", "portability", "lint-windows", "lint-macos", "diff")
    legs += [leg(X64, part) for part in parts]
    if not full:
        return legs + [
            leg(MAC, "rust", s, expr=f"({HOST_CRATES}) & {NOT_WASM}") for s in shards(2)
        ]
    # The cross-target stdlib runs: wasm32 under node; i686, which the runner runs itself, with the
    # compiler built for it; and s390x, armv7 and powerpc64 under qemu (`cross`). One leg for all
    # but wasm32 outlasts its time limit.
    legs += [leg(X64, part) for part in ("wasm32", "i686", "cross")]
    legs += [leg(ARM, "rust", s, expr=NOT_WASM) for s in shards(3)]
    # Whole, the target check is one test that outlasts its 10 minutes on Linux arm64.
    legs += [leg(ARM, "targets", s) for s in shards(TARGETS_PARTS)]
    legs += [leg(ARM, part) for part in ("lint", "lint-macos", "diff", "split")]
    for host in (MAC, INTEL):
        rust = leg(host, "rust", expr=NOT_WASM, timeout=MACOS_TIMEOUT)
        checks = leg(host, "checks", parts="targets,diff", timeout=MACOS_TIMEOUT)
        legs.extend([rust, checks])
    return legs


# The producer suites (tools/stdlib/check_stdlib_suites.py) but `tooling`, which takes longest and
# has legs of its own.
SUITES = "portable platform audio window"
# The tooling suite runs in this many parts, each about five minutes on CI.
TOOLING_PARTS = 4


def stdlib_matrix(full):
    """The legs of `stdlib-runtime`: `shard` is a share of the catalogue, with `modes` its
    stdlib_runtime.py modes and `o2` whether it reruns them at -O2, or names a leg that runs the
    producer suites in `suites` (the `suites` leg also runs the WebGPU checks). The WebAssembly modes and
    the `jacket test` wasm runs do not depend on the host, so only Linux x64 has them. `jacket_test`
    is the share of `jacket test` a leg runs: `tooling` legs take their part of the tests, and the
    `suites` leg runs them all on a platform with no `tooling` legs."""
    everything = "interp,native,wasm-interp,wasm-native"

    def suite_legs(platform, names):
        wasm = platform == "linux-x64"
        legs = [
            dict(
                platform=platform,
                shard="suites",
                suites=SUITES,
                wasm=wasm,
                jacket_test="" if "tooling" in names else "all",
                # The standard library's coverage is measured once, on the platform that has the most tests.
                coverage=platform == "linux-x64",
                # So is the glTF sample-model test, whose models are a 1.1 GB download.
                gltf_samples=platform == "linux-x64",
            )
        ]
        for name in names:
            if name == "tooling":
                # check_developer_tools.py splits its tests across these legs (JACKET_TOOLING_PART).
                legs += [
                    dict(
                        platform=platform,
                        shard=f"tooling {k} of {TOOLING_PARTS}",
                        suites=name,
                        tooling_part=f"{k}/{TOOLING_PARTS}",
                        jacket_test=f"time:{k}/{TOOLING_PARTS}",
                        wasm=wasm,
                    )
                    for k in range(1, TOOLING_PARTS + 1)
                ]
            else:
                legs.append(dict(platform=platform, shard=name, suites=name))
        return legs

    if not full:
        legs = [
            dict(platform="linux-x64", shard=s, modes=everything, o2=False)
            for s in shards(3)
        ]
        # A macOS job costs more of the cap than it runs: the setup and builds take eight
        # minutes, the catalogue about one. So macOS has one job, with the catalogue, the producer
        # suites and the tests of the modules written for macOS (`platform_only`).
        mac = suite_legs("macos-arm64", ())
        mac[0].update(modes="interp,native", o2=False, platform_only=True)
        return legs + suite_legs("linux-x64", ("tooling",)) + mac
    legs = []
    for platform in ("linux-x64", "linux-arm64"):
        modes = everything if platform == "linux-x64" else "interp,native"
        legs += [
            dict(platform=platform, shard=s, modes=modes, o2=True) for s in shards(2)
        ]
        legs += suite_legs(platform, ("tooling",))
    for platform in ("macos-arm64", "macos-x64"):
        # Two jobs per Mac, with all Jacket modes together; Intel splits `jacket test` into a third. Its tooling uses the
        # catalogue job so the full Jacket run leaves it a budget.
        catalogue = dict(
            platform=platform,
            shard="1/1",
            modes="interp,native",
            o2=True,
            timeout=MACOS_TIMEOUT,
        )
        producers = f"{SUITES} tooling"
        if platform == "macos-x64":
            catalogue["suites"] = "tooling"
            producers = SUITES
        legs.append(catalogue)
        suites = dict(
            platform=platform,
            shard="suites",
            suites=producers,
            jacket_test="all",
            timeout=MACOS_TIMEOUT,
        )
        legs.append(suites)
        if platform == "macos-x64":
            # On the Intel runners `jacket test` alone takes over half the timeout, so it is split: each
            # test runs in exactly one of the two.
            suites["jacket_test"] = "time:1/2"
            legs.append(
                dict(platform=platform, shard="jacket test 2 of 2", jacket_test="time:2/2", timeout=MACOS_TIMEOUT)
            )
    return legs


def stdlib_platforms(full):
    """The platforms `stdlib-build` builds the compiler for, once each, in matrix order: those whose legs download
    it, Linux and Intel macOS. An arm64 Mac leg builds its own."""
    return list(dict.fromkeys(leg["platform"] for leg in stdlib_matrix(full) if leg["platform"] != "macos-arm64"))


def sanitizer_matrix(full, macos):
    """The legs of `sanitizers`. The fast tier runs only the corpus and compiler sweep at -O0, a
    few minutes, in one job per host; the stdlib under ASan (about 18 minutes a shard) is the full
    tier's. The full tier takes four Linux shards for -O0 and -O2, so each fits the job's time
    limit, and on macOS -O0 in two shards (one took 41 to 45 of its 45 minutes) and -O2 in one."""
    if not full:
        hosts = ["ubuntu-24.04"] + (["macos-15"] if macos else [])
        return [dict(runner=runner, shard="1/1") for runner in hosts]
    legs = [dict(runner="ubuntu-24.04", shard=s) for s in shards(4)]
    legs += [dict(runner="macos-15", shard=s, mode="O0") for s in shards(2)]
    legs.append(dict(runner="macos-15", shard="1/1", mode="O2"))
    return legs


# The runner, Visual Studio arch and MinGW toolchain of each Windows CPU; the triple comes from
# toolkit.platforms.
_WINDOWS_HOSTS = {
    "x64": dict(runner="windows-2025", vs_arch="amd64", mingw="MinGW-w64"),
    "arm64": dict(runner="windows-11-arm", vs_arch="arm64", mingw="llvm-mingw"),
}
WINDOWS = {
    cpu: dict(host, triple=WINDOWS_TRIPLES[f"windows-{cpu}"])
    for cpu, host in _WINDOWS_HOSTS.items()
}


def windows_stdlib_matrix(full):
    """The legs of `windows-stdlib`: the fast tier skips the -O2 rerun and arm64, and splits x64
    more finely. Full-tier x64 runs both passes, so it takes four shards to fit its time limit."""
    timeouts = {"x64": 50, "arm64": 80}
    counts = {"x64": 4, "arm64": 2} if full else {"x64": 5}
    return [
        dict(cpu=cpu, shard=s, o2=full, timeout=timeouts[cpu], **WINDOWS[cpu])
        for cpu in windows_cpus(full)
        for s in shards(counts[cpu])
    ]


def windows_stdlib_builds(full):
    """The compiler builds `windows-stdlib` shares: one per CPU its legs run on."""
    return [dict(cpu=cpu, **WINDOWS[cpu]) for cpu in windows_cpus(full)]


def windows_cpus(full):
    """Windows arm64 runs only in the full tier: the fast tier is bound by how many jobs GitHub
    runs at once, and x64 covers the Windows code paths."""
    return ["x64", "arm64"] if full else ["x64"]


def windows_native_matrix(full):
    """The legs of `windows-native`: `programs` and `graphics` per CPU, and in the full tier `suites` on
    x64, jaic's integration tests and jaic-llvm's tests."""
    timeouts = {"x64": 30, "arm64": 60}
    return [
        dict(
            cpu=cpu,
            part=part,
            mesa_dir="target/mesa-driver",
            timeout=timeouts[cpu],
            **WINDOWS[cpu],
        )
        for cpu in windows_cpus(full)
        for part in ("programs", "graphics", "suites")
        if part != "suites" or (full and cpu == "x64")
    ]


def windows_cross_matrix(full):
    """The legs of `windows-cross` and `windows-run-cross`: a third of the programs each
    (windows_cross.py --shard; the first also builds the shared fixtures)."""
    return [
        dict(cpu=cpu, shard=str(k), **WINDOWS[cpu])
        for cpu in windows_cpus(full)
        for k in (1, 2, 3)
    ]


def direct_matrix(full):
    """The legs of `direct`: Linux x64, which also runs arm64 Linux under qemu (`full` changes nothing)."""
    return [dict(X64)]


def direct_default_matrix(full):
    """The legs of `direct-default`: Linux x64, which also runs arm64 Linux under qemu; the full
    tier adds Linux arm64, macOS arm64 and x64, and Windows x64 and arm64."""
    legs = [dict(X64)]
    if full:
        legs += [dict(ARM), dict(MAC), dict(INTEL)]
        legs += [dict(WINDOWS[cpu], cpu=cpu, platform=f"windows-{cpu}") for cpu in ("x64", "arm64")]
    return legs


# Areas too costly to run whenever the workflow or an action changes.
OWN_PATHS_ONLY = {"bindings"}

# The job of ci.yml whose inputs decide a JOBS id that is no job of its own (the macOS leg).
INPUT_JOB = {"sanitizers-macos": "sanitizers"}

# Policy narrowing an area's computed inputs: a changed file selects the area only when it is an
# input and also matches one of these. macOS ASan is slot-limited and the slowest sanitizer leg:
# on pushes it runs only for the code that decides what the sanitized binaries are (code
# generation, the driver, the sweep and its inputs, the toolchain); Linux ASan runs on every push,
# and nightly/manual runs do both.
NARROW = {
    # `-backend direct` is Rust only: it runs for the crates that make its objects and the driver.
    "direct": [
        *job_inputs.CHECKOUT_INPUTS,
        "crates/jaic-direct/**",
        "crates/jaic-asm/**",
        "crates/jaic-isa/**",
        "crates/jaic-object/**",
        "crates/jaic-codeview/**",
        "crates/jaic-dwarf/**",
        "crates/jaic-native/**",
        "crates/jaic-cli/**",
        "crates/test-support/**",
        "Cargo.lock",
        "rust-toolchain.toml",
    ],
    # The check reads the generator, the headers it lists and the declarations it writes.
    "bindings": [
        *job_inputs.CHECKOUT_INPUTS,
        "tools/bindings/**",
        "tools/developer_checks/**",
        "stdlib/**/declarations*.jai",
        "bindings/any/**",
        "stdlib/Bindings_Generator/**",
    ],
    "sanitizers-macos": [
        *job_inputs.CHECKOUT_INPUTS,
        "crates/jaic-llvm/**",
        "crates/jaic-native/**",
        "crates/jaic-backend/**",
        "crates/jaic-cli/src/**",
        "crates/jaic-cli-args/src/**",
        "crates/argdef/src/**",
        "crates/argdef-derive/src/**",
        "crates/structeq/src/**",
        "crates/structeq-derive/src/**",
        "crates/jaic/src/**",
        "crates/jaic-syntax/src/**",
        "crates/jaic-isa/src/**",
        "tools/differential/**",
        "tools/native_libs/**",
        "corpus/**",
        "Cargo.lock",
        "rust-toolchain.toml",
    ],
}

# Prose no build or test reads. Jailint's rules test reads its doc.
PROSE = ["docs/**", "*.md", ".github/*.md"]
READ_BY_TESTS = ["docs/tools/jailint.md", "docs/extensions/*.md"]
# The extension pages' programs are run by one leg's policy tests (tools/ci/check_extension_programs.py).
PAGES = ["docs/extensions/*.md"]


# What a change must be for the stdlib's `jacket test` runs to narrow to the tests it can affect
# (select_tests.py asks jacket which): module sources, which hold the expected output of golden
# tests. Anything else, in or out of stdlib, runs every test. Integration branches run every test too.
NARROW_STDLIB = ["stdlib/**.jai"]
FULL_REFS = {"refs/heads/main", "refs/heads/staging"}
# `jacket test --changed` takes one flag per file: a large change is not worth narrowing.
NARROW_STDLIB_LIMIT = 100


def stdlib_changed(files, env):
    """The JSON list of changed files `jacket test --changed` narrows the stdlib runs to, or ""
    (every test) unless this is a pull request or a push to a branch other than main whose
    diff is only NARROW_STDLIB files."""
    event = env.get("GITHUB_EVENT_NAME", "")
    ref = env.get("GITHUB_REF", "refs/heads/main")
    narrows = event == "pull_request" or (event == "push" and ref not in FULL_REFS)
    if not files or len(files) > NARROW_STDLIB_LIMIT or not narrows:
        return ""
    rx = compile_patterns(NARROW_STDLIB)
    return json.dumps(files) if all(rx.match(f) for f in files) else ""


def regex(pattern):
    out = ""
    i = 0
    while i < len(pattern):
        if pattern.startswith("**", i):
            out += ".*"
            i += 2
        elif pattern[i] == "*":
            out += "[^/]*"
            i += 1
        else:
            out += re.escape(pattern[i])
            i += 1
    return out


def compile_patterns(patterns, extra=None):
    alternatives = [regex(p) for p in patterns] + ([extra] if extra else [])
    return re.compile("^(" + "|".join(alternatives) + ")$")


def matches(patterns, files, workflow=True):
    rx = compile_patterns(patterns, SELF if workflow else None)
    return any(rx.match(f) for f in files)


def area_jobs(area):
    """The ci.yml jobs whose inputs decide `area`."""
    return [INPUT_JOB.get(job, job) for job, owner in JOBS.items() if owner == area]


def input_areas():
    """The areas gated on computed inputs: every JOBS area but `code`."""
    return sorted({area for area in JOBS.values() if area and area != "code"})


def area_patterns(area, repo, workflow_text, graph=None, jaic=None, crates=None):
    """The input patterns of `area`: the union of its jobs' computed inputs (workflow files only
    where the area is not OWN_PATHS_ONLY)."""
    found = set()
    for job in area_jobs(area):
        found |= job_inputs.inputs(
            job, repo, workflow_text, graph, crates=crates, jaic=jaic
        )
    if area in OWN_PATHS_ONLY:
        found = {p for p in found if not p.startswith(".github/")}
    return job_inputs.collapse(found)


def area_changed(area, patterns, files):
    """Whether a changed file selects `area` (its inputs, narrowed by NARROW)."""
    narrow = NARROW.get(area)
    workflow = SELF if area not in OWN_PATHS_ONLY else None
    inputs = compile_patterns(patterns, workflow)
    narrowed = compile_patterns(narrow, workflow) if narrow else None
    return any(
        inputs.match(f) and (narrowed is None or narrowed.match(f)) for f in files
    )


def code_changed(files):
    prose, read = compile_patterns(PROSE), compile_patterns(READ_BY_TESTS)
    checkout = compile_patterns(job_inputs.CHECKOUT_INPUTS)
    return any(checkout.match(f) or not prose.match(f) or read.match(f) for f in files)


def pages_only(files):
    """Whether the code changed only in the extension pages, so that only the leg that runs them is needed."""
    if files is None:
        return False
    pages = compile_patterns(PAGES)
    return any(pages.match(f) for f in files) and not code_changed([f for f in files if not pages.match(f)])


def pages_selection(jobs):
    """`jobs` without the code jobs that don't run the extension pages' programs, and the `test` legs that do."""
    kept = [job for job in jobs if JOBS[job] != "code" or job == "test"]
    legs = [leg for leg in test_matrix(False) if leg["part"] == "jai"]
    return kept, legs


def push_base(tested, before, head):
    """The commit a push is diffed against: the branch's last commit whose CI passed (`tested`)
    when it is an ancestor of `head`, else the commit before the push. A newer push cancels a
    running check, so diffing from `before` alone would never test the cancelled push's files.

    >>> push_base("", "0000000", "HEAD") is None
    True
    """
    for base in (tested, before):
        if not base or set(base) == {"0"}:
            continue
        ancestor = subprocess.run(
            ["git", "merge-base", "--is-ancestor", base, head], capture_output=True
        )
        if ancestor.returncode == 0:
            return base
    return None


def changed_files(env):
    event = env.get("GITHUB_EVENT_NAME", "")
    if event == "push":
        head = env.get("SHA", "HEAD")
        base = push_base(env.get("TESTED_SHA", ""), env.get("EVENT_BEFORE", ""), head)
        if not base:
            return None
        spec = f"{base}..{head}"
    elif event == "pull_request":
        spec = f"{env.get('BASE_SHA', '')}...{env.get('SHA', 'HEAD')}"
    else:
        return None
    result = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", spec], capture_output=True, text=True, encoding="utf-8"
    )
    return result.stdout.split() if result.returncode == 0 else None


def selected_jobs(results, requested):
    """Select automatic jobs by area; manual-only jobs also need an explicit request."""
    wanted = {name.strip() for name in requested.split(",") if name.strip()}
    return [
        job
        for job, area in JOBS.items()
        if (not wanted or job in wanted)
        and (job not in MANUAL_ONLY or job in wanted)
        and (area is None or results[area])
    ]


def area_results(files):
    """{area: whether it runs} for the changed `files` (`None`: all of them). If the inputs
    cannot be computed every area runs, which only costs minutes."""
    if files is None:
        return {area: True for area in input_areas()}
    try:
        repo = job_inputs.Repo()
        workflow_text = repo.read(job_inputs.WORKFLOW)
        graph = job_inputs.crate_graph(repo)
        jaic = os.environ.get("JAIC_DEPS_JAIC")
        return {
            area: area_changed(
                area, area_patterns(area, repo, workflow_text, graph, jaic), files
            )
            for area in input_areas()
        }
    except Exception as error:
        print(
            f"ci_changes: cannot compute the job inputs ({error!r}); running every area",
            file=sys.stderr,
        )
        return {area: True for area in input_areas()}


def main():
    env = os.environ
    files = changed_files(env)
    event = env.get("GITHUB_EVENT_NAME", "")
    results = area_results(files)
    results["code"] = files is None or code_changed(files)
    if event == "pull_request":
        # Policy, not inputs: the Windows jobs run on pushes to main and staging and on manual runs.
        results["windows"] = False
    lines = [f"{area}={str(value).lower()}" for area, value in results.items()]
    jobs, pages_legs = selected_jobs(results, env.get("JOBS", "")), None
    if pages_only(files):
        jobs, pages_legs = pages_selection(jobs)
    lines.append("jobs=" + json.dumps(jobs))
    full = event == "schedule" or (
        event == "workflow_dispatch" and env.get("TIER", "full") != "fast"
    )
    lines.append(f"full={str(full).lower()}")
    lines.append("stdlib_changed=" + stdlib_changed(files, env))
    lines.append("test_matrix=" + json.dumps(pages_legs or test_matrix(full)))
    stdlib = stdlib_matrix(full)
    lines.append("stdlib_matrix=" + json.dumps([leg for leg in stdlib if leg["platform"] != "macos-x64"]))
    runtime = "stdlib-runtime" in jobs
    intel = [leg for leg in stdlib if leg["platform"] == "macos-x64"]
    lines.append("stdlib_intel_matrix=" + json.dumps(intel if runtime else []))
    lines.append("stdlib_platforms=" + json.dumps(stdlib_platforms(full) if runtime else []))
    macos_asan = "sanitizers-macos" in jobs
    lines.append("direct_matrix=" + json.dumps(direct_matrix(full)))
    lines.append("direct_default_matrix=" + json.dumps(direct_default_matrix(full)))
    lines.append("sanitizer_matrix=" + json.dumps(sanitizer_matrix(full, macos_asan)))
    lines.append("windows_stdlib_matrix=" + json.dumps(windows_stdlib_matrix(full)))
    windows_stdlib = "windows-stdlib" in jobs
    lines.append("windows_stdlib_builds=" + json.dumps(windows_stdlib_builds(full) if windows_stdlib else []))
    lines.append("windows_native_matrix=" + json.dumps(windows_native_matrix(full)))
    lines.append("windows_cross_matrix=" + json.dumps(windows_cross_matrix(full)))
    print("\n".join(lines))
    if env.get("GITHUB_OUTPUT"):
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
