#!/usr/bin/env python3
"""Run the Autobahn WebSocket testsuite against `Extensions/WebSocket`, as server and as client (docs/extensions/websocket.md).

    python3 tools/conformance/websocket/autobahn.py                  # both directions
    python3 tools/conformance/websocket/autobahn.py --mode server    # fuzzingclient against our echo server
    python3 tools/conformance/websocket/autobahn.py --update         # rewrite expected-results.json

The testsuite is the pinned `crossbario/autobahn-testsuite` image. It is fetched from the registry without Docker:
the manifest and every layer are checked against their SHA-256, then unpacked into a folder. `wstest` runs from
that folder in the `bench.sandbox` sandbox, with the folder's own PyPy and libraries, together with the program
under test (`autobahn/server.jai` or `autobahn/client.jai`, built here with the compiler under test), so nothing
leaves the sandbox's loopback: no network, no home directory, no repository.

Every case is run. A case counts as passed when Autobahn reports OK, NON-STRICT or INFORMATIONAL for it and for
the closing handshake. `expected-results.json` lists every case whose result is not plain OK, with the reason for
each failure; a result that differs from it, in either direction, fails the run.

Exit status: 0 when the results match the file, 1 otherwise.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.parse
from pathlib import Path


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from native_libs.http_native import ensure_native_libraries
from repo_output import shared_output_dir
from toolkit.cli import add_jaic_argument
from toolkit.download import fetch, fetch_to
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.repo import stdlib_env
from toolkit.sandboxed import run_sandboxed
from toolkit.test_data import source

HERE = Path(__file__).resolve().parent
EXPECTED = HERE / "expected-results.json"

# The image is pinned in tools/test-data.toml: its manifest URL and the manifest's SHA-256.
IMAGE = source("autobahn-testsuite")
REPOSITORY = "crossbario/autobahn-testsuite"
VERSION = IMAGE.get("version")
MANIFEST = "sha256:" + IMAGE.sha256
REGISTRY = "https://registry-1.docker.io/v2"
MANIFEST_TYPE = "application/vnd.docker.distribution.manifest.v2+json"

PASSING = {"OK", "NON-STRICT", "INFORMATIONAL"}
SERVER_PORT = 9001
CLIENT_PORT = 9002

# Starts the program under test, waits for its port, runs wstest, stops the program; wstest's status is the result.
# $1 loader, $2 library path, $3 pypy, $4 wstest, $5 spec, $6 program, $7 port, $8 mode; the program's arguments follow.
SCRIPT = """
loader=$1 libs=$2 pypy=$3 wstest=$4 spec=$5 program=$6 port=$7 mode=$8
shift 8
wait_for() { for _ in $(seq 200); do (exec 3<>/dev/tcp/127.0.0.1/$1) 2>/dev/null && return 0; sleep 0.1; done; return 1; }
export PYTHONDONTWRITEBYTECODE=1
wstest() { exec "$loader" --library-path "$libs" "$pypy" "$wstest" "$@"; }
if [ "$mode" = server ]; then
  "$program" "$@" &
  pid=$!
  wait_for "$port" || { echo "the server did not start" >&2; exit 2; }
  (wstest -m fuzzingclient -s "$spec")
  status=$?
else
  wstest -m fuzzingserver -s "$spec" &
  pid=$!
  wait_for "$port" || { echo "wstest did not start" >&2; exit 2; }
  "$program" "$@"
  status=$?
  sleep 1
fi
kill $pid 2>/dev/null
exit $status
"""


def bearer(token: str, accept: str | None = None) -> dict[str, str]:
    """The headers of an authenticated registry request."""
    return {"Authorization": f"Bearer {token}", **({"Accept": accept} if accept else {})}


def pull_token() -> str:
    query = urllib.parse.urlencode({"service": "registry.docker.io", "scope": f"repository:{REPOSITORY}:pull"})
    return json.loads(fetch(f"https://auth.docker.io/token?{query}"))["token"]


def unpack_layer(layer: Path, root: Path) -> None:
    """Apply one image layer to `root`: files, folders and links only (no devices or setuid bits), and the
    layer's deletion markers (`.wh.name`, `.wh..wh..opq`)."""
    with tarfile.open(layer) as tar:
        for member in tar:
            parent, name = os.path.split(member.name.lstrip("/"))
            target = root / parent / name
            if name == ".wh..wh..opq":
                folder = root / parent
                if folder.is_dir():
                    for child in folder.iterdir():
                        shutil.rmtree(child) if child.is_dir() and not child.is_symlink() else child.unlink()
                continue
            if name.startswith(".wh."):
                gone = root / parent / name[len(".wh."):]
                if gone.is_dir() and not gone.is_symlink():
                    shutil.rmtree(gone)
                else:
                    gone.unlink(missing_ok=True)
                continue
            if not (member.isreg() or member.isdir() or member.issym() or member.islnk()):
                continue
            if os.path.lexists(target) and not (member.isdir() and target.is_dir() and not target.is_symlink()):
                if target.is_dir() and not target.is_symlink():
                    shutil.rmtree(target)
                else:
                    target.unlink()
            tar.extract(member, root, filter="tar")
            if not member.issym():
                target.chmod(target.stat().st_mode | 0o700)


def fetch_image(cache: Path) -> Path:
    """The unpacked image, downloaded and checked first when it is not there: manifest digest, then each layer's."""
    root = cache / f"autobahn-testsuite-{VERSION}"
    if (root / ".complete").exists():
        return root
    token = pull_token()
    manifest = fetch(f"{REGISTRY}/{REPOSITORY}/manifests/{MANIFEST}", headers=bearer(token, MANIFEST_TYPE))
    if "sha256:" + sha256_bytes(manifest) != MANIFEST:
        raise SystemExit(f"the {REPOSITORY} manifest does not match the pinned {MANIFEST}")
    layers = [layer["digest"] for layer in json.loads(manifest)["layers"]]
    blobs = cache / "blobs"
    blobs.mkdir(parents=True, exist_ok=True)
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    for digest in layers:
        blob = blobs / digest.split(":", 1)[1]
        if not blob.exists() or "sha256:" + sha256_file(blob) != digest:
            fetch_to(f"{REGISTRY}/{REPOSITORY}/blobs/{digest}", blob, timeout=600, headers=bearer(token))
            if "sha256:" + sha256_file(blob) != digest:
                blob.unlink()
                raise SystemExit(f"layer {digest} of {REPOSITORY} does not match its digest")
        unpack_layer(blob, root)
    (root / ".complete").write_text(MANIFEST + "\n", newline="\n", encoding="utf-8")
    return root


def loader_arguments(root: Path) -> tuple[Path, str]:
    """The image's own dynamic loader and library search path: its PyPy needs its libc, not the host's."""
    loader = next((root / "lib" / "x86_64-linux-gnu").glob("ld-*.so"))
    libs = [root / "lib" / "x86_64-linux-gnu", root / "usr" / "lib" / "x86_64-linux-gnu", root / "opt" / "pypy" / "bin"]
    return loader, ":".join(str(path) for path in libs)


def build(jaic: Path, source: Path, out: Path, native: Path) -> Path:
    """Build a program with the compiler under test."""
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([str(jaic), "-O1", str(source), "-exe", str(out)], check=True, env=stdlib_env(JAIC_NATIVE_LIBS=str(native)))
    return out


def run_mode(mode: str, image: Path, program: Path, work: Path, native: Path) -> dict[str, dict[str, str]]:
    """One direction: `server` is our echo server tested by Autobahn's client, `client` is our client against
    Autobahn's server. Returns Autobahn's per-case results, `{case: {"behavior": .., "close": ..}}`."""
    out = work / f"reports-{mode}"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    port = SERVER_PORT if mode == "server" else CLIENT_PORT
    if mode == "server":
        spec = {"outdir": str(out), "servers": [{"agent": "jacket", "url": f"ws://127.0.0.1:{port}"}], "cases": ["*"],
                "exclude-cases": [], "exclude-agent-cases": {}}
        arguments = [f"127.0.0.1:{port}"]
    else:
        spec = {"url": f"ws://127.0.0.1:{port}", "outdir": str(out), "cases": ["*"], "exclude-cases": [],
                "exclude-agent-cases": {}}
        arguments = [f"127.0.0.1:{port}", "jacket"]
    spec_path = work / f"spec-{mode}.json"
    spec_path.write_text(json.dumps(spec, indent=1), newline="\n", encoding="utf-8")
    loader, libs = loader_arguments(image)
    log = work / f"autobahn-{mode}.log"
    done = run_sandboxed(
        ["bash", "-c", SCRIPT, "autobahn", str(loader), libs, str(image / "opt/pypy/bin/pypy"),
         str(image / "opt/pypy/bin/wstest"), str(spec_path), str(program), str(port), mode, *arguments],
        reads=[image, program.parent, spec_path.parent, *([native] if native.is_dir() else [])], writes=[out],
        scratch=work / "scratch", check=False, capture=True, timeout=3 * 3600)
    log.write_text(done.stdout + done.stderr, newline="\n", encoding="utf-8")
    index = out / "index.json"
    if done.returncode != 0 or not index.exists():
        sys.stderr.write((done.stdout + done.stderr)[-4000:])
        raise SystemExit(f"autobahn {mode} run failed with status {done.returncode}")
    results = json.loads(index.read_text(encoding="utf-8"))["jacket"]
    return {case: {"behavior": r["behavior"], "close": r["behaviorClose"]} for case, r in results.items()}


def not_ok(results: dict[str, dict[str, str]]) -> dict[str, dict[str, str]]:
    """The cases whose result is anything but plain OK."""
    return {case: r for case, r in sorted(results.items(), key=lambda item: sort_key(item[0]))
            if not (r["behavior"] == "OK" and r["close"] == "OK")}


def sort_key(case: str) -> list[int]:
    return [int(part) for part in case.split(".") if part.isdigit()]


def summary(results: dict[str, dict[str, str]]) -> tuple[int, int]:
    passed = sum(1 for r in results.values() if r["behavior"] in PASSING and r["close"] in PASSING)
    return passed, len(results) - passed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    add_jaic_argument(parser)
    parser.add_argument("--mode", choices=["server", "client", "both"], default="both")
    parser.add_argument("--work", type=Path, default=shared_output_dir("upstream-suites", "autobahn"))
    parser.add_argument("--update", action="store_true", help="write the current results to expected-results.json")
    args = parser.parse_args()
    if sys.platform != "linux":
        raise SystemExit("the Autobahn run is Linux only")
    args.work.mkdir(parents=True, exist_ok=True)

    image = fetch_image(args.work / "image")
    native = ensure_native_libraries()
    modes = ["server", "client"] if args.mode == "both" else [args.mode]
    expected = json.loads(EXPECTED.read_text(encoding="utf-8")) if EXPECTED.exists() else {}
    updated = dict(expected)
    status = 0
    for mode in modes:
        source = HERE / "autobahn" / f"{mode}.jai"
        program = build(args.jaic, source, args.work / "bin" / f"ws_{mode}", native)
        results = run_mode(mode, image, program, args.work, native)
        passed, failed = summary(results)
        print(f"autobahn {VERSION} ({mode}): {len(results)} cases, {passed} passed, {failed} failed")
        actual = not_ok(results)
        listed = expected.get(mode, {})
        reasons = {case: entry.get("reason", "") for case, entry in listed.items()}
        updated[mode] = {case: {**r, **({"reason": reasons[case]} if reasons.get(case) else {})} for case, r in actual.items()}
        for case in sorted(set(actual) | set(listed), key=sort_key):
            now = actual.get(case, {"behavior": "OK", "close": "OK"})
            before = {key: listed[case][key] for key in ("behavior", "close")} if case in listed else {"behavior": "OK", "close": "OK"}
            if now != before:
                print(f"  {mode} case {case}: expected {before}, got {now}")
                status = 1
    if args.update:
        EXPECTED.write_text(json.dumps(updated, indent=1, sort_keys=False) + "\n", newline="\n", encoding="utf-8")
        return 0
    return status


if __name__ == "__main__":
    sys.exit(main())
