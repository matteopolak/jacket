#!/usr/bin/env python3
"""Run required TLS interop in both directions, with raw and generated services.

Install requirements.txt into the python_grpc environment pinned in .github/pins.json. Example:
python tools/grpc/interop.py --jaic target/debug/jaic --peer-python target/grpc-peer/bin/python

This checks `Extensions/Grpc` against grpcio, an independent implementation. A built fixture is never a passed case.

## Interop matrix

`tools/grpc/interop.py` runs Jai and grpcio as TLS peers in both directions, with handwritten payloads and generated typed services (`tools/grpc/fixtures/`, schema `echo.proto`). Each direction runs unary, server-streaming, client-streaming and bidirectional methods, empty payloads, application errors, initial/repeated/binary metadata, incoming deadlines and cancellation followed by a successful sibling call.

Use the `python_grpc` interpreter from `.github/pins.json` (CI exports it as `GRPC_PEER_PYTHON`; the harness rejects another version). Packages are pinned in `tools/grpc/requirements.txt` (grpcio 1.78.0, grpcio-tools 1.78.0, protobuf 6.33.5; the bundled protoc must be 31.1); `grpc_tools.protoc` is the generator, so no system protoc is used. To change the interpreter pin, edit the manifest and run `python3 tools/ci/pins.py sync`.

```sh
export JAIC_NATIVE_LIBS="$(python3 tools/native_libs/http_native.py --print-default-out)"
python3 tools/native_libs/http_native.py --out "$JAIC_NATIVE_LIBS"
python3.14 -m venv target/grpc-peer
target/grpc-peer/bin/python -m pip install --only-binary=:all: -r tools/grpc/requirements.txt
python3 tools/grpc/interop.py --jaic target/debug/jaic --peer-python target/grpc-peer/bin/python --output target/grpc-interop
```
Options: `--jaic` (required), `--peer-python` (default: the running interpreter), `--output` (default `grpc-interop` in the cargo target directory) and `--timeout` (default 30 s).

The native profile builds the hash-pinned MbedTLS archive and C adapter that `Extensions/Tls` uses (needs a C compiler and network for the source cache). The harness needs loopback listeners, trusts the repository's test CA and verifies the server identity, and requires ALPN `h2`. `--timeout` bounds each peer operation and readiness wait; readiness uses a port file. A teardown timeout is a failure, and failed cases are not retried.

The output folder keeps compile and peer logs, exact invocations, the generated Python codecs and `result.json` (package versions, OS/architecture, source commit, compiler and schema hashes, completed directions; no machine paths or hostnames). A failed run writes only a failed outcome and the exception class; raw diagnostics stay in local logs. Privacy tests: `python3 tools/run_tests.py grpc`.

The `grpc-interop` job of `.github/workflows/ci.yml` runs when the `grpc` change filter of `tools/ci/ci_changes.py` matches. It runs on `linux-x64` and `windows-x64`, uploads `result.json` and, on failure, the native JSON/stderr logs and the peer and compiler logs. The Windows leg first runs `tools/grpc/windows_acceptance.py`.

The matrix covers what it executes. Scheduler, flow control, malformed input and cleanup need their focused module tests.

## Conformance fixtures

`tools/grpc/conformance/` holds programs for peers that are not grpcio. Fixtures use the synthetic test certificate and key of `stdlib/Extensions/Tls/tests/fixtures`, which must stay out of published binaries; independent clients must verify its CA. Use `JAIC_NATIVE_LIBS` for the native provider and an absolute `GRPC_PROTO_ROOT` for the pinned schema tree.

**HTTP/2 server.** `conformance/h2-server.jai` serves TLS with ALPN `h2` for h2spec (pinned in `tools/test-data.toml`; `tools/stdlib/h2spec_conformance.py` runs it) and drains request bodies through a fixed buffer. Arguments are a ready file (receives the port) and a stop file (creating it shuts the server down).

```sh
JAIC_STDLIB="$PWD/stdlib" jaic tools/grpc/conformance/h2-server.jai -exe target/h2-server
./target/h2-server target/h2.port target/h2.stop
```
**HPACK.** `conformance/hpack.jai` takes a JSON array of story files from [http2jp/hpack-test-case](https://github.com/http2jp/hpack-test-case) (MIT). Each story gets a fresh context. Output lines hold the story, case index, decoder outcome, advertised table limit and our encoded block. `hpack-decoder.go` decodes every emitted block with `golang.org/x/net/http2/hpack`, built inside the pinned grpc-go module with its unchanged `go.mod`; decoding our own output alone proves nothing.

```sh
JAIC_STDLIB="$PWD/stdlib" jaic tools/grpc/conformance/hpack.jai -exe target/hpack-corpus
./target/hpack-corpus target/hpack-stories.json > target/hpack-records.jsonl
```
**h2spec 2.6.0** targets RFC 7540; the transport targets RFC 9113. The two section 5.3.1 cases (a stream that depends on itself) fail because of that difference and are listed in `tools/stdlib/h2spec_expected_failures.txt`. `Http::h2-current-profile` checks the RFC 9113 behaviour separately: closed-stream DATA credit, HPACK sync after closed HEADERS, deprecated PRIORITY.

**TestService.** `conformance/test-service-peer.go` configures the official Go TestService implementation (built in the pinned grpc-go checkout) as a TLS server; its optional `observed-peer` argument enables only the peer-address extension. `test-service-common.jai` holds the schema import and shared helpers; `test-service-server.jai` takes `raw` or `typed`; the client is built twice with `TYPED :: false` and `TYPED :: true`. The client implements the canonical `rpc_soak` and `channel_soak` cases.

```sh
jaic tools/grpc/conformance/test-service-server.jai -add 'GRPC_PROTO_ROOT :: "/abs/grpc";' -exe target/test-service-server
./target/test-service-server raw target/server.port target/server.stop
jaic tools/grpc/conformance/test-service-client.jai -add 'GRPC_PROTO_ROOT :: "/abs/grpc"; TYPED :: false;' -exe target/test-service-raw-client
```
**Negative HTTP/2 peer.** The pinned gRPC negative peer (the `grpc-negative-peer` entry of `tools/test-data.toml`) predates Python 3 and current `h2`. `conformance/negative-peer.py` writes a patched copy (original and adapted SHA-256 and a unified diff are kept; the original tree is untouched). It also fixes a defect where a valid empty END_STREAM DATA frame parsed the retained request twice; `negative-peer-regression.py COPY` checks that fix and the incomplete-prefix lengths. It is a patched fixture, not an unchanged upstream run. A wrapper terminates test TLS and forwards the HTTP/2 bytes to the cleartext peer. `conformance/run-negative.py` verifies the upstream revision and runs the eight cases (`goaway`, `rst_after_header`, `rst_during_data`, `rst_after_data`, `ping`, `max_streams`, `data_frame_padding`, `no_df_padding_sanity_test`) in raw and typed mode, failing on any client, peer, setup or timeout failure; each case must record both client and peer exits.

```sh
python tools/grpc/conformance/run-negative.py --upstream target/grpc-upstream --python target/peer-venv/bin/python --raw-client target/test-service-raw-client --typed-client target/test-service-typed-client --scratch target/negative --output target/negative-results
```
Its result exports only the exception class for a harness error. The padded-DATA and one-stream concurrent-call cases have direct regressions in `Http/tests/h2-padding.jai` and `Http/tests/h2-channel-lifecycle.jai`.

**Windows gate.** `tools/grpc/windows_acceptance.py` runs the real Io/Tls module roots with exact prerequisite IDs, then the Http/Grpc roots, and accepts only complete reports in which every required ID passed. Missing, skipped, duplicate, list-only or unfinished results fail even if the runner exits zero. Each test run uses `jacket test --timeout 120`. Rename tests together with the required IDs in the script.

```sh
python tools/grpc/windows_acceptance.py --jacket target/debug/jacket.exe --output target/grpc-windows
```
## Unary latency comparison

`tools/grpc/conformance/compare-unary.py` times one unary RPC (271,828-byte request, 314,159-byte response, one reused TLS/HTTP/2 channel) with the same optimized Jai client against an optimized Jai server and the Go TestService server. Both include TLS, so it compares an application task, not server CPU time. The harness alternates provider order, keeps every timing and reports ranges (`--repetitions`, default 4; `--iterations`, default 1010; `--warmup`, default 10). Build the Jai client and server with `-O2` and the pinned Go peer, then run it on a quiet machine. The server fixture takes `GRPC_PROTO_ROOT`; the client also takes `TYPED :: false`.

```sh
python tools/grpc/conformance/compare-unary.py --client target/benchmark-client --jai-server target/benchmark-server --go-server target/test-service-peer --scratch target/grpc-comparison --output target/grpc-comparison-results
```
## Changing it

- Contract changes touch `tools/grpc/fixtures/echo.proto` and both the raw and generated fixtures; keep the Python codec generated by the pinned protoc.
- Add failure cases through the peer's public handler and client API, never by copying another implementation's internals.
- Keep suite data and expected results independent of our code, and pin revisions, corpus hashes and case IDs. Public reports must exclude machine paths and secrets.
- Go and Python peers are test dependencies only; applications need the Jai modules and the native TLS provider.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import time

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci.pins import load as load_pins
from toolkit.process import run as toolkit_run
from toolkit.repo import ROOT, cargo_target_dir
FIXTURES = ROOT / "tools/grpc/fixtures"
CERTS = ROOT / "stdlib/Extensions/Tls/tests/fixtures"


def run(command, log, env, timeout=90):
    """Capture exact commands and failures; no retry or skipped acceptance cases."""
    log.write("$ " + " ".join(map(str, command)) + "\n")
    log.flush()
    toolkit_run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=timeout, echo=False)


def await_port(process, path, timeout):
    """Wait for the fixture's explicit ready file, bounded by timeout."""
    deadline = time.monotonic() + timeout
    while not path.exists():
        if process.poll() is not None:
            raise RuntimeError(f"server exited before ready: {process.returncode}")
        if time.monotonic() >= deadline:
            raise TimeoutError("server did not publish its ready port")
        time.sleep(.02)
    return path.read_text(encoding="utf-8").strip()


def stop(process):
    """Bound process teardown; timeout is a failure rather than a hidden kill/retry."""
    process.terminate()
    try:
        process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        raise


def peer_metadata(peer, jaic):
    """Return reproducible peer identity without raw build, path or host context."""
    versions = subprocess.check_output([str(peer), "-c", "import sys,json,importlib.metadata as m; print(json.dumps({'python':sys.version,'grpcio':m.version('grpcio'),'grpcio-tools':m.version('grpcio-tools'),'protobuf':m.version('protobuf')}))"], text=True, encoding="utf-8")
    identity = json.loads(versions)
    metadata = {name: identity[name] for name in ("python", "grpcio", "grpcio-tools", "protobuf")}
    for name, version in {"grpcio": "1.78.0", "grpcio-tools": "1.78.0", "protobuf": "6.33.5"}.items():
        if metadata[name] != version:
            raise RuntimeError(f"peer {name} must be {version}, found {metadata[name]}")
    expected_python = load_pins()["python_grpc"]
    if metadata["python"].split()[0] != expected_python:
        raise RuntimeError(f"interop peer requires pinned Python {expected_python}")
    protoc = subprocess.check_output([str(peer), "-m", "grpc_tools.protoc", "--version"], text=True, encoding="utf-8").strip()
    if protoc != "libprotoc 31.1":
        raise RuntimeError(f"bundled protoc must be 31.1, found {protoc}")
    metadata["python"] = metadata["python"].split()[0]
    metadata["protoc"] = protoc
    metadata["source_head"] = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, encoding="utf-8").strip()
    metadata["working_tree_clean"] = not subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True, encoding="utf-8").strip()
    metadata.update(platform={"os": platform.system(), "architecture": platform.machine()}, compiler_sha256=hashlib.sha256(jaic.read_bytes()).hexdigest(),
                    schema_sha256=hashlib.sha256((FIXTURES / "echo.proto").read_bytes()).hexdigest(), transport="TLS, ALPN h2 required")
    return metadata


def matrix(args):
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    (output / "result.json").unlink(missing_ok=True)
    # Preserve a venv executable symlink: resolving it selects the base interpreter.
    peer = args.peer_python.absolute()
    jaic = args.jaic.resolve()
    env = dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib"))
    env["PYTHONPATH"] = str(output) + os.pathsep + env.get("PYTHONPATH", "")
    metadata = peer_metadata(peer, jaic)
    with (output / "setup.log").open("w", encoding="utf-8") as log:
        run([peer, "-m", "grpc_tools.protoc", "--version"], log, env)
        run([peer, "-m", "grpc_tools.protoc", f"--proto_path={FIXTURES}", f"--python_out={output}", FIXTURES / "echo.proto"], log, env)
    results = []
    for typed in (False, True):
        prefix = "typed-" if typed else ""
        options = ["--protobuf"] if typed else []
        suffix = ".exe" if sys.platform == "win32" else ""
        client = output / (prefix + "client" + suffix)
        server = output / (prefix + "server" + suffix)
        with (output / (prefix + "compile.log")).open("w", encoding="utf-8") as log:
            for name, executable in (("client", client), ("server", server)):
                run([jaic, FIXTURES / (prefix + name + ".jai"), "-exe", executable], log, env)
        for direction in ("jai-client", "jai-server"):
            port_file = output / (prefix + direction + ".port")
            port_file.unlink(missing_ok=True)
            server_command = ([peer, ROOT / "tools/grpc/peer.py", "server", *options, "--cert", CERTS / "server.pem", "--key", CERTS / "server.key", "--port-file", port_file]
                              if direction == "jai-client" else [server, port_file])
            with (output / (prefix + direction + "-server.log")).open("w", encoding="utf-8") as server_log:
                process = subprocess.Popen(list(map(str, server_command)), cwd=ROOT, env=env, stdout=server_log, stderr=subprocess.STDOUT)
                try:
                    address = await_port(process, port_file, args.timeout)
                    command = ([client, "https://127.0.0.1:" + address] if direction == "jai-client" else
                               [peer, ROOT / "tools/grpc/peer.py", "client", *options, "--ca", CERTS / "ca.pem", "--target", address])
                    with (output / (prefix + direction + ".log")).open("w", encoding="utf-8") as log:
                        run(command, log, env, args.timeout)
                    results.append({"generated": typed, "direction": direction, "modes": ["unary", "server-streaming", "client-streaming", "bidi"], "deadline_cancel": True, "unary_metadata_errors": True, "passed": True})
                    print(prefix + direction + ": all four modes passed", flush=True)
                finally:
                    stop(process)
    return {"environment": metadata, "results": results}


def run_report(args):
    """Retain raw diagnostics locally; publish only acceptance or a failure class."""
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    try:
        report = {**matrix(args), "passed": True}
    except Exception as error:
        (output / "result.json").write_text(json.dumps({"passed": False, "failure_kind": type(error).__name__}, indent=2) + "\n", encoding="utf-8")
        raise
    (output / "result.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jaic", required=True, type=Path)
    parser.add_argument("--peer-python", type=Path, default=Path(sys.executable))
    parser.add_argument("--output", type=Path, default=cargo_target_dir() / "grpc-interop")
    parser.add_argument("--timeout", type=float, default=30)
    run_report(parser.parse_args())


if __name__ == "__main__":
    main()
