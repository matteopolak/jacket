"""Runs downloaded upstream code (conformance runners, their build tools) inside the `bench.sandbox` sandbox.

    from toolkit.sandboxed import run_sandboxed

    run_sandboxed(["cmake", "--build", build], reads=[source], writes=[build], scratch=scratch)

The command gets no network (a server and its client under test run together inside one call, so they still
reach each other over loopback), no home directory and no repository: reads are the system folders and `reads`,
writes only `writes` and the scratch folder, and the environment loses the CI credentials. Linux uses `bwrap`,
macOS `sandbox-exec`. Where neither is available the call exits instead of running unsandboxed.
"""

from __future__ import annotations

import subprocess
from pathlib import Path


from bench.sandbox import Sandbox, environment

__all__ = ["run_sandboxed", "sandbox_environment"]


def sandbox_environment(scratch: Path, **extra: str) -> dict[str, str]:
    """The environment for a sandboxed run: temporary files and caches in `scratch`, no CI credentials, plus `extra`."""
    return {**environment(scratch), **extra}


def run_sandboxed(
    command: list[str],
    *,
    reads: list[Path],
    writes: list[Path],
    scratch: Path,
    cwd: Path | None = None,  # default `scratch`; it must be a folder the sandbox can read
    env: dict[str, str] | None = None,
    timeout: float | None = None,
    check: bool = True,
    capture: bool = False,
) -> subprocess.CompletedProcess:
    """Run `command` in a sandbox that reads `reads` and writes `writes` and `scratch`; returns the finished process.

    `check` raises `CalledProcessError` on a failing status; `capture` collects stdout and stderr as text. Exits
    when the platform has no sandbox, or when a path in `reads` or `writes` does not exist, since a missing
    folder would leave the run without the files it was meant to see.

        run_sandboxed([str(runner), "--help"], reads=[runner.parent], writes=[], scratch=scratch)
    """
    problem = Sandbox.available()
    if problem:
        raise SystemExit(f"upstream code runs only in a sandbox: {problem}")
    scratch.mkdir(parents=True, exist_ok=True)
    for path in [*reads, *writes]:
        if not Path(path).exists():
            raise SystemExit(f"sandbox path {path} does not exist")
    sandbox = Sandbox(reads=[Path(p) for p in reads], writes=[Path(p) for p in writes] + [scratch])
    return subprocess.run(
        sandbox.wrap(command), cwd=cwd or scratch, env=env or sandbox_environment(scratch), check=check,
        timeout=timeout, text=True, **({"capture_output": True} if capture else {}),
    )
