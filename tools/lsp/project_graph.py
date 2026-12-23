#!/usr/bin/env python3
"""Audit the compiler's actual project inclusion graph in reproducible file-open orders.

python3 tools/lsp/project_graph.py --project ~/repos/focus --entry first.jai --out /tmp/focus-graph
python3 tools/lsp/project_graph.py --upstream --out /tmp/corpus-graphs

`tools/lsp/project_graph.py` audits all repository files actually included by a program, including metaprogram-created workspaces. It opens those files in canonical and seeded shuffled orders, querying language features both immediately after each open and after all files are open.

```sh
cargo build --release -p jaic-cli -p jai-language-server --bin jaic --example ide_coverage
python3 tools/lsp/project_graph.py \\
  --project "$HOME/repos/focus" --entry first.jai \\
  --jaic target/release/jaic --out /tmp/focus-graph
python3 tools/lsp/project_graph.py --upstream \\
  --jaic target/release/jaic --out /tmp/corpus-graphs
```
The nightly LSP comparison workflow runs it over the fixtures in `tools/lsp/fixtures/graph/`: `two-entry` (a `jacket.toml` with two entries, `first.jai` and `second.jai`, sharing one loaded file; audit each with `--entry`) and `metaprogram` (an entry that starts a second compilation in a workspace of its own and loads a helper file).

## What the audit does

`jaic -deps` discovers the actual loaded source files while executing the entry in the repository sandbox. On a CI runner without a sandbox it runs unconfined, as the LSP comparison does; elsewhere a missing sandbox is an error. The audit includes every dependency inside the project root and lists dependencies outside it separately. A failed dependency check or empty graph fails that case; it is not treated as a successful LSP check.

The existing `ide_coverage` example receives the graph as explicit inputs, preserving stable input IDs while changing the open order. Source bytes are decoded with replacement for invalid UTF-8, matching the compiler and editor document text. Its ordinary audit requests hover and definitions at every identifier and checks semantic coverage and compilation health. Compiler-recorded built-in types and members are distinguished from source declarations; missing navigation to a real declaration still fails. A call to a procedure must also go where a plain scope lookup of its name goes (`wrong_definition` otherwise); other names are not cross-checked. Order observations compare diagnostics, inlay hints, symbols, hover, definitions and member completion; up to 64 identifier positions per file are sampled for response comparisons. Zero is the canonical seed; the default shuffled seeds are `1` and `8675309`.

All children run without network access and with writes restricted to scratch. Reports are copied out by the driver. Each case writes `graph.json`, per-order output and progress records, and `summary.json`. Top-level `summary.json` retains every case, including discovery failures, incomplete runs and order-dependent responses. Progress snapshots contain response fingerprints and compile counts, not source payloads. `--details` additionally retains full local feature responses for diagnosing differences. Source diagnostics remain in the explicit stderr artifacts.

## Where the code lives

Discovery and cross-order comparisons live in `tools/lsp/project_graph.py`. The `--order-seed` handling in `crates/jai-language-server/examples/ide_coverage/runner.rs` shuffles stable inputs; `crates/jai-language-server/examples/ide_coverage/order.rs` captures observations. Keep missing observations and failed processes as failures. Do not filter files based on whether their LSP check succeeds.

## Options

`--seeds 0,1,8675309` chooses reproducible orders; `--check-timeout` bounds dependency discovery (default 60 seconds); `--timeout` bounds each full order (default 600 seconds). `--audit` selects the `ide_coverage` binary. Project roots and entry context are discovered by the language server from the real workspace and `jacket.toml`; the driver does not silently replace that configuration.

## Requirements

The `tools/bench` sandbox (`sandbox-exec`, `bwrap` or an AppContainer), Python, `jaic` and `jai-language-server`'s `ide_coverage` example. `--upstream` uses the reviewed entrypoint selection from the LSP comparison.
"""

from __future__ import annotations
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from corpus import upstream_sandbox
from toolkit.repo import ROOT, cargo_binary


def confinement(reads, writes, policy=upstream_sandbox.policy):
    """The sandbox the compiler runs in, or None where the policy lets it run unconfined: a CI
    runner without one. Where the policy refuses (`Unsandboxed`) so does the audit."""
    if not policy(False):
        return None
    return upstream_sandbox.make_sandbox(reads, writes)


def audit_command(audit, inputs, seed, progress, project):
    """The `ide_coverage` run over `project` in one order.

    The stdlib is named because the example's default path goes through its own crate folder, which the
    sandbox does not expose.
    """
    return [
        audit,
        "--json",
        "--strict",
        "--redacted",
        "--stdlib",
        ROOT / "stdlib",
        "--inputs",
        inputs,
        "--order-seed",
        str(seed),
        "--progress",
        progress,
        "--case-id",
        "project-graph",
        project,
    ]


def run_case(args, project, entry, destination):
    """Discover files by executing the entry's dependency check inside the corpus sandbox.

    The graph includes actual conditional loads, imports and metaprogram workspaces; it is not
    inferred by matching load strings. Files outside this repository are counted separately.
    """
    destination.mkdir(parents=True, exist_ok=True)
    scratch = Path(tempfile.mkdtemp(prefix="lsp-project-graph-"))
    reads = upstream_sandbox.jaic_reads(str(args.jaic), ROOT / "stdlib", project)
    reads += [args.audit.parent.parent, project]
    sandbox = confinement(reads, [scratch])

    def command(argv, timeout):
        confined, env = upstream_sandbox.confine(
            sandbox,
            scratch,
            list(map(str, argv)),
            dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib")),
        )
        try:
            result = subprocess.run(
                confined,
                cwd=project,
                env=env,
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                timeout=timeout,
                stdin=subprocess.DEVNULL, encoding="utf-8",
            )
            return result.returncode, result.stdout, result.stderr
        except subprocess.TimeoutExpired:
            return None, "", "timeout"

    try:
        code, out, err = command([args.jaic, entry, "-deps"], args.check_timeout)
        (destination / "dependencies.stderr").write_text(err, encoding="utf-8")
        (destination / "dependencies.stdout").write_text(out, encoding="utf-8")
        files, external = set(), set()
        for line in out.splitlines():
            path = Path(line.strip())
            if not path.is_absolute():
                path = entry.parent / path
            if path.suffix != ".jai" or not path.is_file():
                continue
            path = path.resolve()
            if path.is_relative_to(project):
                files.add(path.relative_to(project).as_posix())
            else:
                external.add(str(path))
        graph = {
            "project": str(project),
            "entry": str(entry),
            "dependency_status": code,
            "files": sorted(files),
            "external_files": sorted(external),
        }
        (destination / "graph.json").write_text(json.dumps(graph, indent=2), encoding="utf-8")
        if code != 0 or not files:
            return {
                "project": str(project),
                "entry": str(entry),
                "status": "graph-failed",
                "dependency_status": code,
                "files": len(files),
            }
        inputs = scratch / "inputs.json"
        inputs.write_text(json.dumps(sorted(files)), encoding="utf-8")
        result = {
            "project": str(project),
            "entry": str(entry),
            "files": len(files),
            "status": "checked",
            "orders": [],
            "order_differences": [],
        }
        baseline = None
        for seed in args.seeds:
            progress = scratch / f"order-{seed}.jsonl"
            argv = audit_command(args.audit, inputs, seed, progress, project)
            details = scratch / f"order-{seed}-details.jsonl"
            if args.details:
                argv += ["--observation-details", details]
            started = time.monotonic()
            code, out, err = command(argv, args.timeout)
            (destination / f"order-{seed}.stdout").write_text(out, encoding="utf-8")
            (destination / f"order-{seed}.stderr").write_text(err, encoding="utf-8")
            if details.exists():
                shutil.copyfile(details, destination / details.name)
            if progress.exists():
                shutil.copyfile(progress, destination / f"order-{seed}.jsonl")
            records = (
                [json.loads(line) for line in progress.read_text(encoding="utf-8").splitlines()]
                if progress.exists()
                else []
            )
            early = {
                r["input_id"]: r
                for r in records
                if r["kind"] == "observations" and r["phase"] == "opened"
            }
            final = {
                r["input_id"]: r
                for r in records
                if r["kind"] == "observations" and r["phase"] == "final"
            }
            fields = (
                "diagnostics",
                "inlay_hints",
                "symbols",
                "references",
                "completions",
                "semantic",
            )
            if baseline is None:
                baseline = final
            for phase, observed in [("opened", early), ("final", final)]:
                for identifier, wanted in baseline.items():
                    got = observed.get(identifier)
                    changed = (
                        list(fields)
                        if got is None
                        else [field for field in fields if got[field] != wanted[field]]
                    )
                    if changed:
                        result["order_differences"].append(
                            {
                                "seed": seed,
                                "phase": phase,
                                "input_id": identifier,
                                "changed": changed,
                            }
                        )
            summary = {
                "seed": seed,
                "exit": code,
                "seconds": round(time.monotonic() - started, 2),
                "opened": len(early),
                "audited": sum(r["kind"] == "file" for r in records),
                "final": len(final),
            }
            try:
                report = json.loads(out)
                summary["coverage"] = report.get("counts")
            except (ValueError, TypeError):
                pass
            result["orders"].append(summary)
            print(json.dumps({"entry": str(entry), **summary}), flush=True)
            (destination / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        if (
            any(
                order["exit"] != 0 or order["final"] != len(files)
                for order in result["orders"]
            )
            or result["order_differences"]
        ):
            result["status"] = "failed"
        return result
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def find_jaic(named, which=shutil.which):
    """`named` when given, else the `jaic` on PATH; exits with how to name one when there is neither.

    For example `find_jaic(None)` is `/usr/local/bin/jaic` when that is on PATH."""
    if named is not None:
        return named
    found = which("jaic")
    if not found:
        raise SystemExit("project_graph: no jaic on PATH; pass --jaic with the jaic built from this checkout")
    return Path(found)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--project", type=Path)
    selection.add_argument("--upstream", action="store_true")
    parser.add_argument("--entry", type=Path)
    parser.add_argument(
        "--details",
        action="store_true",
        help="retain full local feature responses to diagnose differences",
    )
    parser.add_argument("--check-timeout", type=int, default=60)
    parser.add_argument(
        "--jaic", type=Path, help="the jaic to audit with (default: the one on PATH)"
    )
    parser.add_argument(
        "--audit",
        type=Path,
        default=cargo_binary("examples/ide_coverage", "release"),
    )
    parser.add_argument(
        "--seeds",
        type=lambda s: [int(n) for n in s.split(",")],
        default=[0, 1, 8675309],
    )
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.timeout <= 0 or args.check_timeout <= 0:
        parser.error("timeouts must be positive")
    if args.upstream and args.entry:
        parser.error("--entry requires --project")
    args.jaic, args.audit = find_jaic(args.jaic).resolve(), args.audit.resolve()
    if not args.audit.is_file():
        parser.error(
            "build ide_coverage first: cargo build --release -p jai-language-server --example ide_coverage"
        )
    if not args.seeds or args.seeds[0] != 0 or len(set(args.seeds)) != len(args.seeds):
        parser.error("seeds must be unique and start with 0 (canonical baseline)")
    cases = []
    if args.upstream:
        spec = importlib.util.spec_from_file_location(
            "lsp_compare", ROOT / "tools/lsp/compare.py"
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        upstream = ROOT / "corpus/upstream"
        for entry in module.files_of("upstream", Path("/unused"), 0):
            relative = entry.relative_to(upstream)
            cases.append(((upstream / relative.parts[0]).resolve(), entry.resolve()))
    elif args.project and args.entry:
        project = args.project.expanduser().resolve()
        entry = (project / args.entry).resolve()
        cases = [(project, entry)]
    else:
        parser.error("choose --upstream or --project DIR --entry FILE")
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    results = []
    for index, (project, entry) in enumerate(cases):
        result = run_case(args, project, entry, args.out / f"case-{index:04}")
        results.append(result)
        (args.out / "summary.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
        print(json.dumps(result), flush=True)
    return int(any(r["status"] != "checked" for r in results))


if __name__ == "__main__":
    raise SystemExit(main())
