"""Run the language-server start-up measurement on a project under the bench sandbox.

Example: python3 tools/lsp/index_sandbox.py --worker target/release/examples/lsp_index_worker \
    --stdlib stdlib --project corpus/upstream/focus-editor--focus --open corpus/upstream/focus-editor--focus/first.jai

It prints the worker's counts: compiles started, allocations and bytes requested, live and resident
bytes after indexing. With `--instructions` the worker runs under callgrind and the total of
instructions it executed is added (the container's `perf stat` has no hardware counters).
Valgrind does not map the vDSO that rustix finds through the kernel's auxv, so a worker can crash on
its first page-size call, depending on its memory layout. Build it with
`RUSTFLAGS="--cfg rustix_use_libc"` for `--instructions`, and the same way for both sides of a comparison.
Counts only, never seconds. The project is untrusted: there is no fallback to running it unconfined.
"""
from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.sandbox import Sandbox, environment
from toolkit.repo import library_reads


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--worker", type=Path, required=True)
    parser.add_argument("--stdlib", type=Path, required=True)
    parser.add_argument("--project", type=Path, required=True)
    parser.add_argument("--open", type=Path, help="the file the client opens (default: none)")
    parser.add_argument("--regions", choices=("on", "off"), default="on", help="JAILSP_REGIONS: per-compile memory (default on)")
    parser.add_argument("--instructions", action="store_true", help="also count instructions (callgrind)")
    parser.add_argument("--timeout", type=int, default=3000)
    args = parser.parse_args()
    worker, stdlib, project = (p.resolve(strict=True) for p in (args.worker, args.stdlib, args.project))
    opened = args.open.resolve(strict=True) if args.open else "-"
    if reason := Sandbox.available():
        raise SystemExit(f"the project is untrusted and needs the bench sandbox: {reason}")
    command = [str(worker), str(project), str(opened), str(stdlib)]
    if args.instructions:
        if not shutil.which("valgrind"):
            raise SystemExit("valgrind is not installed (sudo apt-get install -y valgrind)")
        command = ["valgrind", "--tool=callgrind", "--callgrind-out-file=/dev/null", *command]
    build = next((p.parent for p in worker.parents if p.name in {"debug", "release"}), worker.parent)
    with tempfile.TemporaryDirectory(prefix="lsp-index-sandbox-") as temporary:
        scratch = Path(temporary).resolve()
        reads = [build, *library_reads(stdlib), project, Path(sys.base_prefix), *(p / "jacket.toml" for p in project.parents if (p / "jacket.toml").is_file())]
        box = Sandbox(reads=list(dict.fromkeys(reads)), writes=[scratch])
        try:
            result = subprocess.run(box.wrap(command), cwd=scratch, env={**environment(scratch), "JAILSP_REGIONS": args.regions}, capture_output=True,
                                    text=True, timeout=args.timeout, encoding="utf-8")
        finally:
            box.close()
    sys.stdout.write(result.stdout)
    if args.instructions and (m := re.search(r"Collected : (\d+)", result.stderr)):
        print(f"instructions {m.group(1)}")
    elif result.returncode != 0:
        sys.stderr.write(result.stderr)
    return result.returncode


if __name__ == "__main__":
    raise SystemExit(main())
