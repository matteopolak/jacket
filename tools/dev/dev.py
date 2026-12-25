#!/usr/bin/env python3
"""Developer commands behind the Justfile: build, format, lint and test the repository.

    python3 tools/dev/dev.py build [--release] [--no-native] [-j N]
    python3 tools/dev/dev.py fmt  [--check] [--lang jai|rust|all] [--staged] [-j N] [paths...]
    python3 tools/dev/dev.py lint [--fix] [--lang jai|rust|all] [--os linux|windows|macos|wasm] [--staged] [-j N] [paths...]
    python3 tools/dev/dev.py editor
    python3 tools/dev/dev.py site-assets [--fix]
    python3 tools/dev/dev.py tools-scripts [--fix]
    python3 tools/dev/dev.py repo-checks [style|paths|ci-sources|guide-files|format-free|tool-bootstrap|binaries|miri-skips|stdlib-docs|stdlib-sources ...]
    python3 tools/dev/dev.py precommit
    python3 tools/dev/dev.py hooks
    python3 tools/dev/dev.py nvim [--unit] [-j N]
    python3 tools/dev/dev.py emacs [--unit] [-j N]
    python3 tools/dev/dev.py vscode-try [--debug] [-j N] [folder]
    python3 tools/dev/dev.py test [--suite cargo|tools|all] [-p CRATE] [-j N] [filter...]

The recipes in the Justfile are thin wrappers; this file holds the logic so that CI and a local
shell run the same commands. It needs Python 3.11 or newer (it reads TOML with `tomllib`).
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import build_slot
import check_rust_format
import path_glob

from toolkit import llvm, rust as pinned_rust
from toolkit.process import run as toolkit_run
from toolkit.host import exe_name
from toolkit.repo import ROOT, cargo_binary, cargo_target_dir, cargo_target_dir_is_own, jaifmt_path, stdlib_env
from repo_output import output_dir

EXE = exe_name("")
TARGET = cargo_target_dir(resolve=True)

# What CI formats and lints: every Jai tree the repository owns.
JAI_DIRS = ["stdlib", "tests", "benchmarks", "tools", "jaifmt", "examples", "crates/jacket/src/doc/site"]
JAI_LINT_DIRS = ["stdlib", "examples", "tools", "jaifmt", "tests", "benchmarks", "crates/jacket/src/doc/site"]
JAIFMT_SOURCES = ["jaifmt", "stdlib/Extensions/Jai_Format", "stdlib/Extensions/Args"]
# What a jailint binary is built from; the pre-commit hook uses an existing one only when cargo is unavailable, and then only if none of these is newer.
JAILINT_SOURCES = ["crates/jailint", "crates/jaic", "crates/jaic-syntax", "crates/jaic-cli", "stdlib/prelude/module.jai", "Cargo.lock"]
# Repository checks that read only the working tree (tools/ci/check_<name>.py), in `repo-checks` order.
REPO_CHECKS = {"style": "check_source_style", "paths": "check_repo_paths", "ci-sources": "check_ci_sources",
               "stdlib-docs": "check_stdlib_docs", "stdlib-sources": "check_stdlib_sources", "changelog": "check_changelog", "guide-files": "check_guide_files",
               "test-sources": "check_test_sources",
               "format-free": "check_format_free", "tool-bootstrap": "check_tool_bootstrap",
               "foreign-declarations": "check_foreign_declarations", "binaries": "check_committed_binaries",
               "miri-skips": "check_miri_skips"}
# Checks that need `jaic` built (they build it when it is not): `repo-checks` runs them, the pre-commit hook does not.
BUILT_REPO_CHECKS = {"stdlib-docs", "stdlib-sources"}


def run(cmd: list[str], cwd: Path = ROOT, env: dict[str, str] | None = None) -> int:
    """The exit status of `cmd`. A command killed by a signal prints nothing itself, so this names the signal."""
    status = toolkit_run(cmd, cwd=cwd, env=env, check=False).returncode
    if status < 0:
        print(f"{Path(cmd[0]).name} was killed by {signal.Signals(-status).name}", file=sys.stderr, flush=True)
    return status


def cargo_build(args: list[str], jobs: str) -> int:
    return run(["cargo", "build", "-j", jobs, "--locked", *args])


def tracked(files: list[str]) -> list[str]:
    """The files git tracks in this checkout, whatever the caller listed. Nothing under `.claude/`
    (agent worktrees live there, each with its own standard library) survives."""
    status, listing = run_captured(["git", "-c", "core.quotepath=off", "ls-files", "--cached"])
    known = set(listing.split("\n")) if status == 0 else None
    return [f for f in files if not f.startswith(".claude/") and (known is None or f in known)]


def staged(lang: str) -> list[str]:
    out = subprocess.run(["sh", str(ROOT / "tools" / "dev" / "staged-files.sh"), lang],
                         cwd=ROOT, capture_output=True, text=True, check=True, encoding="utf-8").stdout
    return tracked([line for line in out.splitlines() if line])


def pick(paths: list[str], use_staged: bool) -> tuple[list[str], list[str], bool]:
    """The Jai and Rust files to act on, and whether the whole tree was asked for."""
    if use_staged:
        if paths:
            sys.exit("--staged and explicit paths cannot be combined")
        return staged("jai"), staged("rust"), False
    if paths:
        paths = [p for p in paths if not os.path.normpath(p).startswith(".claude")]
        return ([p for p in paths if p.endswith(".jai") or (ROOT / p).is_dir()],
                [p for p in paths if p.endswith(".rs") or (ROOT / p).is_dir()], False)
    return [], [], True


def wants(lang: str, which: str) -> bool:
    return lang in ("all", which)


def newest(paths: list[str | Path]) -> float:
    """The latest mtime among the files named, and the sources (.jai, .toml, .rs) under the directories."""
    latest = 0.0
    for p in paths:
        base = ROOT / p
        if base.is_file():
            latest = max(latest, base.stat().st_mtime)
            continue
        for f in base.rglob("*") if base.is_dir() else []:
            if f.suffix in (".jai", ".toml", ".rs") and f.is_file():
                latest = max(latest, f.stat().st_mtime)
    return latest


def stale(output: Path, *sources: str | Path) -> bool:
    """Is `output` missing, or older than any of the files and directories in `sources`?"""
    return not output.exists() or output.stat().st_mtime < newest(list(sources))


def ensure_jailint(jobs: str, release: bool = False) -> Path:
    if cargo_build([*(["--release"] if release else []), "-p", "jailint"], jobs):
        sys.exit("could not build jailint")
    return cargo_binary("jailint", "release" if release else "debug")


def ensure_spacing(jobs: str) -> Path:
    """The rust-spacing binary (tools/rust-spacing), which adds the blank lines rustfmt leaves out."""
    if cargo_build(["-p", "rust-spacing"], jobs):
        sys.exit("could not build rust-spacing")
    return cargo_binary("rust-spacing")


def jaifmt_stamp(out: Path) -> Path:
    """Next to a built jaifmt: the checkout it was built in. A shared cargo target directory can hold one
    built in another checkout (a deleted worktree's), whose sources and mtimes mean nothing here."""
    return out.with_name(out.name + ".checkout")


def built_elsewhere(out: Path) -> bool:
    """Was `out` built in a checkout other than this one? (False when it records no checkout.)"""
    stamp = jaifmt_stamp(out)
    return stamp.is_file() and stamp.read_text(encoding="utf-8").strip() != str(ROOT)


def stale_jaifmt(out: Path, jaic: Path) -> bool:
    """Is jaifmt missing, older than `jaic` or its sources, or not recorded as built in this checkout?"""
    return stale(out, jaic, *JAIFMT_SOURCES) or not jaifmt_stamp(out).is_file() or built_elsewhere(out)


def rebuild_jaifmt(jaic: Path, quiet: bool = False) -> bool:
    """Build target/jaifmt with `jaic` as CI does, unless it was built from this checkout after `jaic` and jaifmt's sources."""
    out = jaifmt_path()
    if not stale_jaifmt(out, jaic):
        return True
    cmd = [str(jaic), "jaifmt/main.jai", "-O2", "-exe", str(out)]
    # Use this checkout's stdlib: a jaic built from another worktree has that path built in.
    if quiet:
        done = subprocess.run(cmd, cwd=ROOT, env=stdlib_env(), capture_output=True, text=True, encoding="utf-8")
        built = done.returncode == 0 and out.exists()
        if not built:
            sys.stderr.write(done.stdout + done.stderr)
    else:
        built = run(cmd, env=stdlib_env()) == 0
    if built:
        jaifmt_stamp(out).write_text(str(ROOT), encoding="utf-8")
    return built


def ensure_jaifmt(jobs: str) -> Path:
    """target/jaifmt, built by jaic as in CI; rebuilt when jaic or jaifmt's sources are newer."""
    # Inside a workspace test run (`built_jaifmt`), the run has built `jaic`, and a build for
    # `jaic-cli` alone would replace it while other tests start it.
    built = os.environ.get("JAIC_TEST_BINARIES_BUILT") and cargo_binary("jaic").is_file()
    if not built and cargo_build(["-p", "jaic-cli"], jobs):
        sys.exit("could not build jaic")
    if not rebuild_jaifmt(cargo_binary("jaic")):
        sys.exit("could not build jaifmt")
    return jaifmt_path()


DEVELOPER_TOOLS = ROOT / "stdlib" / "internal" / "developer-tools"
HELPER_SUFFIX = {"darwin": "dylib", "win32": "dll"}.get(sys.platform, "so")


def llvm_help() -> str:
    var = llvm.sys_prefix_var()
    return (f"install LLVM {llvm.major_minor()} and point {var} at it (macOS: `brew install llvm@{llvm.major()}` then "
            f"`export {var}=\"$(brew --prefix llvm@{llvm.major()})\"`); see docs/maintainers/tools/llvm-setup.md")


def llvm_prefix() -> tuple[Path | None, str | None]:
    """The LLVM that llvm-sys will build against (the llvm-sys variable, else `LLVM_PREFIX`, else llvm-config on
    PATH), or why there is none."""
    var, help_text = llvm.sys_prefix_var(), llvm_help()
    configured = llvm.configured_prefix()
    if configured:
        config = llvm.llvm_config(configured)
        if not config:
            return None, f"{configured} has no bin/llvm-config ({var} or LLVM_PREFIX): {help_text}"
    else:
        config = llvm.llvm_config()
        if not config:
            return None, f"LLVM {llvm.major_minor()} not found ({var} is not set and no llvm-config is on PATH): {help_text}"
    try:
        version = subprocess.check_output([str(config), "--version"], text=True, encoding="utf-8").strip()
        prefix = Path(subprocess.check_output([str(config), "--prefix"], text=True, encoding="utf-8").strip())
    except (OSError, subprocess.CalledProcessError) as error:
        return None, f"{config} does not run ({error}): {help_text}"
    if not version.startswith(llvm.major_minor()):
        return None, f"{config} is LLVM {version}, and the compiler needs {llvm.major_minor()}: {help_text}"
    return prefix, None


def missing_dependencies(native: bool) -> list[str]:
    """Every tool `build` would fail on, each with how to get it, so one run names them all."""
    problems = []
    if not shutil.which("cargo"):
        problems.append("cargo not found: install Rust with rustup (https://rustup.rs)")
    prefix, llvm_problem = llvm_prefix()
    if llvm_problem:
        problems.append(llvm_problem)
    if not native:
        return problems
    compilers = ["clang"] if sys.platform == "win32" else ["cc", "c++"]
    absent = [f"`{tool}`" for tool in compilers if not shutil.which(tool)]
    if absent:
        problems.append(f"{' and '.join(absent)} not found: the native libraries need a C and C++ compiler "
                        "(macOS: `xcode-select --install`; Debian/Ubuntu: `apt install build-essential`)")
    clang = DEVELOPER_TOOLS / "clang-bindings"
    if (prefix and sys.platform != "win32" and stale(clang / "developer-tools-clang", clang / "main.c")
            and not os.environ.get("DEVELOPER_TOOLS_LLVM_PREFIX")
            and not (prefix / "include" / "clang-c" / "Index.h").is_file()):
        problems.append(f"{prefix} has no include/clang-c/Index.h: Bindings_Generator's helper needs an LLVM "
                        f"with libclang (Homebrew's llvm@{llvm.major()} and apt's libclang-{llvm.major()}-dev have it)")
    return problems


def build_native() -> int:
    """What a release archive carries beside stdlib/ and a checkout builds itself: the
    third-party libraries under target/native-libs (only the missing ones) and the
    Bindings_Generator helpers in stdlib/internal/developer-tools (only when stale)."""
    build = [sys.executable, str(ROOT / "tools" / "native_libs" / "build_native_libs.py"), "--missing"]
    # The wasm programs' libraries too (FreeType), which the pinned LLVM builds on any host.
    if any(run(build + platform) for platform in ([], ["--platform", "wasm-wasm32"], ["--platform", "wasm-wasm64"])):
        return 1
    checks = ROOT / "tools" / "developer_checks"
    platform_lib = DEVELOPER_TOOLS / f"libgenerator_platform.{HELPER_SUFFIX}"
    if stale(platform_lib, DEVELOPER_TOOLS / "generator-platform-native.c"):
        if run([sys.executable, str(checks / "build_generator_platform.py")]):
            return 1
    # The clang helper builds on macOS and Linux only; Windows release archives ship libclang.
    clang = DEVELOPER_TOOLS / "clang-bindings"
    if sys.platform != "win32" and stale(clang / "developer-tools-clang", clang / "main.c"):
        if run([sys.executable, str(checks / "build_developer_bindings.py")]):
            return 1
    return 0


def cmd_build(args) -> int:
    problems = missing_dependencies(not args.no_native)
    if problems:
        print("just build: missing dependencies:", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    flags = ["--release"] if args.release else []
    if cargo_build([*flags, "-p", "jaic-cli", "-p", "jai-language-server", "-p", "jailint"],
                   args.jobs):
        return 1
    jaic = cargo_binary("jaic", "release" if args.release else "debug")
    if run([str(jaic), "jaifmt/main.jai", "-O2", "-exe", str(jaifmt_path())]):
        return 1
    return 0 if args.no_native else build_native()


def cmd_ensure_jaifmt(args) -> int:
    """Builds jaic and jaifmt unless they are current, for the tests that run jaifmt."""
    ensure_jaifmt(args.jobs)
    return 0


def cmd_docs(args) -> int:
    """Builds the stdlib docs site into target/doc-site, optionally with the browser compiler, then serves it."""
    site = output_dir("doc-site")
    runtime = output_dir("wasm")
    if args.wasm and run([sys.executable, "tools/browser/build_scripting_wasm.py", "--release", "--output", str(runtime)]):
        return 1
    if cargo_build(["--release", "-p", "jacket", "-p", "jaic-cli"], args.jobs):
        return 1
    # The site's Spec section reads the pages this writes (`[doc.spec]` in jacket.toml).
    if run([sys.executable, "tools/spec/build.py", "--out", "target/spec"]):
        return 1
    flags = ["--runtime", str(runtime)] if args.wasm else ["--no-playground"]
    if args.no_test_examples:
        flags.append("--no-test-examples")
    if run([str(cargo_binary("jacket", "release")), "doc", "--base-url", "/", "--out", str(site), *flags]):
        return 1
    if not args.serve:
        return 0
    return run([sys.executable, "tools/dev/doc_serve.py", "--port", args.port, "--directory", str(site)])


def example_programs() -> dict[str, Path]:
    """Every program under examples/, by name: a folder with a `main.jai` (`chip8`, `game2d/game`), or a
    file with a top-level `main` in a folder without one (`http/client`)."""
    root = ROOT / "examples"
    found = {}
    for main in root.rglob("main.jai"):
        if "tests" not in main.relative_to(root).parts:
            found[main.parent.relative_to(root).as_posix()] = main
    for folder in {f.parent for f in root.rglob("*.jai")}:
        if not (folder / "main.jai").exists() and "tests" not in folder.relative_to(root).parts:
            for file in folder.glob("*.jai"):
                if re.search(r"^main :: ", file.read_text(encoding="utf-8"), re.M):
                    found[file.relative_to(root).with_suffix("").as_posix()] = file
    return dict(sorted(found.items()))


def example_summary(entry: Path) -> str:
    """The first line of the program's leading comment, else of its README's first paragraph."""
    for line in entry.read_text(encoding="utf-8").splitlines():
        if not line.startswith("//"):
            break
        if line.strip("/ "):
            return line.strip("/ ")
    readme = entry.parent / "README.md"
    if readme.exists():
        for line in readme.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                return line.strip()
    return ""


def cmd_run_example(args) -> int:
    programs = example_programs()
    if not args.name:
        width = max(map(len, programs))
        for name, entry in programs.items():
            summary, room = example_summary(entry), 100 - width
            if len(summary) > room:
                summary = summary[:room - 1].rsplit(" ", 1)[0] + "…"
            print(f"{name:<{width}}  {summary}".rstrip())
        return 0
    name = args.name.strip("/")
    entry = programs.get(name) or programs.get(f"{name}/game")
    if entry is None:
        print(f"just run-example: no example named {name!r}; `just run-example` lists them", file=sys.stderr)
        return 1
    if cargo_build(["--release", "-p", "jaic-cli"], args.jobs):
        return 1
    exe = output_dir("examples", exe_name(name.replace("/", "-")))
    exe.parent.mkdir(parents=True, exist_ok=True)
    if toolkit_run([str(cargo_binary("jaic", "release")), str(entry), "-exe", str(exe)], cwd=ROOT,
                   env=stdlib_env(), check=False).returncode:
        return 1
    return toolkit_run([str(exe), *args.program_args], cwd=ROOT, env=stdlib_env(), check=False).returncode


def cmd_fmt(args) -> int:
    jai, rust, whole = pick(args.paths, args.staged)
    failed = False
    if wants(args.lang, "jai") and (whole or jai):
        jaifmt = ensure_jaifmt(args.jobs)
        failed |= bool(run([str(jaifmt), *(["--check"] if args.check else []), *(jai or JAI_DIRS)]))
    if wants(args.lang, "rust") and (whole or rust):
        check = ["--check"] if args.check else []
        if whole and args.check and sys.version_info >= (3, 11):
            # CI's check: also fails when an authored crate is outside the formatted workspace.
            failed |= bool(run([sys.executable, str(ROOT / "tools" / "dev" / "check_rust_format.py")]))
        else:
            spacing = [str(ensure_spacing(args.jobs)), *check]
            if whole:
                failed |= bool(run(pinned_rust.cargo_fmt_command("--all", *(["--", "--check"] if args.check else []))))
                # Modules that a macro declares are not followed by `cargo fmt`.
                failed |= bool(run(pinned_rust.rustfmt_command("--edition", "2024", *check, *check_rust_format.rust_sources(ROOT))))
                failed |= bool(run(spacing))
            else:
                failed |= bool(run(pinned_rust.rustfmt_command("--edition", "2024", *check, *rust)))
                failed |= bool(run([*spacing, *rust]))
    return int(failed)


def cmd_lint(args) -> int:
    jai, rust, whole = pick(args.paths, args.staged)
    failed = False
    if wants(args.lang, "jai") and (whole or jai):
        jailint = ensure_jailint(args.jobs, args.release)
        # A platform's modules (Windows, X11, Android) cannot compile on another host: each CI
        # host lints what it can, and a finding in what does compile still fails the run.
        # `platform_leak` compiles every target itself, so a run for one target leaves it out.
        failed |= bool(run([str(jailint), "-D", "warnings", "-j", args.jobs, "--allow-incomplete",
                            *(["-os", args.os, "-A", "platform_leak"] if args.os else []),
                            *(["--fix"] if args.fix else []), *(jai or JAI_LINT_DIRS)]))
    if wants(args.lang, "rust") and (whole or rust):
        # Clippy works on whole crates; the file list only decides whether it runs at all.
        fix = ["--fix", "--allow-dirty", "--allow-staged"] if args.fix else []
        failed |= bool(run(["cargo", "clippy", "-j", args.jobs, "--workspace", "--all-targets",
                            "--locked", *fix, "--", "-D", "warnings"]))
    return int(failed)


EDITOR_SCRIPTS = [["build-grammar.ts"]]


def editor_skip_reason() -> str | None:
    """Why the VS Code generated-file checks cannot run here (they need node 24), or None."""
    node = shutil.which("node")
    if node is None:
        return "node not found: skipping the VS Code grammar checks (CI runs them)"
    version = subprocess.run([node, "--version"], capture_output=True, text=True, encoding="utf-8").stdout.strip()
    try:
        major = int(version.lstrip("v").split(".")[0])
    except ValueError:
        major = 0
    if major < 24:
        # The scripts are TypeScript run by node itself, which needs type stripping.
        return f"node {version} cannot run the .ts scripts (needs 24): skipping the VS Code checks"
    return None


def cmd_editor(args) -> int:
    """Check that the files generated from the VS Code grammar script are current (needs node)."""
    reason = editor_skip_reason()
    if reason:
        print(reason)
        return 0
    failed = False
    for script in EDITOR_SCRIPTS:
        failed |= bool(run(["node", f"scripts/{script[0]}", *script[1:], "--check"], cwd=ROOT / "editors" / "vscode"))
    return int(failed)


def cmd_site_assets(args) -> int:
    """Lint, type-check and format-check the doc site's JS and CSS (needs pnpm); --fix formats them.

    The site is the JavaScript and CSS in crates/jacket/src/doc/site/assets. The tools live in
    crates/jacket/src/doc/site-tools/, beside `site/`, because crates/jacket/build.rs embeds every file under site/ and
    a shipped jacket never needs Node. `pnpm run lint` runs oxlint (correctness and suspicious rules, no warnings), tsc
    (`checkJs`, strict; the files listed in site-tools/tsconfig.json and tsconfig.worker.json), stylelint
    (stylelint-config-standard) and an oxfmt format check. CI runs it in the `doc-site-assets` job.

    - What the scripts put on `window` for each other and the shared shapes are declared in site-tools/globals.d.ts.
      Prefer a typedef or a narrowing check to a cast; do not add `@ts-ignore`.
    - oxlint's `unicorn/require-post-message-target-origin` is off because `Worker.postMessage` has no target origin;
      stylelint's `property-no-vendor-prefix` ignores `appearance`, `backdrop-filter` and `mask-image`.
    - `no-descending-specificity` is on: among selectors ending in the same element or class, a later one may not be
      less specific than an earlier one, so put a rule after the more general rules for the same target.
    - Dependencies are exact `devDependencies`, with `minimumReleaseAge` (14 days) in pnpm-workspace.yaml and
      `pnpm install --frozen-lockfile --ignore-scripts` in CI. `editors/vscode/scripts/check-dependency-age.ts --dir <folder>`
      checks a lockfile. To update a pin, edit package.json and run `pnpm install` once to refresh pnpm-lock.yaml.
    """
    tools = ROOT / "crates" / "jacket" / "src" / "doc" / "site-tools"
    pnpm = shutil.which("pnpm")
    if pnpm is None:
        print("pnpm not found: install pnpm (the version package.json names) to check the site assets")
        return 1
    if not (tools / "node_modules").is_dir():
        if run([pnpm, "install", "--frozen-lockfile", "--ignore-scripts"], cwd=tools):
            return 1
    if args.fix:
        return run([pnpm, "run", "fmt"], cwd=tools)
    return run([pnpm, "run", "lint"], cwd=tools)


def cmd_tools_scripts(args) -> int:
    """Lint, type-check and format-check the TypeScript scripts under tools/ (needs pnpm); --fix formats them.

    The Node scripts under tools/ (WASI runners, browser and playground checks, doc-site probes, the WebGPU host
    test) are TypeScript that `node` runs directly; nothing is built or shipped. `pnpm run lint` runs oxlint, `tsc
    --noEmit` (strict) and an oxfmt format check of `**/*.ts`. CI runs it in the `tools-scripts` job. Tests:
    `node --test tools/browser/test_*.ts tools/dev/test_*.ts tools/bindings/test_webgpu_host.ts`.

    - Erasable syntax only: no `enum`, `namespace`, constructor parameter properties or `import x = require`
      (tsconfig.json enforces it). Relative imports name the `.ts` file; type-only imports use `import type`.
    - The shipped JavaScript (crates/jai-wasm/js/*, the doc engine) is read as plain JS and its shapes are described once
      in tools/browser/play_types.ts. Use `unknown` and narrow at JSON boundaries instead of `any`.
    - Dependencies are pinned as for site-assets; `pnpm run check-ages` checks the lockfile.
    """
    tools = ROOT / "tools"
    pnpm = shutil.which("pnpm")
    if pnpm is None:
        print("pnpm not found: install pnpm (the version tools/package.json names) to check the tools scripts")
        return 1
    if not (tools / "node_modules").is_dir():
        if run([pnpm, "install", "--frozen-lockfile", "--ignore-scripts"], cwd=tools):
            return 1
    if args.fix:
        return run([pnpm, "run", "fmt"], cwd=tools)
    return run([pnpm, "run", "lint"], cwd=tools)


def cmd_nvim(args) -> int:
    """Run the Neovim plugin's headless tests (needs nvim >= 0.11, else fails); --unit leaves out the jailsp ones."""
    nvim = shutil.which("nvim")
    if nvim is None:
        print("nvim not found: the Neovim plugin tests need nvim 0.11 or newer. Install it "
              "(`brew install neovim`, or the release `nvim` in .github/pins.json) and put it on PATH.", file=sys.stderr)
        return 1
    banner = subprocess.run([nvim, "--version"], capture_output=True, text=True, encoding="utf-8").stdout.splitlines()
    found = re.match(r"NVIM v(\d+)\.(\d+)", banner[0]) if banner else None
    if found is None or (int(found.group(1)), int(found.group(2))) < (0, 11):
        print(f"{banner[0] if banner else 'nvim'} is not nvim 0.11 or newer, which the Neovim plugin tests need. "
              "Install a newer one (`brew install neovim`, or the release `nvim` in .github/pins.json).", file=sys.stderr)
        return 1
    env = {k: v for k, v in os.environ.items() if k != "JAILSP"}
    if "MINI_TEST_DIR" not in env:
        fetched = subprocess.run([sys.executable, str(ROOT / "tools" / "dev" / "fetch_mini_test.py")], capture_output=True, text=True, encoding="utf-8")
        if fetched.returncode:
            print(fetched.stderr, file=sys.stderr)
            return 1
        env["MINI_TEST_DIR"] = fetched.stdout.strip()
    if not args.unit:
        if cargo_build(["-p", "jai-language-server"], args.jobs):
            return 1
        env["JAILSP"] = str(cargo_binary("jailsp"))
    print("+ nvim -n --headless --clean -u tests/minimal_init.lua -c 'luafile tests/run.lua'", file=sys.stderr, flush=True)
    return subprocess.run([nvim, "-n", "--headless", "--clean", "-u", "tests/minimal_init.lua", "-c", "luafile tests/run.lua"],
                          cwd=ROOT / "editors" / "nvim", env=env).returncode


def cmd_emacs(args) -> int:
    """Run the Emacs package's ERT tests (needs emacs >= 29, else fails); --unit leaves out the jailsp ones."""
    emacs = shutil.which("emacs")
    if emacs is None:
        print("emacs not found: the Emacs package tests need Emacs 29 or newer. Install it "
              "(`brew install --cask emacs-app`, or `apt install emacs-nox`) and put it on PATH.", file=sys.stderr)
        return 1
    version = subprocess.run([emacs, "--batch", "--eval", "(princ emacs-version)"], capture_output=True, text=True, encoding="utf-8").stdout.strip()
    found = re.match(r"(\d+)\.(\d+)", version)
    if found is None or int(found.group(1)) < 29:
        print(f"Emacs {version or '?'} is not Emacs 29 or newer, which the Emacs package tests need (Eglot ships with 29).", file=sys.stderr)
        return 1
    env = {k: v for k, v in os.environ.items() if k != "JAILSP"}
    package = ROOT / "editors" / "emacs"
    suites = ["jai-mode-tests.el"]
    if not args.unit:
        if cargo_build(["-p", "jai-language-server"], args.jobs):
            return 1
        env["JAILSP"] = str(cargo_binary("jailsp"))
        suites.append("jai-eglot-tests.el")
    for suite in suites:
        command = [emacs, "--batch", "-Q", "-L", str(package), "-l", str(package / "tests" / suite), "-f", "ert-run-tests-batch-and-exit"]
        print("+ " + " ".join(command), file=sys.stderr, flush=True)
        if subprocess.run(command, cwd=package, env=env).returncode:
            return 1
    return 0


def vscode_settings(bin_dir: Path, formatter: Path, platform: str) -> dict:
    """Editor commands and new terminals use the same development toolchain."""
    suffix = ".exe" if platform == "win32" else ""
    terminal_platform = {"darwin": "osx", "win32": "windows"}.get(platform, "linux")
    separator = ";" if platform == "win32" else ":"
    return {
        "jacket.server.path": str(bin_dir / ("jailsp" + suffix)),
        "jacket.compiler.path": str(bin_dir / ("jaic" + suffix)),
        "jacket.jacket.path": str(bin_dir / ("jacket" + suffix)),
        "jacket.formatter.path": str(formatter),
        "jacket.stdlib.path": str(ROOT / "stdlib"),
        f"terminal.integrated.env.{terminal_platform}": {
            "PATH": separator.join([str(bin_dir), str(formatter.parent), "${env:PATH}"]),
            "JAIC_STDLIB": str(ROOT / "stdlib"),
        },
        # The extension ignores the folder's own tool paths in Restricted Mode.
        "security.workspace.trust.enabled": False,
        "update.mode": "none",
        "extensions.autoCheckUpdates": False,
        "telemetry.telemetryLevel": "off",
    }


def cmd_vscode_try(args) -> int:
    """Build the tools and the VS Code extension, then open it alone in a throwaway VS Code profile.

    `folder` is opened in place; without one, a copy of examples/ is, so edits never touch the repository.
    The profile lives in a new temporary folder (VS Code's IPC socket path must stay under 104 bytes).
    """
    code = shutil.which("code")
    if code is None and sys.platform == "darwin":
        bundled = Path("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code")
        code = str(bundled) if bundled.exists() else None
    if code is None:
        print("VS Code's `code` command not found (Command Palette: Shell Command: Install 'code' command in PATH)", file=sys.stderr)
        return 1
    profile = "debug" if args.debug else "release"
    if cargo_build([*([] if args.debug else ["--release"]), "-p", "jacket", "-p", "jaic-cli", "-p", "jai-language-server", "-p", "jailint"],
                   args.jobs):
        return 1
    bin_dir = TARGET / profile
    jaifmt = jaifmt_path()
    if not rebuild_jaifmt(bin_dir / ("jaic" + EXE)):
        return 1
    extension = ROOT / "editors" / "vscode"
    pnpm = shutil.which("pnpm")
    if pnpm is None:
        print("pnpm not found (corepack enable)", file=sys.stderr)
        return 1
    if run([pnpm, "install", "--frozen-lockfile", "--ignore-scripts"], cwd=extension) or run([pnpm, "run", "build"], cwd=extension):
        return 1

    scratch = Path(tempfile.mkdtemp(prefix="jacket-vscode-"))
    if args.folder:
        workspace = Path(args.folder).resolve()
    else:
        workspace = scratch / "examples"
        shutil.copytree(ROOT / "examples", workspace)
    settings = vscode_settings(bin_dir, jaifmt, sys.platform)
    user = scratch / "user" / "User"
    user.mkdir(parents=True)
    (user / "settings.json").write_text(json.dumps(settings, indent=2) + "\n", encoding="utf-8")
    print(f"+ code {workspace} (profile in {scratch})", file=sys.stderr, flush=True)
    return subprocess.run([code, "--new-window", "--user-data-dir", str(scratch / "user"),
                           "--extensions-dir", str(scratch / "extensions"),
                           f"--extensionDevelopmentPath={extension}", str(workspace)]).returncode


def cmd_test(args) -> int:
    failed = False
    narrowed = bool(args.crate or args.filter)
    if args.suite in ("cargo", "all"):
        scope = ["-p", args.crate] if args.crate else ["--workspace"]
        if shutil.which("cargo-nextest") is None:
            print("cargo-nextest not found: `brew install cargo-nextest` or `cargo install --locked cargo-nextest`", file=sys.stderr)
            return 1
        # The LSP formatting tests run the real formatter, including on shards that never run
        # the separate Jai format check. Build this checkout's copy before nextest starts.
        ensure_jaifmt(args.jobs)
        # The native tests link the pinned third-party libraries; jaic finds them in the default output
        # directory, so build whatever is missing there first (a no-op once they exist, and in CI after
        # tools/native_libs/ci_native_deps.sh).
        if run([sys.executable, str(ROOT / "tools" / "native_libs" / "build_native_libs.py"), "--missing"]):
            print("could not build the native libraries the native tests link", file=sys.stderr)
            return 1
        # The `ci` profile (.config/nextest.toml) leaves out the tests that need the separately supplied
        # reference sources or run in their own CI step; naming a crate or filter runs those too.
        profile = ["--ignore-default-filter"] if narrowed else []
        # CI spreads the tests over several jobs with --partition (nextest's `slice:K/N`, which deals
        # the tests out one at a time across all test binaries) and narrows a job with --expr (a
        # nextest filterset, applied on top of the profile's default filter).
        part = ["--partition", args.partition] if args.partition else []
        filterset = ["-E", args.expr] if args.expr else []
        # nextest builds every binary of the workspace before the first test starts. A test that built one
        # again for its package alone would replace the file under the other tests.
        built = {**os.environ, "JAIC_TEST_BINARIES_BUILT": "1"} if scope == ["--workspace"] else None
        failed |= bool(run(["cargo", "nextest", "run", "--profile", "ci", "-j", args.jobs, "--locked", "--no-fail-fast",
                            *profile, *part, *filterset, *scope, *args.filter], env=built))
        # nextest does not run doctests; the first partition runs them.
        if not args.partition or args.partition.split(":")[-1].startswith("1/"):
            failed |= bool(run(["cargo", "test", "--doc", "-j", args.jobs, "--locked", *scope]))
    if args.suite in ("tools", "all") and not narrowed:
        failed |= bool(run([sys.executable, "tools/run_tests.py"]))
    return int(failed)


def run_captured(cmd: list[str], cwd: Path = ROOT, stdin: str | None = None,
                 env: dict[str, str] | None = None, timeout: float | None = None) -> tuple[int, str]:
    """Run `cmd`, returning its exit status and its output (stdout and stderr together). A command still running
    after `timeout` seconds is killed and reports status 124."""
    try:
        done = subprocess.run(cmd, cwd=cwd, input=stdin, capture_output=True, text=True, env=env, timeout=timeout, encoding="utf-8")
    except OSError as error:
        return 127, f"{cmd[0]}: {error}\n"
    except subprocess.TimeoutExpired:
        return 124, f"{cmd[0]}: still running after {timeout:g} s, stopped\n"
    return done.returncode, done.stdout + done.stderr


def repo_check_failures(names: list[str], skip_missing: bool = False, staged: bool = False) -> dict[str, str]:
    """Run the named repository checks (all when empty); the output of each one that failed, by script.
    With `staged`, `style` checks only the staged blobs."""
    failures = {}
    for name in names or list(REPO_CHECKS):
        script = f"tools/ci/{REPO_CHECKS[name]}.py"
        if skip_missing and not (ROOT / script).is_file():
            continue
        status, output = run_captured([sys.executable, script, *(["--staged"] if staged and name == "style" else [])])
        if status:
            failures[script] = output
    return failures


def cmd_repo_checks(args) -> int:
    """The text checks CI runs on every push (and the pre-commit hook): file length and banners,
    repo paths named in docs and headers, `include_str!` inputs, and the undocumented public
    standard-library declarations (which builds `jaic`; the hook leaves it out). Every check runs."""
    failures = repo_check_failures(args.names)
    for script, output in failures.items():
        print(f"{script} failed:", file=sys.stderr)
        sys.stderr.write(output)
    return int(bool(failures))


def install_hooks() -> bool:
    """Point core.hooksPath at the relative `.githooks`, so every worktree runs its own tree's hooks.

    Set in the shared config; a worktree-level value (extensions.worktreeConfig) would override it,
    so that one is removed. Does nothing in CI or outside a git checkout."""
    if os.environ.get("CI") or not (ROOT / ".githooks").is_dir():
        return False
    if run_captured(["git", "rev-parse", "--git-dir"])[0]:
        return False
    current = run_captured(["git", "config", "--local", "--get", "core.hooksPath"])[1].strip()
    if run_captured(["git", "config", "--worktree", "--get", "core.hooksPath"])[0] == 0:
        run_captured(["git", "config", "--worktree", "--unset", "core.hooksPath"])
    if current != ".githooks":
        if run_captured(["git", "config", "--local", "core.hooksPath", ".githooks"])[0]:
            return False
        print(f"core.hooksPath set to .githooks (was {current or 'unset'})", file=sys.stderr)
    return True


def cmd_hooks(args) -> int:
    return 0 if install_hooks() else 1


class Hook:
    """State of one pre-commit run: the temp export of the staged files and the failures so far."""

    def __init__(self, tmp: Path):
        self.tmp = tmp
        self.failed = False
        self.fixes: list[str] = []
        self.skip = os.environ.get("JAI_HOOK_SKIP", "").split()
        self.verbose = bool(os.environ.get("JAI_HOOK_VERBOSE"))
        # Prebuilt-toolchain jobs have no Rust: the opt-in skips every step that needs cargo (and never builds).
        self.no_cargo = bool(os.environ.get("JACKET_HOOKS_NO_CARGO"))
        self.no_build = bool(os.environ.get("JAI_HOOK_NO_BUILD")) or self.no_cargo
        self.cargo_missing = False
        self.shared_target = False

    def need_cargo(self, step: str) -> bool:
        """Whether `step` can use cargo. Without cargo and without the opt-in it fails the hook, once."""
        if self.no_cargo:
            self.say(f"JACKET_HOOKS_NO_CARGO is set; skipping {step}")
            return False
        if shutil.which("cargo"):
            return self.own_target(step)
        if not self.cargo_missing:
            self.cargo_missing = True
            print(f"pre-commit: cargo not found (needed to {step}): install Rust (https://rustup.rs), "
                  "or set JACKET_HOOKS_NO_CARGO=1 in a job with only a prebuilt toolchain", file=sys.stderr)
            self.failed = True
            self.fixes.append("install Rust, or export JACKET_HOOKS_NO_CARGO=1 (jobs without Rust only)")
        return False

    def own_target(self, step: str) -> bool:
        """Whether cargo builds into a directory only this checkout uses (`cargo_target_dir_is_own`). A shared one
        holds whichever checkout built last, so its `jaic` or `jailint` may not be this one's; the hook fails, once,
        rather than run it."""
        if cargo_target_dir_is_own():
            return True
        if not self.shared_target:
            self.shared_target = True
            print(f"pre-commit: cargo builds into {cargo_target_dir(resolve=True)}, which other checkouts share "
                  f"(needed to {step}): set CARGO_TARGET_DIR to a directory for this job", file=sys.stderr)
            self.failed = True
            self.fixes.append("export CARGO_TARGET_DIR=<a directory for this job>, then commit again")
        return False

    def build(self, command: list[str]) -> tuple[int, str]:
        """`run_captured(command)` in a build slot, held only for that command. Under a commit that holds git's
        index lock (`commit -- <paths>`) it does not wait for a slot: the hook fails, so the lock is released
        and other commits in the worktree are not blocked behind a long build elsewhere."""
        try:
            with build_slot.slot(wait=not build_slot.index_locked()):
                return run_captured(command, timeout=build_timeout())
        except build_slot.SlotBusy as busy:
            message = (f"pre-commit: {busy}; waiting would hold .git/index.lock and block other commits in this "
                       "worktree")
            self.failed = True
            self.fixes.append("commit again when a build slot is free")
            return 1, message + "\n"

    def skipped(self, name: str) -> bool:
        return name in self.skip

    def say(self, message: str) -> None:
        if self.verbose:
            print(f"pre-commit: {message}", file=sys.stderr)

    def missing(self, tool: str, fix: str) -> None:
        """Fails the hook for a check whose tool is not there: a check never passes by not running. `fix` says how
        to get the tool (or, for a check that does not apply, that `JAI_HOOK_SKIP` names it on purpose)."""
        self.fail(fix, f"pre-commit: no {tool}: {fix}")

    def fail(self, fix: str, output: str = "") -> None:
        if output:
            sys.stderr.write(output if output.endswith("\n") else output + "\n")
        self.failed = True
        self.fixes.append(fix)


def build_timeout() -> float:
    """Seconds a hook's cargo build may run (`JACKET_HOOK_BUILD_TIMEOUT`, default 1800). A build that never
    finishes is usually waiting for cargo's lock on a target directory another build holds, which prints
    nothing while the hook captures its output."""
    raw = os.environ.get("JACKET_HOOK_BUILD_TIMEOUT", "1800")
    try:
        return float(raw)
    except ValueError:
        raise SystemExit(f"JACKET_HOOK_BUILD_TIMEOUT must be a number of seconds, not {raw!r}")


def hook_warn(message: str) -> None:
    print(f"pre-commit: warning: {message}", file=sys.stderr)


def hook_jaic(hook: Hook) -> Path | None:
    """The debug jaic cargo builds from this checkout (a no-op when current); None (the hook failing when the build
    did) without a build or when it fails. Never another checkout's jaic: it may not compile this jaifmt."""
    if hook.no_build:
        return None
    if hook.need_cargo("build jaic"):
        hook.say("building jaic")
        status, output = hook.build(["cargo", "build", "--quiet", "-p", "jaic-cli"])
        if status == 0:
            return cargo_binary("jaic", "debug")
        hook.fail("cargo build -p jaic-cli", output)
    return None


def hook_jaifmt(hook: Hook) -> str | None:
    """`JACKET_JAIFMT` when set, else target/jaifmt built from this checkout (built when missing or stale), else None
    after failing the hook. Never
    another checkout's build or an installed jaifmt: their rules can differ from this checkout's and fail files that
    are formatted. `JACKET_JAIFMT` is the caller's promise that its jaifmt matches this checkout, for a job with
    a prebuilt toolchain and no cargo; the hook runs it as is, without the staleness or origin checks."""
    prebuilt = os.environ.get("JACKET_JAIFMT")
    if prebuilt:
        if shutil.which(prebuilt):
            return prebuilt
        hook.missing("jaifmt", f"JACKET_JAIFMT={prebuilt} is not an executable: point it at this checkout's jaifmt")
        return None
    out = jaifmt_path()
    jaic = hook_jaic(hook)
    if jaic is not None and stale_jaifmt(out, jaic):
        hook.say("rebuilding jaifmt")
        try:
            with build_slot.slot(wait=not build_slot.index_locked()):
                rebuilt = rebuild_jaifmt(jaic, quiet=True)
        except build_slot.SlotBusy as busy:
            hook.fail("commit again when a build slot is free",
                      f"pre-commit: {busy}; waiting would hold .git/index.lock and block other commits in this worktree")
            return None
        if not rebuilt:
            hook.fail(f"build jaifmt: `python3 tools/dev/dev.py build`; the hook will not use the stale {out}",
                      f"pre-commit: could not rebuild {out} with {jaic}")
            return None
    if not out.is_file():
        hook.missing("jaifmt", "build one from this checkout with `python3 tools/dev/dev.py ensure-jaifmt`, or set "
                     "JACKET_JAIFMT to this checkout's jaifmt")
        return None
    if built_elsewhere(out):
        hook.missing("jaifmt", f"{out} was built from another checkout ({jaifmt_stamp(out).read_text(encoding="utf-8").strip()}): "
                     "rebuild it with `python3 tools/dev/dev.py ensure-jaifmt`")
        return None
    return str(out)


def hook_jailint(hook: Hook) -> str | None:
    """The optimized jailint cargo builds from this checkout (the one `dev.py build` makes; a debug build lints
    about ten times slower), else (without a build) an existing one newer than its sources, else None after failing the hook. Never another jailint: an older one rejects rules this checkout's `jacket.toml` names.
    Cargo links this checkout's build into the target directory even when nothing changed, so a shared
    directory never keeps another checkout's binary under the name."""
    if not hook.no_build and hook.need_cargo("build jailint"):
        hook.say("building jailint")
        status, output = hook.build(["cargo", "build", "--quiet", "--release", "-p", "jailint"])
        if status == 0:
            return str(cargo_binary("jailint", "release"))
        hook.fail("cargo build --release -p jailint", output)
        return None
    binaries = [p for p in (cargo_binary("jailint", "release"), cargo_binary("jailint", "debug")) if p.is_file()]
    fresh = [p for p in binaries if not stale(p, *JAILINT_SOURCES)]
    if fresh:
        return str(fresh[0])
    hook.missing("jailint", "build one from this checkout with `cargo build --release -p jailint`")
    return None


def hook_spacing(hook: Hook) -> str | None:
    """The debug rust-spacing cargo builds from this checkout, else (without a build) an existing one newer than
    its sources, else None after failing the hook."""
    if not hook.no_build and hook.need_cargo("build rust-spacing"):
        hook.say("building rust-spacing")
        status, output = hook.build(["cargo", "build", "--quiet", "-p", "rust-spacing"])
        if status == 0:
            return str(cargo_binary("rust-spacing", "debug"))
        hook.fail("cargo build -p rust-spacing", output)
        return None
    binary = cargo_binary("rust-spacing", "debug")
    if binary.is_file() and not stale(binary, "tools/rust-spacing", "Cargo.lock"):
        return str(binary)
    hook.missing("rust-spacing", "build one from this checkout with `cargo build -p rust-spacing`")
    return None


# The `// test:` notes that mark a negative fixture: jailint's folder scans leave it out, since it
# breaks the rules on purpose.
NEGATIVE_NOTE = re.compile(r"^//\s*test:.*\b(compile_fail|should_fail|xfail)\b")


def negative_fixture(path: str) -> bool:
    """Whether `path` is a negative fixture: in a `tests/compile_fail/` folder, or marked by a note in the comment
    lines that open the file. jailint lints a file named on its command line even then, so the hook skips these.

    >>> negative_fixture("stdlib/Csv/tests/compile_fail/bad.jai")
    True
    """
    if "/tests/compile_fail/" in f"/{path}":
        return True
    for line in (ROOT / path).read_text(errors="replace", encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("//"):
            return False
        if NEGATIVE_NOTE.match(line):
            return True
    return False


def format_ignored(config: Path, path: str) -> bool:
    """Whether the `[format] ignore` of `config` (a jacket.toml) leaves `path` unformatted. jaifmt takes the settings
    of the jacket.toml nearest a file, so one inside a project of its own (a book example) would miss the root's list.

    >>> format_ignored(ROOT / "jacket.toml", "tests/lint/double_free/bad.fixed.jai")
    True
    """
    if not config.is_file():
        return False
    fmt = tomllib.loads(config.read_text(encoding="utf-8")).get("format", {})
    return any(path_glob.matches(pattern, path) for pattern in fmt.get("ignore", []))


def lint_excluded(config: Path, path: str) -> bool:
    """Whether the `[lint] exclude` of `config` (a jacket.toml) leaves `path` out of a lint run: the files a folder
    scan skips, such as the lint rules' deliberately bad cases. jailint lints a file named on its command line even
    then, so the hook applies the setting itself, with the patterns `jailint` reads (`path_glob`).

    >>> lint_excluded(ROOT / "jacket.toml", "tests/lint/double_free/bad.jai")
    True
    """
    if not config.is_file():
        return False
    lint = tomllib.loads(config.read_text(encoding="utf-8")).get("lint", {})
    return any(path_glob.matches(pattern, path) for pattern in lint.get("exclude", []))


def check_jai(hook: Hook, jai: list[str]) -> None:
    if not hook.skipped("jaifmt"):
        jaifmt = hook_jaifmt(hook)
        formatted = [f for f in jai if not format_ignored(hook.tmp / "jacket.toml", f)]
        if jaifmt is not None and formatted:
            hook.say("jaifmt --check")
            # The export of the staged blobs, as it will be committed.
            status, output = run_captured([jaifmt, "--check", *formatted], cwd=hook.tmp)
            if status:
                hook.fail("jaifmt <files>", output)
    if not hook.skipped("jailint"):
        jailint = hook_jailint(hook)
        if jailint is None:
            return
        # Linting needs the whole program around a file, so it reads the working tree.
        _, changed = run_captured(["git", "diff", "--name-only", "--", *jai])
        if changed.split():
            hook_warn("partially staged, linted as in the working tree: " + " ".join(changed.split()))
        # A platform's modules (Windows, Linux, X11, ...) cannot compile on another host, as in `just lint`.
        hook.say("jailint -D warnings")
        lintable = [f for f in jai if not negative_fixture(f) and not lint_excluded(hook.tmp / "jacket.toml", f)]
        if not lintable:
            return
        status, output = run_captured([jailint, "-D", "warnings", "--allow-incomplete", *lintable])
        if status:
            hook.fail("jailint --fix <files>   (then fix the rest by hand)", output)


def check_rust(hook: Hook, rust: list[str]) -> None:
    if not hook.skipped("rustfmt") and hook.need_cargo("run rustfmt"):
        if run_captured(pinned_rust.rustfmt_command("--version"))[0]:
            hook.missing("rustfmt", f"rustup toolchain install {pinned_rust.nightly()} --profile minimal --component rustfmt")
        else:
            bad = False
            for f in rust:
                # Stdin mode: no module following, and the staged text is what is read. It reports a
                # diff but still exits 0, so any output counts as a failure.
                _, blob = run_captured(["git", "show", f":{f}"])
                status, output = run_captured(pinned_rust.rustfmt_command("--check", "--edition", "2024"), stdin=blob)
                if status or output.strip():
                    print(f"rustfmt: {f} would change", file=sys.stderr)
                    sys.stderr.write(output.replace("<stdin>", f))
                    bad = True
            if bad:
                hook.failed = True
                hook.fixes.append("just fmt --lang rust")
    if not hook.skipped("spacing"):
        spacing = hook_spacing(hook)
        if spacing is not None:
            hook.say("rust-spacing --check")
            status, output = run_captured([spacing, "--check", *rust], cwd=hook.tmp)
            if status:
                hook.failed = True
                hook.fixes.append("cargo run -p rust-spacing")
                sys.stderr.write("rust-spacing: needs blank lines:\n" + output.replace(f"{hook.tmp}/", ""))


def check_shell(hook: Hook, shell: list[str]) -> None:
    if hook.skipped("shellcheck"):
        return
    if not shutil.which("shellcheck"):
        hook.missing("shellcheck", "install shellcheck (https://www.shellcheck.net)")
        return
    hook.say("shellcheck")
    # The staged copies, so the findings are about what will be committed. A sourced file is often
    # not staged, so SC1091 (cannot follow it) is left to CI, which checks every script together.
    status, output = run_captured(["shellcheck", "-e", "SC1091", *shell], cwd=hook.tmp)
    if status:
        hook.fail("shellcheck <files>", output)


def check_python(hook: Hook, python: list[str]) -> None:
    """CI runs `ruff check tools .github` with ruff.toml; the staged copies get the same rules here."""
    if hook.skipped("ruff"):
        return
    if not shutil.which("ruff"):
        hook.missing("ruff", "pip install ruff")
        return
    hook.say("ruff check")
    status, output = run_captured(["ruff", "check", "--no-cache", *python], cwd=hook.tmp)
    if status:
        hook.fail("ruff check <files>", output)


def check_workflows(hook: Hook, workflows: list[str]) -> None:
    """GitHub rejects a whole workflow file it cannot parse, and then none of its jobs run."""
    if hook.skipped("actionlint"):
        return
    if not shutil.which("actionlint"):
        hook.missing("actionlint", "install actionlint (https://github.com/rhysd/actionlint)")
        return
    hook.say("actionlint")
    # Shell lint is left to the shellcheck step's own rules; this is about the workflow itself.
    status, output = run_captured(["actionlint", "-shellcheck=", "-pyflakes=", *workflows])
    if status:
        hook.fail("actionlint <workflows>", output)


def stale_locks() -> list[str]:
    """The manifests whose lock file no longer matches them (CI builds with --locked)."""
    stale = []
    for manifest in ("Cargo.toml", "fuzz/Cargo.toml"):
        if not (ROOT / manifest).is_file():
            continue
        status, output = run_captured(["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
                                       "--manifest-path", str(ROOT / manifest)])
        if status and "cannot update the lock file" in output:
            stale.append(manifest)
    return stale


def lock_fix(manifest: str) -> str:
    return f"cargo metadata --format-version 1 --manifest-path {manifest} >/dev/null"


def check_locks(hook: Hook) -> None:
    """A manifest change must come with its lock files."""
    hook.say("checking the lock files")
    for manifest in stale_locks():
        print(f"pre-commit: {os.path.dirname(manifest) or '.'}/Cargo.lock is out of date", file=sys.stderr)
        hook.failed = True
        hook.fixes.append(lock_fix(manifest))


def check_editor(hook: Hook) -> None:
    """The VS Code grammar and schemas are generated from the compiler and config sources."""
    reason = editor_skip_reason()
    if reason:
        hook.missing("node 24", f"{reason.split(':')[0]}; install node 24 (https://nodejs.org)")
        return
    for script in EDITOR_SCRIPTS:
        hook.say(f"running {' '.join(script)} --check")
        status, output = run_captured(["node", f"scripts/{script[0]}", *script[1:], "--check"],
                                      cwd=ROOT / "editors" / "vscode")
        if status:
            hook.fail(f"(cd editors/vscode && node scripts/{' '.join(script)})", output)


def cmd_precommit(args) -> int:
    """Format and lint the staged files only (the git pre-commit hook; docs/maintainers/tools/development.md#pre-commit-hook)."""
    everything = tracked(staged("all-files"))
    deleted = deleted_files()
    if not everything and not deleted:
        return 0
    return precommit_checks(everything, deleted)


def deleted_files() -> list[str]:
    """What the commit removes: nothing to format or lint, but the whole-tree checks may now fail."""
    status, out = run_captured(["git", "-c", "core.quotepath=off", "diff", "--cached", "--name-only",
                                "--no-renames", "--diff-filter=D"])
    return out.splitlines() if status == 0 else []


def precommit_checks(everything: list[str], deleted: list[str] = ()) -> int:
    jai, rust, shell = staged("jai"), staged("rust"), staged("shell")
    with tempfile.TemporaryDirectory(prefix="jai-pre-commit.") as tmp:
        hook = Hook(Path(tmp))
        # Check what will be committed, not what is in the working tree: export the staged blobs.
        python = [f for f in everything if f.endswith(".py") and f.startswith(("tools/", ".github/"))]
        exported = "".join(f + "\0" for f in (*jai, *rust, *shell, *python))
        done = subprocess.run(["git", "checkout-index", f"--prefix={tmp}/", "-z", "--stdin"], cwd=ROOT,
                              input=exported, text=True, capture_output=True, encoding="utf-8")
        if done.returncode:
            print(f"pre-commit: could not export the staged files to check them:\n{done.stderr}", file=sys.stderr)
            return 1
        # Config the tools read, as staged. A folder's own jacket.toml (a theme's, a package's) sets its
        # jaifmt rules, so every one goes along, not just the root's.
        configs = run_captured(["git", "-c", "core.quotepath=off", "ls-files", "--", "*jacket.toml"])[1].split("\n")
        for cfg in (*filter(None, configs), "rustfmt.toml", "rust-toolchain.toml", "ruff.toml"):
            status, text = run_captured(["git", "show", f":{cfg}"])
            if status == 0:
                (hook.tmp / cfg).parent.mkdir(parents=True, exist_ok=True)
                (hook.tmp / cfg).write_text(text, encoding="utf-8")
        if jai:
            check_jai(hook, jai)
        if rust:
            check_rust(hook, rust)
        if shell:
            check_shell(hook, shell)
        if python:
            check_python(hook, python)
        workflows = [f for f in everything if f.startswith(".github/workflows/") and f.endswith((".yml", ".yaml"))]
        if workflows:
            check_workflows(hook, workflows)
        # `style` reads the staged blobs; the others read the working tree, so a partly staged file is checked as it is on disk.
        if not hook.skipped("repo"):
            hook.say("repo checks")
            for script, output in repo_check_failures([n for n in REPO_CHECKS if n not in BUILT_REPO_CHECKS], skip_missing=True, staged=True).items():
                hook.fail(f"python3 {script}", output)
        staged_text = "\n".join([*everything, *deleted])
        if (not hook.skipped("locks") and re.search(r"Cargo\.(toml|lock)$", staged_text, re.M)
                and hook.need_cargo("check the lock files")):
            check_locks(hook)
        if (not hook.skipped("editor") and (ROOT / "editors" / "vscode" / "scripts").is_dir()
                and re.search(r"^(crates/|editors/vscode/)", staged_text, re.M)):
            check_editor(hook)
        if hook.failed:
            print("\npre-commit: checks failed. Fix, re-stage (git add) and commit again:" +
                  "".join(f"\n  {fix}" for fix in hook.fixes), file=sys.stderr)
            print("pre-commit: or skip the hook once with: git commit --no-verify", file=sys.stderr)
            return 1
    return 0


def use_this_checkouts_stdlib() -> None:
    """Point the tools this script runs at this checkout's stdlib, unless the caller chose one. A binary in a
    shared target directory may have been built from another checkout, whose built-in stdlib path is wrong here."""
    os.environ.setdefault("JAIC_STDLIB", str(ROOT / "stdlib"))


def main() -> int:
    use_this_checkouts_stdlib()
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    for name, fn in (("build", cmd_build), ("ensure-jaifmt", cmd_ensure_jaifmt), ("docs", cmd_docs), ("run-example", cmd_run_example), ("fmt", cmd_fmt), ("lint", cmd_lint), ("editor", cmd_editor), ("site-assets", cmd_site_assets), ("tools-scripts", cmd_tools_scripts),
                     ("nvim", cmd_nvim), ("emacs", cmd_emacs), ("vscode-try", cmd_vscode_try), ("test", cmd_test),
                     ("repo-checks", cmd_repo_checks), ("precommit", cmd_precommit), ("hooks", cmd_hooks)):
        p = sub.add_parser(name)
        p.set_defaults(fn=fn)
        p.add_argument("-j", "--jobs", default="3")
        if name in ("build", "lint"):
            p.add_argument("--release", action="store_true")
        if name == "build":
            p.add_argument("--no-native", action="store_true",
                           help="skip the native libraries and Bindings_Generator helpers")
        if name == "run-example":
            p.add_argument("name", nargs="?", default="", help="default: list the examples")
            p.add_argument("program_args", nargs=argparse.REMAINDER)
        if name == "docs":
            p.add_argument("--wasm", action="store_true", help="build the browser compiler so Run buttons work")
            p.add_argument("--no-test-examples", action="store_true", help="skip running the examples (faster)")
            p.add_argument("--serve", action="store_true")
            p.add_argument("--port", default="8000")
        if name in ("site-assets", "tools-scripts"):
            p.add_argument("--fix", action="store_true", help="format instead of checking")
        if name in ("fmt", "lint"):
            p.add_argument("--lang", choices=["jai", "rust", "all"], default="all")
            p.add_argument("--staged", action="store_true")
            if name == "lint":
                p.add_argument("--os", choices=["linux", "windows", "macos", "wasm"], default="")
            p.add_argument("paths", nargs="*")
            p.add_argument("--check" if name == "fmt" else "--fix", action="store_true")
        if name == "repo-checks":
            p.add_argument("names", nargs="*", choices=list(REPO_CHECKS), help="default: all")
        if name == "precommit":
            p.add_argument("hook_args", nargs="*", help="what git passes the hook (unused)")
        if name in ("nvim", "emacs"):
            p.add_argument("--unit", action="store_true")
        if name == "vscode-try":
            p.add_argument("--debug", action="store_true")
            p.add_argument("folder", nargs="?", default="")
        if name == "test":
            p.add_argument("--suite", choices=["cargo", "tools", "all"], default="all")
            p.add_argument("-p", "--crate", default="")
            p.add_argument("--partition", default="", help="run one part of the tests, e.g. slice:1/4")
            p.add_argument("--expr", default="", help="a nextest filterset narrowing the tests")
            p.add_argument("filter", nargs="*")
    args = parser.parse_args()
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
