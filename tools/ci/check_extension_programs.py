#!/usr/bin/env python3
"""Compile the programs on the extension pages and compare what they print with what the pages say.

A `jai` block in `docs/extensions/*.md` is a whole program: it is built and run, and when a `text` block follows it,
standard output must equal that block. `jai no_run` is type-checked only (it serves, or needs something a test
machine lacks) and `jai fragment` is not a program. `jai,skip_on(wasm)`, which keeps a block out of `jacket doc`'s
browser run, changes nothing here. Any other fence word is an error, so no block goes unchecked
by a typo.

    cargo build -p jaic-cli && python3 tools/ci/check_extension_programs.py [PAGE.md ...]
"""

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.host import host_os
from toolkit.repo import ROOT, cargo_binary, stdlib_env

FENCE = re.compile(r"^```jai([^\n]*)\n(.*?)^```\n(?:\n```text\n(.*?)^```)?", re.M | re.S)
# Pages of modules that build for one system only: on another system their programs are type-checked for it.
PAGE_OS = {"android-app.md": "android", "io-uring.md": "linux", "ios-app.md": "ios"}
# Pages whose programs need a WebGPU adapter to run; without one (`JACKET_GPU` unset) they are type-checked.
GPU_PAGES = {"webgpu.md"}
TIMEOUT = 600  # seconds for one build or run


def blocks(text):
    """(line, fence words, program, expected output or None) of every `jai` block."""
    for match in FENCE.finditer(text):
        yield text.count("\n", 0, match.start()) + 1, match.group(1).strip(), match.group(2), match.group(3)


def check_block(jaic, name, line, words, program, expected, gpu):
    """An error message for one block, or None."""
    if words == "fragment":
        return None
    where = f"docs/extensions/{name}:{line}"
    if words == ",skip_on(wasm)":  # the programs here are native
        words = ""
    if words not in ("", "no_run"):
        return f"{where}: unknown fence `jai {words}` (use `jai`, `jai no_run`, `jai fragment` or `jai,skip_on(wasm)`)"
    target = PAGE_OS.get(name)
    if target == host_os():
        target = None
    run = words == "" and target is None and (gpu or name not in GPU_PAGES)
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, "page.jai").write_text(program, encoding="utf-8")
        flags = [] if run else ["-check", *(["-os", target] if target else [])]
        commands = [[str(jaic), *flags, "page.jai"]]
        if run:
            commands.append([str(Path(folder, "page.exe" if os.name == "nt" else "page"))])
        for command in commands:
            try:
                # A program that reads its input finds the end of it, whatever this check was started from.
                result = subprocess.run(command, cwd=folder, env=stdlib_env(), stdin=subprocess.DEVNULL,
                                        capture_output=True, text=True,
                                        encoding="utf-8", errors="replace", timeout=TIMEOUT)
            except subprocess.TimeoutExpired:
                return f"{where}: did not finish in {TIMEOUT} s"
            if result.returncode != 0:
                return f"{where}: exit status {result.returncode}\n{result.stdout[-2000:]}{result.stderr[-3000:]}"
    if run and expected is not None and result.stdout != expected:
        return f"{where}: printed\n{result.stdout}instead of\n{expected}"
    return None


def problems(pages, jaic, gpu=False, jobs=None):
    work = [(page.name, *block) for page in pages for block in blocks(page.read_text(encoding="utf-8"))]
    with ThreadPoolExecutor(jobs or max(1, (os.cpu_count() or 2) // 2)) as pool:
        results = pool.map(lambda block: check_block(jaic, *block, gpu), work)
        return [error for error in results if error]


def main():
    jaic = cargo_binary("jaic")
    if not jaic.is_file():
        print(f"{jaic} is missing: cargo build -p jaic-cli", file=sys.stderr)
        return 1
    pages = [Path(a).resolve() for a in sys.argv[1:]] or sorted((ROOT / "docs/extensions").glob("*.md"))
    errors = problems(pages, jaic, gpu=bool(os.environ.get("JACKET_GPU")))
    for error in errors:
        print(error, file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
