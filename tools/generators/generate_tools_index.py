#!/usr/bin/env python3
"""Write tools/README.md: every entry-point script under tools/ with its purpose and who runs it.

    python3 tools/generators/generate_tools_index.py [--check]

An entry point is a Python file with a `__main__` guard that is not a test, not part of `toolkit/` and not a
test fixture. Its purpose is the first line of its module docstring. Its callers are the places that name it:
`CI` (a workflow or composite action), `just` (the Justfile), `hook` (a git hook) and `tools` (another script,
shell file or data file under tools/). A script nothing names is listed with `-`; it is run by hand. Docs do not count as
callers, so a docs-only change cannot make the index stale.

There is deliberately no single front-door script: job selection (tools/ci/ci_changes.py) reads the
script paths out of the workflows' `run:` lines, and one front door would hide them.

`tools/` holds the repo's build, check, generation and CI scripts (Python and Node, standard library only). One folder per subsystem; the files at the top (`repo_output.py`, ...) are shared helpers every folder imports by bare name, and newer shared helpers live in `toolkit/`.

## Finding a script

`tools/README.md` lists every Python entry point with its one-line purpose and where it is called from. It is generated, so after adding, renaming or deleting a script, or changing which workflow runs it, run `python3 tools/generators/generate_tools_index.py`. A script's purpose is the first line of its module docstring, so write one.

There is no single front-door script: CI job selection reads script paths out of the workflows' `run:` lines. Keep calling scripts by path.

## Folders

| Folder | What lives there |
|---|---|
| `bench/` | Compile, lsp, lint and fmt benchmark harness (benchmarks) |
| `bindings/` | SDL3 and WebGPU native builds and tests, the WebGPU generator; `generator/` writes the C library bindings (SDL3's too) (C library bindings) |
| `browser/` | Wasm engine build, playground policy, browser release packaging |
| `ci/` | Change detection (`ci_changes.py`), source and dependency-age checks, runner install scripts |
| `corpus/` | Upstream smoke runs, conformance corpus generators |
| `dev/` | The workflow behind the Justfile (`dev.py`), format checks, staged-file lists, `linux_x64.sh` (container) |
| `developer_checks/` | Checks of the Bindings_Generator tooling; `check_developer_tools.py` runs them as one unittest module. A new `check_developer_*.py` needs a `CHECKS` entry. Target triples come from `toolkit.platforms` (re-exported as `dev_common.TRIPLES`); `dev_common.WINDOWS_ARCHES` and `LINUX_ARCHES` are the per-architecture loop lists |
| `differential/` | `jaic_diff.py`, `jaic_meta.py`, `jaic_reduce.py`, `jaic_sweep.py`, `jaigen.py` (testing, metamorphic tests) |
| `fuzz/` | The fuzz workspace, manifests, regressions and stdlib hooks (fuzzing) |
| `generators/` | Generators of checked-in files |
| `lsp/` | Language-server comparison with the compiler (LSP comparison) |
| `native_libs/` | Builds of the third-party C libraries the stdlib binds, and CI native stages: `build_native_libs.py`, `ci_native_deps.sh` |
| `binding_providers/` | Pinned native providers built for the binding tests (`build_dependencies.py`), and rpmalloc profiles |
| `numerics/` | The generator of the `stdlib/Math` numeric test program |
| `portable/` | Portable stdlib fixtures and checks |
| `stdlib/` | The stdlib test engine, suite runners, conformance runners |
| `toolkit/` | Shared helpers (below) |
| `window_render/` | Window/render suite |

## Shared helpers (`toolkit/`)

Import them folder-qualified: `from toolkit.hashing import sha256_file`.

| Module | What it gives |
|---|---|
| `toolkit.repo` | `ROOT` (never recompute it from `__file__`), `git_files(*patterns)` (the index's paths), `cargo_target_dir()`, `cargo_binary()`, `jaifmt_path()`, `stdlib_env()` |
| `toolkit.host` | `host_os()`, `host_cpu()`, `exe_name()`, `brew_prefix()`, `require_tool(name, hint)` (a tool on `PATH`, or exit with the hint) |
| `toolkit.llvm` | `tool(name)` and `require(name)`: an LLVM program from the one search order in LLVM setup. A script that needs `llvm-ar` calls `require("llvm-ar")`; it never tries `ar` after it |
| `toolkit.platforms` | `PLATFORMS`, `TRIPLES`, `WINDOWS_TRIPLES`, `MINGW_PREFIXES`: the `<os>-<cpu>` names and their compiler targets; `toolkit/test_platforms.py` fails when they disagree with `crates/jaic/src/target.rs` (OS and CPU names, Windows and Linux triples) |
| `toolkit.hashing` | `sha256_file`, `sha256_bytes` |
| `toolkit.age_policy` | `MIN_AGE` (the 14-day rule), `parse_time`, and the JSON answer cache helpers (`load_cache`, `save_cache`, `recent`) shared by the cargo and action-pin age checks |
| `toolkit.download` | `fetch(url, ...)` with retries (the one download path; don't call `urllib` directly); `pinned(url, sha256, name)` caches under `~/.cache/jaic/` and exits on a digest mismatch; `pinned_archive(url, sha256, root, destination)` verifies a `.tar.*` or `.zip` and extracts its `root` folder |
| `toolkit.process` | `run(command, ...)` (checked, echoes the command); `NEW_GROUP` and `kill_tree(process)` start a child in its own group and kill it with its descendants (use these, not `os.killpg`); `run_expect(...)` raises unless stdout, status and stderr match; `output(command...)` is stripped stdout, empty on failure |
| `toolkit.lsp` | `Lsp` (a minimal language-server client), and `encode` / `FrameDecoder`, the one `Content-Length` framing the bench client and the PGO trainer share |
| `toolkit.coverage_json` | `dumps(value)`: the coverage ledger format, one declaration per line |
| `toolkit.cli` | `add_jaic_argument(parser)`: the shared `--jaic` option |

Add a helper to `toolkit/` when a third script needs it, with a test in `toolkit/test_toolkit.py`. Folder-specific helpers stay in the folder. Scratch output goes through `repo_output.output_dir()`, never `ROOT / "target"`; `check_source_style.py` enforces this, and also rejects machine-specific paths (a mounted volume or a user's home folder) in any tracked file (tests with fake homes are listed in `HOST_PATH_ALLOWED`). Script file names are `snake_case`.

## Generated files

Every generator of a checked-in file takes `--check` (exit 1 if the file differs). Edit a generator, rerun it without `--check`, commit both. `python3 tools/generators/check_generated.py` runs them all (`--offline` skips the ones that download input). The C library bindings generator (`tools/bindings/generator/generate.py`) is not one of them: it needs a release `jaic`, libclang and MinGW-w64, so it is run by hand (C library bindings). It discovers generators by module-level literals:

```python
OUTPUTS = ["stdlib/Basic/powers-of-five.jai"]   # required: repo-relative files it writes
FORMATTED = True   # formats through the repository jaifmt
DOWNLOADS = True   # downloads pinned input, so --offline skips it
```
Any script under `tools/` that defines `OUTPUTS` is run, and a script in `tools/generators/` with a `__main__` guard must define a non-empty `OUTPUTS`. A new generator needs no edit to the checker.

`generate_reference_docs.py` writes `docs/reference/` from the tools themselves (their `--help`, the environment-variable registry and the lint rules). Edit the code that defines a variable, rule or flag, not the pages.

## Running tests

`build_portable.py zip` writes the stdlib ZIP fixtures with fixed timestamps and Unix metadata so the bytes are reproducible; keep those fields explicit when adding an entry (`portable/test_build_portable.py` covers it).

`tools/` has no `__init__.py`, so plain `unittest discover` skips subfolders. Use `python3 tools/run_tests.py [FOLDER ...] [-p PATTERN]... [--skip FOLDER]... [-v] [-j N] [--timeout S]`: one `discover` per folder, each in its own process, run in parallel. Folders run at the same time, so tests must not share scratch paths. A folder that needs prepared inputs has an entry in `FIXTURES`; when the inputs cannot be prepared the folder fails with the fix, and `--skip FOLDER` deselects it on purpose. A script that only runs a suite by hand must not be named `test_*.py`. The SDL tests in `bindings/` need `SDL_TEST_TMPDIR` and prepared sources: `run_tests.py` prepares them, and run by hand without them they skip with the command to prepare them. When `CI` is set a missing input is an error instead, so CI cannot skip them silently. Node tests (`tools/browser/test_*.mjs`) run with `node --test`.

## Adding a tool

1. Put it in its subsystem's folder; name tests `test_<thing>.py` next to it.
2. Import across folders qualified (`from toolkit.download import fetch`); the top-level helpers stay bare. A module other folders import is imported qualified by its siblings too, so there is one copy in `sys.modules`.
3. Find the repo root with `toolkit.repo.ROOT`.
4. Reference it by full path in workflows, the Justfile, docs and `ci_changes.py` filters.

## Module path

Python puts a script's own folder on `sys.path`, not `tools/`. A script in a `tools/` subfolder that imports `toolkit`, `repo_output` or another folder's package (directly, or through a sibling module) starts with one statement above those imports:

```python
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
```
It adds `tools/` after the script's own folder, whatever the depth, so every script runs as `python3 tools/<folder>/x.py` from any folder, with no environment variable and no install step. `python3 tools/ci/check_tool_bootstrap.py` lists scripts that need the statement and lack it; `--fix` adds it. The check runs with the other repository checks and also fails on any file that names the retired import-path environment variable.

Tests are not scripts: `tools/run_tests.py` runs each folder through `tools/discover_tests.py`, which sits in `tools/` and so has it on the path. Run one file by hand with `python3 tools/run_tests.py -p tools/<folder>/test_x.py`.

## Environment and Python versions

`JACKET_OUTPUT_DIR` relocates `target/`. Python 3.11+ and Node 24 are the only requirements beyond each subsystem's toolchain (importing `toolkit` stops with an install hint on an older Python, so a script imports it before `tomllib`), except `dev.py` and the `toolkit` and `repo_output` modules it imports, which the git hooks run on the system Python (3.9 on macOS): keep `from __future__ import annotations` in them and avoid `tomllib` at import time. `toolkit.repo.stdlib_env()` keeps `JAIC_PRELUDE` from the caller (prelude selection).
"""

import argparse
import ast
from pathlib import Path
import re
import sys
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT, git_files

OUTPUTS = ["tools/README.md"]

INDEX = "tools/README.md"
HOOKS = ".git" + "hooks/"  # the repository's git hooks folder
SKIPPED_PARTS = {"__pycache__", "node_modules", "target", "fixtures"}
MAIN_GUARD = re.compile(r"""^if\s+__name__\s*==\s*["']__main__["']\s*:""", re.MULTILINE)
TEXT_SUFFIXES = {".py", ".sh", ".yml", ".yaml", ".json", ".ts", ".ps1", ".toml", ".nix"}

HEADER = """# Tools

Generated by `tools/generators/generate_tools_index.py`; do not edit it by hand (`check_generated.py` fails when it is stale).

Every Python entry point under `tools/`, by folder. Run one with `python3 tools/<folder>/<script>.py` from any folder.
Folder layout, conventions and the shared `toolkit/` are in tools/generators/generate_tools_index.py (`tools/generators/generate_tools_index.py`).

**Called by** says where a script is named: `CI` (a workflow or composite action), `just` (the Justfile), `hook`
(a git hook), `tools` (another script, shell file or data file under `tools/`, including one that loads it by its
module name). A `-` means nothing names it: it is run by hand (a bench, a probe, a corpus fetcher or a generator).
Docs do not count.

There is no single front-door script on purpose: CI job selection reads script paths out of the workflows, and one
front door would hide them.

The Node scripts under `tools/` are erasable TypeScript that `node` runs directly (no build step). Their lint,
type and format checks are `just tools-scripts`.

`node tools/dev/doc_a11y.ts http://127.0.0.1:8000/` checks a served documentation site with
hash-pinned axe-core and installed Chrome (`CHROME_PATH` overrides discovery). It checks six page kinds
in both themes at desktop and 320px widths. `python3 tools/run_tests.py -p tools/dev/test_doc_palette.py`
checks palette contrast. Both run in the documentation publishing workflow.

`node tools/dev/doc_layout.ts http://127.0.0.1:8000/` checks the same site for layout shift: a sample of
page kinds (or `--all`) loaded, reloaded, left and returned to, and swapped in by the site's navigator, at
1280px and 375px in both themes, failing on any layout shift or any element that moves after the first
frame. It runs in the same workflow step.

`node editors/vscode/scripts/build.ts doc-image` regenerates the documentation social PNG with the
extension's pinned `@resvg/resvg-js`; `--check` compares the result.
"""


def tracked_files(root):
    """Repo-relative paths of the tracked and not-ignored files."""
    return sorted(Path(name) for name in git_files(root=root, untracked=True))


def entry_points(root, files):
    """The entry-point scripts among `files`."""
    found = []
    for path in files:
        parts = path.parts
        if path.suffix != ".py" or parts[0] != "tools" or len(parts) < 2 or not (root / path).is_file():
            continue
        if path.name.startswith("test_") or (len(parts) > 2 and parts[1] == "toolkit") or SKIPPED_PARTS & set(parts):
            continue
        if MAIN_GUARD.search((root / path).read_text(encoding="utf-8")):
            found.append(path)
    return found


def purpose(root, path):
    """The first line of the module docstring, or a placeholder."""
    doc = ast.get_docstring(ast.parse((root / path).read_text(encoding="utf-8"))) or ""
    line = doc.strip().split("\n")[0].strip() if doc.strip() else ""
    return (line or "(no docstring)").replace("|", "\\|")


WORD = re.compile(r"[\w/.-]+")


def words(text):
    """The names a file can use to refer to a script: every path-like word (trailing punctuation cut), and for
    a dotted word every leading run of its parts (`tools.a.run.main` also gives `tools.a.run`)."""
    found = set()
    for word in WORD.findall(text):
        word = word.rstrip(".-/")
        found.add(word)
        if "/" not in word and "." in word:
            parts = word.split(".")
            found.update(".".join(parts[:n]) for n in range(1, len(parts)))
    return found


def category(file):
    """`CI`, `just` or `tools` for a file that can call a script, else None."""
    name = file.as_posix()
    if name.startswith(".github/"):
        return "CI"
    if name == "Justfile":
        return "just"
    if name.startswith(HOOKS):
        return "hook"
    if name.startswith("tools/") and file.suffix in TEXT_SUFFIXES and not file.name.startswith("test_"):
        return "tools"
    return None


def callers(root, files, scripts):
    """Each script's sorted caller categories."""
    named = {}
    for file in files:
        kind = category(file)
        if kind is None or file.as_posix() == INDEX or not (root / file).is_file():
            continue
        named[file] = (kind, words((root / file).read_text(encoding="utf-8", errors="replace")))
    result = {}
    for script in scripts:
        path = script.as_posix()
        dotted = path[:-3].replace("/", ".")
        found = set()
        for file, (kind, names) in named.items():
            if file == script:
                continue
            # Another script of the same folder may name it by file name alone; elsewhere the path is needed.
            # A script that another one loads by name, without `.py`, is found by its stem when that has an
            # underscore: a plain word like `run` would match everything.
            by_stem = "_" in script.stem and script.stem in names
            if path in names or dotted in names or by_stem or (file.parent == script.parent and script.name in names):
                found.add(kind)
        if script.parent.name == "generators" or "OUTPUTS" in (root / script).read_text(encoding="utf-8"):
            if script.name != "check_generated.py":
                found.add("tools")  # tools/generators/check_generated.py discovers and runs it
        result[script] = sorted(found, key=("CI", "just", "hook", "tools").index)
    return result


def render(root):
    files = tracked_files(root)
    scripts = entry_points(root, files)
    who = callers(root, files, scripts)
    lines = [HEADER]
    def folder_of(script):
        return script.parts[1] if len(script.parts) > 2 else ""

    for folder in sorted({folder_of(script) for script in scripts}):
        mine = [script for script in scripts if folder_of(script) == folder]
        lines.append(f"## `{folder}/`\n" if folder else "## Top level\n")
        lines.append("| Script | What it does | Called by |")
        lines.append("| --- | --- | --- |")
        for script in mine:
            name = "/".join(script.parts[2:] if folder else script.parts[1:])
            called = ", ".join(who[script]) or "-"
            lines.append(f"| `{name}` | {purpose(root, script)} | {called} |")
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if tools/README.md differs instead of writing it")
    args = parser.parse_args()
    text = render(ROOT)
    target = ROOT / INDEX
    if args.check:
        if not target.is_file() or target.read_text(encoding="utf-8") != text:
            print(f"stale generated file: {INDEX}; run python3 tools/generators/generate_tools_index.py", file=sys.stderr)
            return 1
        return 0
    target.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
