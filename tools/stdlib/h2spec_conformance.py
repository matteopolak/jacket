#!/usr/bin/env python3
"""Run h2spec, the HTTP/2 conformance tool, against the HTTP/2 server of `Extensions/Http` (docs/extensions/http2.md).

    python3 tools/stdlib/h2spec_conformance.py
    python3 tools/stdlib/h2spec_conformance.py --jaic path/to/jaic --update   # rewrite the expected failures

h2spec is the release binary tools/test-data.toml pins (SHA-256 checked). It runs in the `bench.sandbox` sandbox together with the
server under test (`tools/stdlib/h2spec/server.jai`, built here with the compiler under test): no network beyond
their own loopback, no home directory, no repository. The strict mode is on, so the SHOULD rules are tested too.

The failing cases are compared with `h2spec_expected_failures.txt`, one `package case` line each under a reason
comment. A failure not listed there, and a listed case that now passes, both fail the run.

Exit status: 0 when the run matches the list, 1 otherwise.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tarfile
import xml.etree.ElementTree as ET
from pathlib import Path


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from native_libs.http_native import ensure_native_libraries
from repo_output import shared_output_dir
from toolkit.cli import add_jaic_argument
from toolkit.test_data import archive as test_archive
from toolkit.test_data import source
from toolkit.repo import stdlib_env
from toolkit.sandboxed import run_sandboxed

HERE = Path(__file__).resolve().parent
SERVER = HERE / "h2spec" / "server.jai"
EXPECTED = HERE / "h2spec_expected_failures.txt"

H2SPEC = source("h2spec").get("version")
PORT = 18443

# Starts the server, waits for its port, runs h2spec, stops the server; h2spec's status is the result.
SCRIPT = f"""
"$1" 127.0.0.1:{PORT} &
server=$!
for _ in $(seq 100); do (exec 3<>/dev/tcp/127.0.0.1/{PORT}) 2>/dev/null && break; sleep 0.1; done
"$2" -t -k -h 127.0.0.1 -p {PORT} --strict --timeout 3 --junit-report "$3" > "$4" 2>&1
status=$?
kill $server 2>/dev/null
exit $status
"""


def fetch_h2spec(work: Path) -> Path:
    """The verified `h2spec` binary, unpacked next to the other work files."""
    if sys.platform != "linux":
        raise SystemExit("the h2spec run is Linux only")
    binary = work / "h2spec"
    if not binary.exists():
        archive = test_archive("h2spec")
        with tarfile.open(archive) as tar:
            tar.extract(tar.getmember("h2spec"), work, filter="data")
        binary.chmod(0o755)
    return binary


def build_server(jaic: Path, out: Path) -> Path:
    """Build the server with the compiler under test; the TLS libraries come from `ensure_native_libraries`."""
    out.parent.mkdir(parents=True, exist_ok=True)
    env = stdlib_env(JAIC_NATIVE_LIBS=str(ensure_native_libraries()))
    subprocess.run([str(jaic), "-O1", str(SERVER), "-exe", str(out)], check=True, env=env)
    return out


def results(report: Path) -> tuple[list[str], list[str], int]:
    """The failed case names, the passed ones and the skipped count, from h2spec's JUnit report."""
    failed, passed, skipped = [], [], 0
    for case in ET.parse(report).getroot().iter("testcase"):
        name = f"{case.get('package', '')} {case.get('classname', '')}".strip()
        if case.find("failure") is not None or case.find("error") is not None:
            failed.append(name)
        elif case.find("skipped") is not None:
            skipped += 1
        else:
            passed.append(name)
    return failed, passed, skipped


def expected_failures() -> set[str]:
    """The listed cases: every line of the expected file that is not a comment or blank."""
    lines = [line.strip() for line in EXPECTED.read_text(encoding="utf-8").splitlines()] if EXPECTED.exists() else []
    return {line for line in lines if line and not line.startswith("#")}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    add_jaic_argument(parser)
    parser.add_argument("--work", type=Path, default=shared_output_dir("upstream-suites", "h2spec"))
    parser.add_argument("--update", action="store_true", help="write the failing cases to the expected list")
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)

    h2spec = fetch_h2spec(args.work)
    server = build_server(args.jaic, args.work / "server" / "h2_server")
    native = [Path(p) for p in stdlib_env(JAIC_NATIVE_LIBS=str(ensure_native_libraries()))["JAIC_NATIVE_LIBS"].split(":") if p]
    report, log = args.work / "out" / "report.xml", args.work / "out" / "h2spec.log"
    report.parent.mkdir(exist_ok=True)
    report.unlink(missing_ok=True)

    run_sandboxed(
        ["bash", "-c", SCRIPT, "h2spec", str(server), str(h2spec), str(report), str(log)],
        reads=[server.parent, h2spec.parent, *native], writes=[report.parent], scratch=args.work / "scratch",
        check=False, timeout=900)
    print(log.read_text(encoding="utf-8") if log.exists() else "h2spec wrote no log")
    if not report.exists():
        print("h2spec wrote no report", file=sys.stderr)
        return 1

    failed, passed, skipped = results(report)
    print(f"h2spec {H2SPEC}: {len(passed)} passed, {len(failed)} failed, {skipped} skipped")
    if args.update:
        header = [line for line in EXPECTED.read_text(encoding="utf-8").splitlines() if line.startswith("#")] if EXPECTED.exists() else []
        EXPECTED.write_text("\n".join([*header, *sorted(failed)]) + "\n", encoding="utf-8")
        return 0
    listed = expected_failures()
    new = sorted(set(failed) - listed)
    fixed = sorted(listed - set(failed))
    for name in new:
        print(f"unexpected failure: {name}")
    for name in fixed:
        print(f"listed but passing (remove it from {EXPECTED.name}): {name}")
    return 1 if new or fixed else 0


if __name__ == "__main__":
    sys.exit(main())
