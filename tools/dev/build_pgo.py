#!/usr/bin/env python3
"""Build jaic, jailsp and jailint with profile-guided optimisation, and optionally BOLT.

Steps (docs/maintainers/tools/releases.md):
  1. build instrumented binaries (`-Cprofile-generate`) into <target-dir>/pgo/instrumented;
  2. run the training workload in this repository with them (sweep sets, native builds,
     benchmarks, jailint over a stdlib subset, a scripted jailsp session);
  3. merge the raw profiles with the toolchain's own llvm-profdata (rustup's `llvm-tools`);
  4. rebuild with `-Cprofile-use` into <target-dir>/pgo/optimized;
  5. with --bolt (Linux ELF only): instrument those binaries with llvm-bolt, run the training
     workload again, and rewrite them with the collected profile.
The results are copied to --out (default <target-dir>/pgo/dist).

With `--llvm lazy` (release archives) code generation is a second artefact, the library
`libjaic_backend` (crate `jaic-backend`, LLVM linked statically into it). It is built, profiled,
BOLTed and shipped beside `jaic`, which opens it when a build writes native code
(crates/jaic-backend/src/lib.rs).

Only our Rust code is profiled. Any failed training step (a non-zero exit or a timeout) stops the build before
the optimised rebuild, so a broken workload cannot ship a profile that misses code. BOLT trains on a subset
(`--bolt-stride`); compare the resulting `jaic` and `jailint` by instruction count and wall time with a full
BOLT run before changing the stride. Each pass keeps its logs and a `summary.json` of the commands in
<target-dir>/pgo/training/.

Usage: tools/dev/build_pgo.py [--llvm dynamic|static|lazy|none] [--bolt] [--jobs N] [--out DIR]
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.measure import run_measured
from toolkit import llvm
from toolkit.host import exe_name
from toolkit.lsp import encode
from toolkit.process import run as toolkit_run
from toolkit.repo import ROOT, cargo_target_dir

TOOLS = ("jaic", "jailsp", "jailint")
EXE = exe_name("")
# The code generation library of a `--llvm lazy` build, next to `jaic` (jaic_native::backend).
BACKEND = "backend"
BACKEND_FILE = (
    "jaic_backend.dll"
    if sys.platform == "win32"
    else "libjaic_backend.dylib"
    if sys.platform == "darwin"
    else "libjaic_backend.so"
)
# `jaic-cli` features per --llvm choice; the other two packages always use their defaults.
LLVM_FEATURES = {
    "dynamic": [],
    "static": ["--no-default-features", "--features", "static-llvm"],
    # No LLVM in `jaic`; `jaic-backend` carries it (see `cargo_build`).
    "lazy": ["--no-default-features", "--features", "lazy-llvm"],
    "none": ["--no-default-features"],
}


def file_name(tool):
    """The file a tool's build is installed as."""
    return BACKEND_FILE if tool == BACKEND else f"{tool}{EXE}"


# Files the scripted jailsp session opens: a program with imports, a generic module and tests.
LSP_FILES = [
    "examples/metaprogramming/main.jai",
    "examples/polymorphism/polymorphism.jai",
    "examples/compile-time-record/main.jai",
    "stdlib/Hash_Table/tests/duplicate-keys.jai",
    "stdlib/String/module.jai",
]


def log(message):
    print(f"build_pgo: {message}", flush=True)


def host_triple():
    out = subprocess.check_output(["rustc", "-vV"], text=True, cwd=ROOT, encoding="utf-8")
    return next(
        line.split(":", 1)[1].strip()
        for line in out.splitlines()
        if line.startswith("host:")
    )


def rustflags_var(triple, environ):
    """The variable to extend with our flags. RUSTFLAGS, when set, overrides every
    target-specific setting, so extend it then; otherwise extend the target's own variable
    (CI puts `+crt-static` and the macOS linker flags there)."""
    if environ.get("RUSTFLAGS"):
        return "RUSTFLAGS"
    return (
        "CARGO_TARGET_"
        + triple.upper().replace("-", "_").replace(".", "_")
        + "_RUSTFLAGS"
    )


def profdata_tool():
    """llvm-profdata from the pinned toolchain: raw profiles must be read by the LLVM that
    rustc itself was built with."""
    sysroot = Path(
        subprocess.check_output(
            ["rustc", "--print", "sysroot"], text=True, cwd=ROOT, encoding="utf-8"
        ).strip()
    )
    tool = sysroot / "lib" / "rustlib" / host_triple() / "bin" / f"llvm-profdata{EXE}"
    if not tool.exists():
        sys.exit(
            f"build_pgo: {tool} is missing; run `rustup component add llvm-tools` "
            "for the toolchain in rust-toolchain.toml"
        )
    return tool


def bolt_tool(name, llvm_bin):
    """llvm-bolt / merge-fdata from `--llvm-bin`, or else from the pinned LLVM install (`toolkit.llvm.tool`).

    For example `bolt_tool("llvm-bolt", "/opt/llvm/bin")`. Exits when the tool is missing."""
    if llvm_bin:
        found = Path(llvm_bin) / exe_name(name)
        if not found.is_file():
            sys.exit(f"build_pgo: {found} does not exist; --llvm-bin must be the LLVM release's bin directory")
        return str(found)
    found = llvm.tool(name)
    if not found:
        sys.exit(
            f"build_pgo: {name} not found; install the LLVM release (docs/building.md) "
            "or pass --llvm-bin (its bin directory)"
        )
    return found


def run(cmd, env=None, cwd=ROOT, check=True, **kw):
    log("$ " + " ".join(str(c) for c in cmd))
    result = toolkit_run(cmd, env=env, cwd=cwd, check=False, echo=False, **kw)
    if check and result.returncode != 0:
        sys.exit(f"build_pgo: command failed with exit code {result.returncode}")
    return result


def build_env(target, environ, target_dir, flags):
    """The environment for a cargo build of `target` with extra rustc `flags`."""
    # A packaged build finds its stdlib beside the executable, never in the checkout it was built
    # from (crates/jaic-syntax/src/paths.rs, `source_stdlib`).
    env = dict(environ, CARGO_TARGET_DIR=str(target_dir), JACKET_PACKAGED_BUILD="1")
    var = rustflags_var(target, env)
    env[var] = " ".join(f for f in [env.get(var, "")] + flags if f)
    if "msvc" not in target:
        # The cc crate copies -Cprofile-generate/-use into the flags of clang-compiled C code
        # (llvm-sys's target wrappers). That clang is not rustc's LLVM, so its profile records
        # have another layout and the instrumented jaic crashes writing them at exit; and it
        # cannot read our .profdata. Environment CFLAGS come last, so these switch it off again.
        cvar = "CFLAGS_" + target.replace("-", "_")
        base = env.get(cvar, env.get("CFLAGS", ""))
        env[cvar] = " ".join(
            f for f in [base, "-fno-profile-generate", "-fno-profile-use"] if f
        )
    return env


def pgo_works(target):
    """Whether rustc's profile runtime produces usable profiles for `target`.

    Not on arm64 Windows (with the pinned toolchain): processes that merge into an existing .profraw
    crash in lprofMergeValueProfData, and with value profiling off the files they write are
    still rejected by llvm-profdata ("symbol name is empty"). That target gets a plain release
    build. See docs/maintainers/tools/releases.md.
    """
    return not (target.startswith("aarch64") and "windows" in target)


def cargo_build(args, target_dir, flags, *, editor_tools=True):
    env = build_env(args.target, os.environ, target_dir, flags)
    common = [
        "cargo",
        "build",
        "--release",
        "--locked",
        "--target",
        args.target,
        "-j",
        str(args.jobs),
    ]
    cli = LLVM_FEATURES[args.llvm]
    run(common + ["-p", "jaic-cli"] + cli, env=env)
    if args.llvm == "lazy":
        run(
            common
            + ["-p", "jaic-backend", "--no-default-features", "--features", "static"],
            env=env,
        )
    if editor_tools:
        run(common + ["-p", "jai-language-server", "-p", "jailint"], env=env)
    out = Path(target_dir) / args.target / "release"
    built = {tool: out / f"{tool}{EXE}" for tool in (TOOLS if editor_tools else ("jaic",))}
    if args.llvm == "lazy":
        built[BACKEND] = out / BACKEND_FILE
    return built


def build_jacket(args, work, out):
    """`jacket` only starts the other tools, so it gets a plain release build, not a profile."""
    env = build_env(args.target, os.environ, work / "plain", [])
    run(
        [
            "cargo",
            "build",
            "--release",
            "--locked",
            "--target",
            args.target,
            "-j",
            str(args.jobs),
            "-p",
            "jacket",
        ],
        env=env,
    )
    out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(
        work / "plain" / args.target / "release" / f"jacket{EXE}", out / f"jacket{EXE}"
    )


def fill_bindings(jaic, jacket, work, env, filled):
    """Fills `filled` with the bindings an installation has beside `stdlib/`, one folder per platform.

    Built as tools/ci/package_release.sh builds them: the generator by `jaic`, then every recipe by a copy of
    `jacket` beside it, through tools/ci/recipe_licences.py. For example,
    `fill_bindings(jaic, out / "jacket", work, env, Path("bindings"))`.
    """
    generator = Path(work) / "generator"
    # The generator needs an SDK with libclang; LLVM_SYS_<major>_PREFIX would come before LLVM_PREFIX, and on
    # macOS x64 it names a static LLVM without one. The instrumented jaic's work here is not training.
    env = {k: v for k, v in env.items() if not k.startswith("LLVM_SYS_")}
    env["LLVM_PROFILE_FILE"] = str(Path(work) / "unused-profiles" / "%4m.profraw")
    sdk = env.get("DEVELOPER_TOOLS_LLVM_PREFIX") or env.get("LLVM_PREFIX")
    if sdk:
        env["LLVM_PREFIX"] = sdk
    # jacket starts only the tools beside itself, as in an archive.
    beside = Path(jaic).parent / f"jacket{EXE}"
    shutil.copy2(jacket, beside)
    # The libraries the recipes build go into the archive: for the oldest macOS its programs run on,
    # as tools/ci/package_release.sh builds the others.
    if sys.platform == "darwin":
        env["MACOSX_DEPLOYMENT_TARGET"] = "10.12" if platform.machine() == "x86_64" else "11.0"
    run([sys.executable, ROOT / "tools/bindings/build_generator.py", "--jaic", jaic, "--out", generator, "--release"],
        env=env)
    run([sys.executable, ROOT / "tools/ci/recipe_licences.py", "--fill", filled, "--jacket", beside],
        env=dict(env, JACKET_BINDGEN=str(generator / f"jaibindgen{EXE}")))


@contextlib.contextmanager
def shipped_bindings(jaic, jacket, work, env, prefilled=None):
    """The checkout's `bindings/` as an installation has it beside `stdlib/`, for the time of the training.

    The folders of `prefilled` (a `--fill-bindings` folder), or else of one filled here by `fill_bindings`, go beside
    `bindings/any`, which the repository holds. Afterwards they are moved beside `jacket`, where
    tools/ci/package_release.sh takes them for the archive. For example,
    `with shipped_bindings(jaic, jacket, work, env):`.
    """
    checkout = ROOT / "bindings"
    there = sorted(path.name for path in checkout.glob("*") if path.name != "any")
    if there:
        sys.exit(f"build_pgo: {checkout} holds {', '.join(there)} already; remove it, since the training fills it")
    if not prefilled:
        prefilled = Path(work) / "bindings"
        shutil.rmtree(prefilled, ignore_errors=True)
        fill_bindings(jaic, jacket, work, env, prefilled)
    folders = sorted(path.name for path in prefilled.iterdir())
    kept = Path(jacket).parent / "bindings"
    try:
        for name in folders:
            shutil.copytree(prefilled / name, checkout / name, symlinks=True)
        yield
        kept.mkdir(parents=True, exist_ok=True)
        for name in folders:
            shutil.move(checkout / name, kept / name)
    finally:
        for name in folders:
            shutil.rmtree(checkout / name, ignore_errors=True)


# --- training workload -------------------------------------------------------------------------


def lsp_session(jailsp, env, output=None):
    """Drive jailsp the way an editor does: open files, ask for symbols, tokens, hovers and
    completions across each file, type into it, then shut down."""
    messages, next_id = [], [0]

    def request(method, params):
        next_id[0] += 1
        messages.append(
            {"jsonrpc": "2.0", "id": next_id[0], "method": method, "params": params}
        )

    def notify(method, params):
        messages.append({"jsonrpc": "2.0", "method": method, "params": params})

    request("initialize", {"capabilities": {}})
    notify("initialized", {})
    for rel in LSP_FILES:
        path = ROOT / rel
        if not path.exists():
            continue
        uri, text = path.resolve().as_uri(), path.read_text(errors="replace", encoding="utf-8")
        lines = text.split("\n")
        doc = {"uri": uri}
        notify(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": "jai",
                    "version": 1,
                    "text": text,
                }
            },
        )
        for method in (
            "documentSymbol",
            "semanticTokens/full",
            "foldingRange",
            "documentLink",
            "codeLens",
        ):
            request(f"textDocument/{method}", {"textDocument": doc})
        request(
            "textDocument/inlayHint",
            {
                "textDocument": doc,
                "range": {
                    "start": {"line": 0, "character": 0},
                    "end": {"line": len(lines) - 1, "character": 0},
                },
            },
        )
        # Positions on identifiers spread over the file.
        spots = []
        for n, line in enumerate(lines):
            col = next(
                (i for i, ch in enumerate(line) if ch.isalpha() or ch == "_"), None
            )
            if col is not None and not line.lstrip().startswith("//"):
                spots.append((n, col + 1))
        for line, col in spots[:: max(1, len(spots) // 40)]:
            at = {"textDocument": doc, "position": {"line": line, "character": col}}
            for method in (
                "hover",
                "completion",
                "definition",
                "documentHighlight",
                "signatureHelp",
            ):
                request(f"textDocument/{method}", at)
        for line, col in spots[:: max(1, len(spots) // 4)]:
            at = {"textDocument": doc, "position": {"line": line, "character": col}}
            request(
                "textDocument/references",
                dict(at, context={"includeDeclaration": True}),
            )
            request("textDocument/typeDefinition", at)
            request("textDocument/prepareRename", at)
        # Type a new procedure at the end, character by character, completing as it goes.
        typed, version = (
            "\nprobe_for_training :: () {\n    total := 0;\n    for 1..10 total += it;\n    pri",
            1,
        )
        end = len(lines) - 1
        cursor = [end, len(lines[end])]
        for ch in typed:
            version += 1
            notify(
                "textDocument/didChange",
                {
                    "textDocument": {"uri": uri, "version": version},
                    "contentChanges": [
                        {
                            "range": {
                                "start": {"line": cursor[0], "character": cursor[1]},
                                "end": {"line": cursor[0], "character": cursor[1]},
                            },
                            "text": ch,
                        }
                    ],
                },
            )
            cursor = [cursor[0] + 1, 0] if ch == "\n" else [cursor[0], cursor[1] + 1]
            if ch in " .(r":
                request(
                    "textDocument/completion",
                    {
                        "textDocument": doc,
                        "position": {"line": cursor[0], "character": cursor[1]},
                    },
                )
                request("textDocument/semanticTokens/full", {"textDocument": doc})
        version += 1
        notify(
            "textDocument/didChange",
            {
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text}],
            },
        )
        request("textDocument/documentSymbol", {"textDocument": doc})
        request("workspace/symbol", {"query": "print"})
        notify("textDocument/didClose", {"textDocument": doc})
    request("shutdown", None)
    notify("exit", None)
    data = b"".join(encode(m) for m in messages)
    # A file destination keeps partial responses and stderr even if training is interrupted.
    with (
        Path(output).open("w+b") if output is not None else tempfile.TemporaryFile()
    ) as stream:
        result = run_measured(
            [str(jailsp)],
            stdin_bytes=data,
            output=stream,
            env=env,
            cwd=ROOT,
            timeout=900,
        )
        stream.flush()
        size = stream.seek(0, 2)
    code = "timeout" if result.timed_out else result.returncode
    return code, f"{len(messages)} messages, {size} bytes of output"


def profile_input(path, training):
    """The resolved, readable profile file, which must lie outside the `training` folder the build clears.

    For example, `profile_input("saved.profdata", work / "training")` exits for a profile inside that
    folder, including a symlink elsewhere that points into it. The compiler checks the profile format.
    """
    try:
        resolved = Path(path).resolve(strict=True)
        if resolved.is_relative_to(Path(training).resolve()):
            sys.exit(
                f"build_pgo: --profile must be outside the training evidence directory `{training}`"
            )
        if not resolved.is_file():
            sys.exit(f"build_pgo: --profile must name a file: `{path}`")
        with resolved.open("rb") as stream:
            stream.read(1)
    except (OSError, RuntimeError) as error:
        sys.exit(f"build_pgo: cannot read --profile `{path}`: {error}")
    return resolved


def reset_training_evidence(work):
    """Remove previous training logs before a build, including builds that reuse a profile."""
    training = Path(work) / "training"
    if training.exists():
        shutil.rmtree(training)


def training_output(output, *, verbose=False):
    """Print a retained log, bounded to its last 16 KiB unless `--verbose` was requested."""
    with Path(output).open("rb") as stream:
        if not verbose:
            stream.seek(0, 2)
            size = stream.tell()
            stream.seek(max(0, size - 16384))
            if size > 16384:
                log("[last 16 KiB; full output retained in file]")
        text = stream.read().decode(errors="replace")
    if text:
        log(text)


def training_step(name, cmd, env, output, timeout, *, expected=(0,), verbose=False):
    """Retain a training command's output and report unexpected exits, including timeouts.

    For example, `training_step("check", [jaic, source, "-check"], env, log_path, 60)`.
    The release log gets at most the last 16 KiB on failure; the file keeps the full output.
    """
    start = time.monotonic()
    log("$ " + " ".join(map(str, cmd)))
    with Path(output).open("wb") as stream:
        result = run_measured(
            list(map(str, cmd)), env=env, cwd=ROOT, output=stream, timeout=timeout
        )
    code = "timeout" if result.timed_out else result.returncode
    elapsed = time.monotonic() - start
    status = "completed" if code in expected else "failed"
    log(f"{name}: exit {code} in {elapsed:.0f}s; output: {output}")
    if verbose or status == "failed":
        training_output(output, verbose=verbose)
    return {
        "name": name,
        "command": list(map(str, cmd)),
        "exit_code": code,
        "expected_exit_codes": list(expected),
        "status": status,
        "elapsed_seconds": elapsed,
        "output": str(output),
    }


# Training binaries are instrumented and several times slower, so a wall-clock check limit
# would stop checks that pass in CI (which also sets no limit) and fail the step.
LINT_TRAINING_FLAGS = ("--color", "never", "--check-time-limit", "0")

# The stdlib slice `jailint` trains on. The whole stdlib is 650k lines, about ten times the work of
# this slice, and the profile does not need it: the instrumented linter took 5 minutes over it on
# arm64 runners and 15 to 25 on Intel. These
# are the modules the linter's hot paths run on: generic containers and macros (`Basic`, `Math`,
# `Hash_Table`), metaprogramming-heavy format code (`Json`, `Toml`, `Csv`, `Args`, `Regex`,
# `Jai_Format`) and time and compression code with heavy arithmetic and bit twiddling (`Time`,
# `Deflate`). Bindings and generated code (`Postgres`, `Vulkan`, `POSIX`) add volume, not
# coverage. Paths are relative to the repository root.
LINT_TRAINING_PATHS = (
    "stdlib/Basic",
    "stdlib/Math",
    "stdlib/Hash_Table",
    "stdlib/Extensions/Args",
    "stdlib/Extensions/Csv",
    "stdlib/Extensions/Deflate",
    "stdlib/Extensions/Jai_Format",
    "stdlib/Extensions/Json",
    "stdlib/Extensions/Regex",
    "stdlib/Extensions/Time",
    "stdlib/Extensions/Toml",
)


def train(bins, args, env, native, report_dir, stride=1):
    """Run representative training and retain its command inventory and diagnostics.

    A completed step is not a correctness or coverage proof. Unexpected failures are
    returned to the driver, which stops the build. `jailint` exits 1 on a denied finding, so the
    steps lint code that is clean at its default levels. A `stride` of N runs every Nth sweep case
    of each folder and lints every Nth regression.
    """
    report_dir = Path(report_dir)
    report_dir.mkdir(parents=True, exist_ok=True)
    py = sys.executable
    sweep = [
        py,
        ROOT / "tools/differential/jaic_sweep.py",
        "--jaic",
        bins["jaic"],
        "--allow-stale",
        "--headless",
        "--jobs",
        str(args.jobs),
        "--timeout",
        "300",
        "--stop-on-missing-module",
    ]
    if stride > 1:
        sweep += ["--every", str(stride)]
    regressions = ["tests/compiler/regressions"]
    if stride > 1:
        # The linter has no --every: it gets the files, by the same rule as the sweeps.
        found = sorted((ROOT / regressions[0]).glob("*.jai"))
        regressions = [path.relative_to(ROOT).as_posix() for path in found[::stride]]
    steps = [
        (
            "sweep (check and run)",
            sweep + ["corpus", "negative", "regressions", "examples"],
        )
    ]
    if native:
        steps += [
            (
                "sweep (native -O0)",
                sweep + ["--opt", "O0", "corpus", "regressions", "examples"],
            ),
            ("sweep (native -O2)", sweep + ["--opt", "O2", "corpus", "examples"]),
        ]
    # Only the top level: these are short interpreter programs. Longer benchmarks live in subfolders.
    for bench in sorted((ROOT / "benchmarks").glob("*.jai")):
        steps.append((f"run {bench.name}", [bins["jaic"], bench, "-interp"]))
    scratch = Path(tempfile.mkdtemp(prefix="jaic-pgo-"))
    jaifmt = ROOT / "jaifmt/main.jai"
    if native:
        steps += [
            (
                f"build jaifmt -{o}",
                [bins["jaic"], jaifmt, f"-{o}", "-exe", scratch / f"jaifmt-{o}{EXE}"],
            )
            for o in ("O0", "O2")
        ]
    else:
        steps.append(("check jaifmt", [bins["jaic"], jaifmt, "-check"]))
    steps += [
        (
            "check examples",
            [bins["jaic"], ROOT / "examples/metaprogramming/main.jai", "-check"],
        ),
        (
            "jailint stdlib subset",
            [
                bins["jailint"],
                *LINT_TRAINING_FLAGS,
                # Some stdlib tests insert data that `jacket test` generates first, so on their own
                # they are reported as incomplete, as the CI lint allows too.
                "--allow-incomplete",
                "-j",
                str(args.jobs),
                *LINT_TRAINING_PATHS,
            ],
        ),
        (
            "jailint examples and tests",
            [
                bins["jailint"],
                *LINT_TRAINING_FLAGS,
                # Some regression programs only compile on another target or on purpose fail to
                # compile; those are reported as incomplete, which is not a lint finding.
                "--allow-incomplete",
                "examples",
                *regressions,
            ],
        ),
    ]
    problems = []
    records = [
        {
            "name": name,
            "command": list(map(str, cmd)),
            "status": "not_started",
            "expected_exit_codes": [0],
            "output": str(report_dir / f"{i:02d}.log"),
        }
        for i, (name, cmd) in enumerate(steps)
    ]
    records.append(
        {
            "name": "jailsp session",
            "command": [str(bins["jailsp"])],
            "status": "not_started",
            "expected_exit_codes": [0],
            "output": str(report_dir / "jailsp.log"),
        }
    )

    def save_inventory():
        temporary = report_dir / "summary.json.tmp"
        temporary.write_text(
            json.dumps(
                {"native_requested": native, "steps": records, "problems": problems},
                indent=2,
            )
            + "\n", encoding="utf-8"
        )
        temporary.replace(report_dir / "summary.json")

    save_inventory()
    active = None
    try:
        for i, (name, cmd) in enumerate(steps):
            active = i
            records[i]["status"] = "running"
            save_inventory()
            record = training_step(
                name,
                cmd,
                env,
                report_dir / f"{i:02d}.log",
                args.step_timeout,
                verbose=args.verbose,
            )
            records[i] = record
            if record["status"] == "failed":
                problems.append(f"{name} (exit {record['exit_code']})")
            save_inventory()
        active = len(steps)
        records[active]["status"] = "running"
        save_inventory()
        start = time.monotonic()
        output = report_dir / "jailsp.log"
        code, summary = lsp_session(bins["jailsp"], env, output)
        elapsed = time.monotonic() - start
        log(
            f"jailsp session: exit {code}, {summary} in {elapsed:.0f}s; output: {output}"
        )
        records[active] = {
            "name": "jailsp session",
            "command": [str(bins["jailsp"])],
            "exit_code": code,
            "expected_exit_codes": [0],
            "status": "completed" if code == 0 else "failed",
            "elapsed_seconds": elapsed,
            "summary": summary,
            "output": str(output),
        }
        if code != 0:
            problems.append(f"jailsp session (exit {code})")
            training_output(output, verbose=args.verbose)
    except BaseException as error:
        if active is not None:
            records[active]["status"] = "aborted"
            records[active]["error"] = f"{type(error).__name__}: {error}"
        raise
    finally:
        save_inventory()
        shutil.rmtree(scratch, ignore_errors=True)
    for problem in problems:
        log(f"warning: training step failed: {problem}")
    log(f"training inventory: {report_dir / 'summary.json'}")
    return problems


# --- driver ------------------------------------------------------------------------------------


def fail_on(problems):
    """Stop the build when training had failures: a profile from a broken workload misleads the
    optimized build, and a warning in a long log is how a step stays broken for releases."""
    if problems:
        sys.exit("build_pgo: training steps failed: " + ", ".join(problems))


def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument(
        "--target-dir",
        default=str(cargo_target_dir()),
    )
    ap.add_argument(
        "--target",
        default="",
        help="Rust target triple (default: CARGO_BUILD_TARGET, else the host)",
    )
    ap.add_argument(
        "--llvm",
        choices=sorted(LLVM_FEATURES),
        default="dynamic",
        help="how jaic gets LLVM: dynamic (development default), static, lazy (release archives: "
        "a static library beside jaic, opened on the first native build), none",
    )
    ap.add_argument(
        "--jobs",
        "-j",
        type=int,
        default=4,
        help="cargo jobs and parallel training cases",
    )
    ap.add_argument(
        "--out",
        default="",
        help="where the optimized binaries go (default <target-dir>/pgo/dist)",
    )
    ap.add_argument(
        "--profile", default="", help="use this merged .profdata instead of training"
    )
    ap.add_argument(
        "--bolt-stride",
        type=int,
        default=1,
        metavar="N",
        help="train BOLT on every Nth sweep case of each folder and every Nth linted regression",
    )
    ap.add_argument(
        "--fill-bindings",
        default="",
        metavar="DIR",
        help="only fill DIR with the bindings an installation ships, with a plain build, and stop",
    )
    ap.add_argument(
        "--bindings",
        default="",
        metavar="DIR",
        help="a folder --fill-bindings made: train with it and put it beside the binaries, not filling again",
    )
    ap.add_argument(
        "--bolt", action="store_true", help="also optimize with llvm-bolt (Linux only)"
    )
    ap.add_argument(
        "--llvm-bin", default="", help="directory with llvm-bolt and merge-fdata"
    )
    ap.add_argument(
        "--step-timeout",
        type=float,
        default=1800,
        help="seconds one training step may take",
    )
    ap.add_argument(
        "--no-pgo",
        action="store_true",
        help="plain release build into the same output folder, for a target whose build time "
        "matters more than its speed (macOS Intel in releases)",
    )
    ap.add_argument(
        "--verbose", "-v", action="store_true", help="show the training steps' output"
    )
    args = ap.parse_args()
    args.target = args.target or os.environ.get("CARGO_BUILD_TARGET") or host_triple()
    if args.bolt and not sys.platform.startswith("linux"):
        sys.exit(
            "build_pgo: BOLT only rewrites ELF binaries; use it on Linux (macOS and Windows get PGO only)"
        )
    work = Path(args.target_dir).resolve() / "pgo"
    if " " in str(work):
        sys.exit(
            f"build_pgo: {work} contains a space, which RUSTFLAGS cannot carry; pass --target-dir"
        )
    out = Path(args.out).resolve() if args.out else work / "dist"
    profile = profile_input(args.profile, work / "training") if args.profile else None
    reset_training_evidence(work)
    native = args.llvm != "none"
    env = dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib"))
    prefilled = Path(args.bindings).resolve() if args.bindings else None
    if prefilled and not prefilled.is_dir():
        sys.exit(f"build_pgo: no bindings folder {prefilled}; make one with --fill-bindings")

    if args.fill_bindings:
        filled = Path(args.fill_bindings).resolve()
        if filled.exists():
            sys.exit(f"build_pgo: {filled} is there already; remove it first")
        build_jacket(args, work, out)
        bins = cargo_build(args, work / "plain", [], editor_tools=False)
        fill_bindings(bins["jaic"], out / f"jacket{EXE}", work, env, filled)
        log(f"bindings in {filled}")
        return

    if args.no_pgo or not pgo_works(args.target):
        reason = "--no-pgo" if args.no_pgo else f"not available for {args.target}"
        log(f"profile-guided optimization {reason}; building without it")
        bins = cargo_build(args, work / "optimized", [])
        out.mkdir(parents=True, exist_ok=True)
        for tool, path in bins.items():
            shutil.copy2(path, out / file_name(tool))
        build_jacket(args, work, out)
        shutil.rmtree(out / "bindings", ignore_errors=True)
        if prefilled:
            shutil.copytree(prefilled, out / "bindings", symlinks=True)
        log(f"binaries in {out}")
        return
    # Built first: it fills the bindings the training programs import.
    build_jacket(args, work, out)
    # One an earlier run left is not this build's.
    shutil.rmtree(out / "bindings", ignore_errors=True)
    with contextlib.ExitStack() as training_bindings:
        filled = False
        if profile is None:
            profdata = profdata_tool()
            raw = work / "profraw"
            shutil.rmtree(raw, ignore_errors=True)
            raw.mkdir(parents=True)
            log("building instrumented binaries")
            bins = cargo_build(args, work / "instrumented", [f"-Cprofile-generate={raw}"])
            # `%4m`: up to four files per binary, merged as processes exit, instead of one
            # file per process (hundreds of jaic runs at several MB each).
            train_env = dict(env, LLVM_PROFILE_FILE=str(raw / "%4m.profraw"))
            training_bindings.enter_context(shipped_bindings(bins["jaic"], out / f"jacket{EXE}", work, env, prefilled))
            filled = True
            fail_on(train(bins, args, train_env, native, work / "training" / "pgo"))
            profile = work / "merged.profdata"
            # A process that dies while merging into a `%4m` pool file leaves it truncated; skip such
            # files (llvm-profdata warns about each) rather than losing the whole profile.
            run(
                [
                    profdata,
                    "merge",
                    "--failure-mode=all",
                    "-o",
                    profile,
                    *sorted(raw.glob("*.profraw")),
                ]
            )
            run([profdata, "show", profile], stdout=subprocess.DEVNULL)

        log("building with the profile")
        flags = [f"-Cprofile-use={profile}"]
        if args.bolt:
            # BOLT needs the relocations to move code around.
            flags.append("-Clink-arg=-Wl,--emit-relocs")
        bins = cargo_build(args, work / "optimized", flags)

        if args.bolt:
            if not filled:
                training_bindings.enter_context(shipped_bindings(bins["jaic"], out / f"jacket{EXE}", work, env, prefilled))
            llvm_bolt, merge_fdata = (
                bolt_tool("llvm-bolt", args.llvm_bin),
                bolt_tool("merge-fdata", args.llvm_bin),
            )
            bolt = work / "bolt"
            shutil.rmtree(bolt, ignore_errors=True)
            bolt.mkdir(parents=True)
            instrumented = {}
            for tool, path in bins.items():
                (bolt / tool).mkdir()
                instrumented[tool] = bolt / f"{tool}.instrumented"
                run(
                    [
                        llvm_bolt,
                        path,
                        "-instrument",
                        "-o",
                        instrumented[tool],
                        f"--instrumentation-file={bolt / tool / 'prof.fdata'}",
                        "--instrumentation-file-append-pid",
                    ]
                )
            log("training the BOLT-instrumented binaries")
            # The instrumented `jaic` is not beside the library, so point it at the instrumented one.
            bolt_env = dict(env)
            if BACKEND in instrumented:
                bolt_env["JAIC_BACKEND"] = str(instrumented[BACKEND])
            report = work / "training" / "bolt"
            fail_on(train(instrumented, args, bolt_env, native, report, args.bolt_stride))
            for tool, path in bins.items():
                fdata = bolt / f"{tool}.fdata"
                parts = sorted(
                    (bolt / tool).glob("prof.fdata*")
                )  # one per process: prof.fdata.<pid>
                if not parts:
                    sys.exit(f"build_pgo: no BOLT profile was written for {tool}")
                with open(fdata, "w", encoding="utf-8") as f:
                    run([merge_fdata, *parts], stdout=f)
                optimized = bolt / tool
                run(
                    [
                        llvm_bolt,
                        path,
                        "-o",
                        f"{optimized}.bolt",
                        f"-data={fdata}",
                        "-reorder-blocks=ext-tsp",
                        "-reorder-functions=cdsort",
                        "-split-functions",
                        "-split-all-cold",
                        "-split-eh",
                        "-icf=all",
                        "-use-gnu-stack",
                        "-dyno-stats",
                    ]
                )
                bins[tool] = Path(f"{optimized}.bolt")

        out.mkdir(parents=True, exist_ok=True)
        for tool, path in bins.items():
            shutil.copy2(path, out / file_name(tool))
    log(f"optimized binaries in {out}")


if __name__ == "__main__":
    main()
