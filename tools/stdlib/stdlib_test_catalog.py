"""Discovery and per-case metadata for the compiler regression tests the Python runner executes.

The stdlib modules' tests run under `jacket test` (`[test] paths` in jacket.toml, see
docs/tools/jacket-test.md), not here. What is left is `tests/compiler/regressions/`.
Every top-level `*.jai` file of a test directory is a case that must build and exit 0 in each
mode; sub-directories hold helpers and fixtures and are never discovered.

A test is one file. The CPUs that a `// test: only(.X64, ...)` line gives to `jacket test` hold here
too. Directive lines at the end of the file refine its case with the keys in
ROW_KEYS (expected output, required platform, unsupported modes, ...), one per line, the value
JSON:

    // test.mode: "check-fail"
    // test.diagnostic_contains: "missing argument"

They go at the end (`// Ours:` and `// Cites:` lines may follow) so the program's own line
numbers stay what the file's checks name. A file in a sub-directory is a case only when it has directives, and its name is its path without `.jai`
(`negative/private-name`); a helper or fixture has none. The same directives drive
`stdlib_runtime.py`, `jaic_sweep.py`, `windows_cross.py` and the browser runner.

This holds no expected-failure baseline. Every selected supported case runs; compiler/API
errors remain failures.
"""

import json
import re

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from stdlib.case_capabilities import user_deferred_reason
from toolkit.repo import ROOT

COMPILER_REGRESSIONS = "tests/compiler/regressions"
# Test directory -> the prefix of its case IDs.
SPEC_CONFORMANCE = "tests/spec"
COMPILER_DIRECTORIES = {COMPILER_REGRESSIONS: "compiler/", SPEC_CONFORMANCE: "spec/"}

ROW_KEYS = frozenset(
    {
        # What the program must print and how it must end.
        "stdout",
        "stderr",
        # A compiler warning the case must produce (on stderr when interpreted, in the build
        # output when compiled); the program's own stderr must otherwise be empty.
        "warning_contains",
        "exit_code",
        "error_contains",
        # `mode` "check-fail": a compile-time rejection (`-check` must fail with
        # `diagnostic_contains`); `positive_baseline` names the case in the same test directory
        # that must still check clean. `mode` "fault": the program builds and ends with
        # `exit_code` after printing `error_contains` (a checked runtime failure); a native
        # executable aborts instead, so for it any nonzero end counts.
        # Any other `error_contains` row is a compile-time error met while interpreting.
        "mode",
        "diagnostic_contains",
        "positive_baseline",
        # A reason the case is switched off: the source has a genuine error.
        "disabled",
        # Where the case can run.
        "required_os",
        "required_cpu",
        # `<os>-<cpu>` platforms where a required native SDK has no build (`required_capabilities` says which).
        "unsupported_platforms",
        "unsupported_modes",
        "required_capabilities",
        "required_browser_host_capabilities",
        "requires_display",
        "source_check_only",
        # The program does its work at compile time (a metaprogram that builds and checks other
        # workspaces): the interpreter runs all of it, and the native, wasm and cross builds would
        # only repeat that, so only the `interp` mode and the sweep's interpreted run include it.
        "interpreter_only",
        # The sweep lets the case's workspaces write their output (it passes `-no_workspace_output`
        # otherwise): the case checks the phases around writing it, so `check` mode, which writes
        # nothing, leaves it out.
        "workspace_output",
        # What the case checks depends on dead-code elimination (code nothing calls may be
        # broken on purpose), so the source check keeps it on instead of passing `-no_dce`.
        "uses_dead_code_elimination",
    }
)


def disabled_reason(case):
    """Why a case is switched off (a manifest row's or upstream case's `disabled` text), or None."""
    return case.get("disabled")


def visible(path):
    return not any(part.startswith("._") for part in path.parts)


def test_directories(root=ROOT):
    """The test directories this catalogue covers: the compiler regressions and the spec conformance tests."""
    for directory in COMPILER_DIRECTORIES:
        yield root / directory


DIRECTIVE = re.compile(r"^// test\.(\w+): (.*)$")
SOURCE_LINE = re.compile(r"^//[/!]?\s*(?:Ours|Cites):")
ONLY = re.compile(r"^// test:.*?\bonly\(([^\")]*)")
CPUS = {".X64": "x64", ".ARM64": "arm64"}


def directives(path):
    """The `// test.KEY: JSON` lines that end the file at `path`, as a dict (empty with none).

    `// Ours:` and `// Cites:` lines may follow them or come between them."""
    found = {}
    for line in reversed(path.read_text(encoding="utf-8").splitlines()):
        if SOURCE_LINE.match(line):
            continue
        match = DIRECTIVE.match(line)
        if match is None:
            break
        key, value = match.groups()
        if key not in ROW_KEYS:
            raise ValueError(f"{path}: unknown directive test.{key}")
        if key in found:
            raise ValueError(f"{path}: duplicate directive test.{key}")
        try:
            found[key] = json.loads(value)
        except ValueError as error:
            raise ValueError(f"{path}: test.{key} is not JSON: {error}") from None
    return dict(reversed(found.items()))


def required_cpus(path):
    """The CPUs the `// test: only(...)` lines of the file at `path` name; empty when any will do."""
    return [
        cpu
        for line in path.read_text(encoding="utf-8").splitlines()
        if (match := ONLY.match(line))
        for name, cpu in CPUS.items()
        if name in re.split(r"[,\s]+", match.group(1))
    ]


def case_id(root, directory, name):
    prefix = COMPILER_DIRECTORIES.get(directory.relative_to(root).as_posix())
    if prefix is not None:
        return prefix + name
    return (directory.relative_to(root / "stdlib") / name).as_posix()


def entries(root=ROOT):
    for directory in test_directories(root):
        if not directory.is_dir():
            continue
        family = "compiler" if directory.relative_to(root).as_posix() in COMPILER_DIRECTORIES else "modules"
        for path in sorted(directory.rglob("*.jai")):
            if not visible(path.relative_to(root)):
                continue
            name = path.relative_to(directory).with_suffix("").as_posix()
            row = directives(path)
            if "/" in name and not row:
                continue
            cpus = required_cpus(path)
            if cpus:
                row.setdefault("required_cpu", cpus)
            case = {
                **row,
                "id": case_id(root, directory, name),
                "path": path,
                "family": family,
            }
            case["suite"] = directory.relative_to(root).as_posix()
            case["row_name"] = name
            yield case


def validated_entries(root=ROOT):
    result = list(entries(root))
    by_id = {}
    for case in result:
        if case["id"] in by_id:
            raise ValueError("duplicate test ID: " + case["id"])
        by_id[case["id"]] = case
        if not case["path"].is_file():
            raise ValueError("missing test source: " + str(case["path"]))
        if not case["path"].resolve().is_relative_to(root.resolve()):
            raise ValueError("test source leaves repository: " + str(case["path"]))
    for case in result:
        baseline = case.get("positive_baseline")
        if baseline:
            target = case_id(root, root / case["suite"], baseline)
            other = by_id.get(target)
            if (
                other is None
                or other.get("mode") == "check-fail"
                or "error_contains" in other
            ):
                raise ValueError(
                    "positive_baseline must name a positive case: " + baseline
                )
            case["positive_baseline_id"] = target
    if not result:
        raise ValueError("empty test catalogue")
    return result


def unavailable_reason(case, mode, actual_platform=None):
    if mode in case.get("unsupported_modes", []):
        required = ", ".join(case["required_capabilities"])
        return f"{mode} platform unavailable: requires {required}; actual native execution remains required, not passed"
    if "-".join((actual_platform or "").split("-")[:2]) in case.get(
        "unsupported_platforms", []
    ):
        required = ", ".join(case["required_capabilities"])
        return f"{actual_platform} platform unavailable: requires {required}; actual execution remains required, not passed"
    target_os = (
        "wasm" if mode.startswith("wasm") else (actual_platform or "").split("-")[0]
    )
    deferred = user_deferred_reason(case, target_os)
    if deferred:
        return deferred
    required = case.get("required_os")
    required = [required] if isinstance(required, str) else required
    if required and target_os and target_os not in required:
        return f"requires actual {'/'.join(required)} host; native execution remains required, not passed on {target_os}"
    target_cpu = (
        "wasm64"
        if mode.startswith("wasm")
        else (actual_platform or "").partition("-")[2].partition("-")[0]
    )
    required_cpu = case.get("required_cpu")
    required_cpu = [required_cpu] if isinstance(required_cpu, str) else required_cpu
    if required_cpu and target_cpu and target_cpu not in required_cpu:
        return f"requires actual {'/'.join(required_cpu)} CPU; execution remains required, not passed on {target_cpu}"
    return None


def cases(root=ROOT):
    for case in validated_entries(root):
        yield case["id"], case["path"]


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(
        description="Project the canonical catalogue onto an explicit execution mode"
    )
    parser.add_argument(
        "--mode", choices=("interp", "native", "wasm-interp", "wasm-native")
    )
    parser.add_argument("--platform")
    arguments = parser.parse_args()
    entries = validated_entries()
    if arguments.mode:
        entries = [
            {
                **case,
                "selected_unavailable_reason": unavailable_reason(
                    case, arguments.mode, arguments.platform
                ),
            }
            for case in entries
        ]
    # The browser runner consumes the same manifests and source discovery.
    print(
        json.dumps(
            [{**case, "path": str(case["path"].relative_to(ROOT))} for case in entries]
        )
    )
