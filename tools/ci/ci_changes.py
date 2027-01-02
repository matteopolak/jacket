#!/usr/bin/env python3
"""Decide which jobs of ci.yml run, and write them and their matrices to $GITHUB_OUTPUT.

    python3 tools/ci/ci_changes.py          # reads GITHUB_EVENT_NAME, JOBS, TIER, EVENT_BEFORE, TESTED_SHA, BASE_SHA, SHA

There are two tiers. A push or a pull request runs the fast tier: with the other workflows a push starts, at most 30
machines, each done within 30 minutes (a push that edits several modules with a conformance suite starts a few more). The nightly run and a manual run (unless its `tier` input is `fast`) are the
full tier, which runs every job but MANUAL_ONLY; run it on `main` before a release.

`jobs=<JSON array>` lists the ids that run: FAST in the fast tier, FAST and FULL_ONLY in the full one, narrowed to the
comma-separated `$JOBS` of a manual run. A job named there runs in either tier. A change to prose alone (PROSE, minus
the docs a test reads) runs only `checks`, and a change to the extension pages adds the `test` leg `jai`, whose policy
tests build and run their programs. Windows never runs on pull requests. Every job of ci.yml tests
`contains(fromJSON(needs.changes.outputs.jobs), '<id>')`; a new job gets a row in FAST or FULL_ONLY.

`full=true|false` is the tier, for the steps only the full tier runs, and each `<job>_matrix` the legs of that job.

A push is diffed from `TESTED_SHA`, the branch's last commit whose check passed, when that commit is an ancestor; a
newer push cancels a running check, so the cancelled push's files are still tested by the next one. Without it the diff
starts at `EVENT_BEFORE`.

## What only the full tier runs

Every job in FULL_ONLY (packaging, the windowed programs, the bindings of the macOS SDK, the cross builds, the browser
engine, the upstream projects, the suite on every platform with `-backend direct`), and of the others:

- Linux arm64, Intel macOS and Windows arm64.
- The language server's tests on Windows.
- The stdlib's tests at `-O2`, and on Windows interpreted; the stdlib under ASan, and every sanitizer on macOS.
- The stdlib's tests and doc examples type-checked for each other OS, the Jai lint for another OS, and the stdlib run
  on wasm32, i686, s390x, armv7 and powerpc64.
- The stdlib's coverage and the glTF sample models.
- Every program of `jaic-direct` on x64, arm64 and wasm.

## Splitting work across jobs

**Compiler target checks.** A check runs once for each answer it can give. `jaic -check -os <os> -cpu <cpu>` over the stdlib (`stdlib_targets`) names its CPU, so Linux x64 covers every target; the full tier's Macs check the `macos-*` targets alone (`JACKET_STDLIB_TARGETS_OS`), where compile-time code can call macOS, and the Objective-C selectors against its runtime. `jacket test --check-only --os <os>` checks for the host's CPU, so it runs on Linux x64 and Linux arm64. The Jai lint of the other targets (`lint-windows`, `lint-macos`) runs on Linux x64, and `lint-macos` also on Linux arm64 for macOS on arm64.

**Producer suites.** Full-tier Intel macOS runs `tooling` on its catalogue job; the other producer suites stay with the native/interpreted/O2 Jacket run. The `suites` matrix field selects the drivers. Keep each producer suite exactly once per platform.

**Jacket partitions.** `jacket_test` gives each platform a complete, disjoint set of `time:K/N` shares, balanced by the seconds in the test-times table (restored from the CI cache, see Test times); `all` is one full share.

**Compiler build.** `stdlib-build` (the job named "stdlib compiler build") builds `jaic`, `jacket`, `jailint` and `jaifmt` (`tools/ci/build_stdlib_compiler.sh`) once per platform in `stdlib_platforms` (Linux, and Intel macOS in the full tier) and uploads them as `stdlib-compiler-<platform>`. The Linux `stdlib-runtime` legs start with it and fetch the artifact with `tools/ci/wait_for_compiler.py` into `target/`. An arm64 Mac leg runs the script itself: a build job of its own would queue for one of the few Macs before the leg queues again. The Intel legs (`stdlib_intel_matrix`) are the job `stdlib-runtime-intel`, with the same steps and `needs: stdlib-build`: the build does not fit their time limit. Add a program a leg needs to the artifact's `path` list and to the script, not to a leg's own `cargo build`. `stdlib_platforms` is empty when neither job is selected, which skips the build; `-f jobs=stdlib-runtime-intel` runs only the Intel legs.

**Windows compiler build.** `windows-stdlib-build` builds `jaic.exe` and `jacket.exe` once per CPU and uploads them as `windows-stdlib-compiler-<cpu>`; the `windows-stdlib` legs start with it, set up as it compiles, and fetch the artifact with `tools/ci/wait_for_compiler.py`.

**macOS pushes.** GitHub runs five macOS jobs at once for the account. The fast tier has one `stdlib-runtime` job on a Mac (`platform_only`): the catalogue, the producer suites and `jacket test` limited to the modules written for macOS. `tools/ci/platform_modules.py` lists them: a module whose sources outside `tests/` name macOS APIs or `.MACOS`; extend `PATTERNS` there for another OS's APIs. The rest of the stdlib behaves the same on every host and Linux x64 runs it.

## Test times

`time:K/N` partitions deal the tests by the seconds each took, from a table the run restores from the Actions cache. Every test leg uploads the JUnit files of its `jacket test` runs as `jacket-test-times-<platform>-<leg>`. In the full tier on `main`, `record-test-times` merges them with `tools/ci/test_times.py` over the table the run started with (so a run that lost legs keeps the old time of the others) and saves the result. Unix legs and Windows legs have a table each, `test-times.json` and `test-times-windows.json`. With no table every test weighs the same.

## Narrowing the stdlib tests

When a pull request, or a push to a branch other than `main` or `staging`, changes only stdlib `.jai` files, at most 100 files, they are the JSON `stdlib_changed` output. The `stdlib-runtime` legs pass it as `JACKET_TEST_CHANGED`, and `tools/ci/select_tests.py` asks `jacket test --list --list-target --changed FILE...` with each mode's exact arguments; the dependency graph is what each test program read when `jacket test` last compiled it, so CI keeps no module map. The stdlib step caches those lists (`JACKET_TEST_DEPS_DIR`, saved on `main`, restored elsewhere), keyed by the `jaic` binary; a program with no entry is compiled once to fill it. An empty native selection skips only that mode, and a failed query runs the whole mode. Everything else runs every test.

## Measuring

`gh workflow run ci.yml --ref BRANCH -f tier=fast`, then read each job's `created_at`, `started_at` and `completed_at` from `gh api repos/OWNER/REPO/actions/runs/ID/jobs`. Queue time is `started_at - created_at`.

## Manual image jobs

`images-ui-intel` and `image-conformance` run only when named in a `jobs=` request, and upload no artifacts.

`images-ui-intel` runs on `macos-15-intel`: runtime SIMD dispatch and cross-target Web macros, the portable foundation producer, filename-to-ICO native/WASI execution and UI image readback. `tools/ci/check_images_ui.py` runs the CPU and doc checks locally (`--jaic`, `--jacket`, `--output-root`).

`image-conformance` runs the complete pinned image inventories on Linux in sanitized native, optimized native and WASI modes, plus independent encoder checks, with the pinned JPEG reference built from source.
"""

import json
import os
import re
import subprocess
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.platforms import WINDOWS_TRIPLES

# The jobs of a push or a pull request.
FAST = [
    "checks",
    "test",
    "editors",
    "fuzz-regressions",
    "stdlib-runtime",
    "sanitizers",
    "direct",
    "windows-native",
    "windows-stdlib",
]
# The jobs that only the nightly and the manual full tier add.
FULL_ONLY = [
    "scripting-wasm",
    # The Intel legs of `stdlib-runtime`, which run with it; named without it, they run alone.
    "stdlib-runtime-intel",
    "record-test-times",
    "grpc-interop",
    "upstream-smoke",
    "direct-default",
    "bindings-macos",
    "clipboard-linux",
    "nix",
    "install-sh",
    "install-ps1",
    "homebrew",
    "scoop",
    "windows-cross",
    "windows-run-cross",
    "windows-smoke",
    "windows-gui",
    "linux-gui",
    "macos-gui",
]
# Focused acceptance jobs that run only when a manual `jobs=` request names them.
MANUAL_ONLY = ["images-ui-intel", "image-conformance"]
JOBS = [*FAST, *FULL_ONLY, *MANUAL_ONLY]

# The hosts of the Linux and macOS legs.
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


# The full tier checks the stdlib for every target and type-checks its tests for every OS in this many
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
    tests built in four parts (`split`, on Linux arm64 only). A macOS host runs two kinds of job: `rust`
    (the test suite, formatted and linted once; two shares on Intel) and `checks` (the stdlib check for the macOS
    targets and the backend agreement, which share one debug build of jaic).

    What a check says depends on the host only as far as the code it runs at compile time does, or the
    CPU it is left to choose, so each runs where it says something new. The stdlib target check names
    every CPU: Linux x64 runs it whole, and a Mac runs the macOS targets, where compile-time code can
    call macOS. Tests and doc examples are checked for the host's CPU: Linux x64 and Linux arm64. The
    Jai lint of a macOS CPU is `lint-macos` on the Linux of that CPU."""
    # The language server's scale and editor-session budgets are the last target share's.
    targets = shards(TARGETS_PARTS if full else 1)
    legs = [leg(X64, "targets", s, **({"lsp_budgets": True} if s == targets[-1] else {})) for s in targets]
    if not full:
        return (
            [leg(X64, "rust", s) for s in shards(5)]
            + legs
            + [leg(X64, "lint", parts="lint,portability"), leg(X64, "jai", parts="jai,diff")]
            + [leg(MAC, "rust", s, expr=f"({HOST_CRATES}) & {NOT_WASM}") for s in shards(2)]
        )
    legs += [leg(X64, "rust", s) for s in shards(6)]
    legs += [leg(X64, part) for part in ("jai", "lint", "portability", "lint-windows", "lint-macos", "diff")]
    # The cross-target stdlib runs: wasm32 under node; i686, which the runner runs itself, with the
    # compiler built for it; and s390x, armv7 and powerpc64 under qemu (`cross`). One leg for all
    # but wasm32 outlasts its time limit.
    legs += [leg(X64, part) for part in ("wasm32", "i686", "cross")]
    legs += [leg(ARM, "rust", s, expr=NOT_WASM) for s in shards(3)]
    # Whole, the target check is one test that outlasts its 10 minutes on Linux arm64.
    legs += [leg(ARM, "targets", s) for s in shards(TARGETS_PARTS)]
    legs += [leg(ARM, part) for part in ("lint", "lint-macos", "diff", "split")]
    for host in (MAC, INTEL):
        # On Intel, which is several times slower, the tests alone outlast one job.
        rust = [leg(host, "rust", s, expr=NOT_WASM, timeout=MACOS_TIMEOUT) for s in shards(2 if host is INTEL else 1)]
        checks = leg(host, "checks", parts="targets,diff", timeout=MACOS_TIMEOUT)
        legs.extend([*rust, checks])
    return legs


# The producer suites (tools/stdlib/check_stdlib_suites.py) but `tooling`, which takes longest and
# has legs of its own.
SUITES = "portable platform audio window"
# The full tier runs the tooling suite in this many parts, each about five minutes on CI.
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
        # One Linux leg has the catalogue, the producer suites and a quarter of `jacket test`; three share the
        # tooling suite and the rest.
        linux = dict(platform="linux-x64", shard="suites", modes=everything, o2=False, suites=SUITES, jacket_test="time:4/4", wasm=True)
        tooling = [
            dict(
                platform="linux-x64",
                shard=f"tooling {k} of 3",
                suites="tooling",
                tooling_part=f"{k}/3",
                jacket_test=f"time:{k}/4",
                wasm=True,
            )
            for k in (1, 2, 3)
        ]
        # A macOS job costs more of the cap than it runs: the setup and builds take eight
        # minutes, the catalogue about one. So macOS has one job, with the catalogue, the producer
        # suites and the tests of the modules written for macOS (`platform_only`).
        mac = suite_legs("macos-arm64", ())
        mac[0].update(modes="interp,native", o2=False, platform_only=True)
        return [linux, *tooling, *mac]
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


def sanitizer_matrix(full):
    """The legs of `sanitizers`. The fast tier runs only the corpus and compiler sweep at -O0, a
    few minutes, on Linux; the stdlib under ASan (about 18 minutes a shard) and macOS are the full
    tier's. It takes four Linux shards for -O0 and -O2, so each fits the job's time
    limit, and on macOS -O0 in two shards (one took 41 to 45 of its 45 minutes) and -O2 in one."""
    if not full:
        return [dict(runner="ubuntu-24.04", shard="1/1")]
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
    """The legs of `windows-stdlib`: `modes` are its `jacket test` runs, `examples` the modes of the example
    projects the leg tests. The fast tier builds the tests on x64; the full tier interprets them and builds them at
    -O2 as well, on arm64 too."""
    if not full:
        first, second = shards(2)
        return [
            dict(cpu="x64", shard=first, modes="native", examples="native", timeout=50, **WINDOWS["x64"]),
            dict(cpu="x64", shard=second, modes="native", examples="", timeout=50, **WINDOWS["x64"]),
        ]
    legs = []
    for cpu, count, timeout in (("x64", 5, 50), ("arm64", 2, 80)):
        for index, shard in enumerate(shards(count)):
            examples = {0: "native", count - 1: "interp"}.get(index, "")
            legs.append(
                dict(
                    cpu=cpu,
                    shard=shard,
                    modes="native interp o2",
                    examples=examples,
                    timeout=timeout,
                    **WINDOWS[cpu],
                )
            )
    return legs


def windows_stdlib_builds(full):
    """The compiler builds `windows-stdlib` shares: one per CPU its legs run on."""
    return [dict(cpu=cpu, **WINDOWS[cpu]) for cpu in windows_cpus(full)]


def windows_cpus(full):
    """Windows arm64 runs only in the full tier: the fast tier is bound by how many jobs GitHub
    runs at once, and x64 covers the Windows code paths."""
    return ["x64", "arm64"] if full else ["x64"]


def windows_native_matrix(full):
    """The legs of `windows-native`: `programs`, and in the full tier `graphics` per CPU and, on x64,
    `suites` (jaic's integration tests and jaic-llvm's tests) and `language-server` (the language server's
    tests and test-support's)."""
    timeouts = {"x64": 30, "arm64": 60}
    # The language server's tests take about 25 minutes on Windows, after the builds.
    longer = {"language-server": 60}
    parts = {"x64": ("programs", "graphics", "suites", "language-server"), "arm64": ("programs", "graphics")} if full else {"x64": ("programs",)}
    return [
        dict(
            cpu=cpu,
            part=part,
            mesa_dir="target/mesa-driver",
            timeout=longer.get(part, timeouts[cpu]),
            **WINDOWS[cpu],
        )
        for cpu, names in parts.items()
        for part in names
    ]


def windows_cross_matrix(full):
    """The legs of `windows-cross` and `windows-run-cross`: a third of the programs each
    (windows_cross.py --shard; the first also builds the shared fixtures)."""
    return [
        dict(cpu=cpu, shard=str(k), **WINDOWS[cpu])
        for cpu in windows_cpus(full)
        for k in (1, 2, 3)
    ]


def direct_default_matrix():
    """The legs of `direct-default`: Linux x64, which also runs arm64 Linux under qemu, Linux arm64, macOS arm64
    and x64, and Windows x64 and arm64."""
    return [
        dict(X64), dict(ARM), dict(MAC), dict(INTEL),
        *(dict(WINDOWS[cpu], cpu=cpu, platform=f"windows-{cpu}") for cpu in ("x64", "arm64")),
    ]


# Prose no build or test reads. Jailint's rules test reads its doc.
PROSE = ["docs/**", "*.md", ".github/*.md"]
# Checkout attributes can change the bytes of any file, so they are code even under `docs/`.
CHECKOUT = [".gitattributes", "**/.gitattributes"]
READ_BY_TESTS = ["docs/tools/jailint.md", "docs/tools/jailint-rules.md", "docs/extensions/*.md"]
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


def compile_patterns(patterns):
    return re.compile("^(" + "|".join(regex(p) for p in patterns) + ")$")


def code_changed(files):
    prose, read = compile_patterns(PROSE), compile_patterns(READ_BY_TESTS)
    checkout = compile_patterns(CHECKOUT)
    return any(checkout.match(f) or not prose.match(f) or read.match(f) for f in files)


def pages_only(files):
    """Whether the code changed only in the extension pages, so that only the leg that runs them is needed."""
    if files is None:
        return False
    pages = compile_patterns(PAGES)
    return any(pages.match(f) for f in files) and not code_changed([f for f in files if not pages.match(f)])


def pages_legs():
    """The `test` legs that build and run the extension pages' programs."""
    return [leg for leg in test_matrix(False) if ",jai," in leg["parts"]]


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


def selected_jobs(full, requested="", code=True, pages=False, windows=True):
    """The ids of the jobs that run: the tier's, or the ones a manual run asks for."""
    wanted = {name.strip() for name in requested.split(",") if name.strip()}
    if unknown := sorted(wanted - set(JOBS)):
        sys.exit(f"ci_changes: no such job: {', '.join(unknown)}; the jobs are {', '.join(sorted(JOBS))}")
    if pages:
        return ["checks", "test"]
    if not code:
        return ["checks"]
    jobs = wanted or {*FAST, *(FULL_ONLY if full else ())}
    return [job for job in JOBS if job in jobs and (windows or not job.startswith("windows-"))]


def main():
    env = os.environ
    files = changed_files(env)
    event = env.get("GITHUB_EVENT_NAME", "")
    full = event == "schedule" or (event == "workflow_dispatch" and env.get("TIER", "full") != "fast")
    pages = pages_only(files)
    jobs = selected_jobs(
        full, env.get("JOBS", ""), code=files is None or code_changed(files), pages=pages, windows=event != "pull_request"
    )
    stdlib = stdlib_matrix(full)
    runtime = "stdlib-runtime" in jobs
    # Without the full tier's legs there is no Intel one; a request for them alone gets them in either tier.
    intel = [leg for leg in stdlib_matrix(True) if leg["platform"] == "macos-x64"]
    runtime_intel = "stdlib-runtime-intel" in jobs or (runtime and full)
    platforms = [name for name in stdlib_platforms(full) if runtime and name != "macos-x64"]
    outputs = {
        "stdlib_matrix": [leg for leg in stdlib if leg["platform"] != "macos-x64"],
        "stdlib_intel_matrix": intel if runtime_intel else [],
        "stdlib_platforms": platforms + (["macos-x64"] if runtime_intel else []),
        "test_matrix": pages_legs() if pages else test_matrix(full),
        "direct_default_matrix": direct_default_matrix(),
        "sanitizer_matrix": sanitizer_matrix(full),
        "windows_stdlib_matrix": windows_stdlib_matrix(full),
        "windows_stdlib_builds": windows_stdlib_builds(full) if "windows-stdlib" in jobs else [],
        "windows_native_matrix": windows_native_matrix(full),
        "windows_cross_matrix": windows_cross_matrix(full),
    }
    lines = [f"jobs={json.dumps(jobs)}", f"full={str(full).lower()}", f"stdlib_changed={stdlib_changed(files, env)}"]
    lines += [f"{name}={json.dumps(value)}" for name, value in outputs.items()]
    print("\n".join(lines))
    if env.get("GITHUB_OUTPUT"):
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
