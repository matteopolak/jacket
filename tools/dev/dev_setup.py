"""`just setup` (`dev.py setup`): gets a checkout ready to build, the same way on every system.

It first lists what a person installs themselves (`toolkit.prereqs`) and stops when something required is
missing. Then it installs, into the user's own folders, what is missing of: the pinned Rust toolchains, the
Rust targets the pre-push check lints, cargo-nextest, and on Windows the pinned LLVM (in the cache folder every
checkout shares). It installs no system packages and changes no settings. Running it again changes nothing.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci import install_pinned, pins  # noqa: E402
from toolkit import llvm, llvm_release, prereqs, rust  # noqa: E402
from toolkit.repo import ROOT  # noqa: E402

# What the pre-push check lints for, besides the system it runs on.
LINT_TARGETS = {"windows": "x86_64-pc-windows-msvc", "macos": "aarch64-apple-darwin"}


def rustup_list(*command: str) -> str:
    """What `rustup <command>` lists, or nothing when it fails (a toolchain that is not installed)."""
    done = subprocess.run(["rustup", *command], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    return done.stdout if done.returncode == 0 else ""


def rust_install(channel: str, components: list[str], targets: list[str],
                 listed: Callable[..., str] | None = None) -> list[str] | None:
    """The command that installs `channel` with `components` and `targets`, or None when all of it is there."""
    listed = listed or rustup_list
    there = any(line.startswith(f"{channel}-") for line in listed("toolchain", "list").splitlines())

    def have(kind: str, name: str) -> bool:
        lines = listed(kind, "list", "--installed", "--toolchain", channel).splitlines()
        return any(line == name or line.startswith(f"{name}-") for line in lines)

    if there and all(have("component", c) for c in components) and all(have("target", t) for t in targets):
        return None
    command = ["rustup", "toolchain", "install", channel, "--profile", "minimal"]
    if components:
        command += ["--component", ",".join(components)]
    if targets:
        command += ["--target", ",".join(targets)]
    return command


def report(needs: list[prereqs.Need], heading: str) -> None:
    print(heading, file=sys.stderr)
    for need in needs:
        print(f"  - {need.what}\n      {need.fix}", file=sys.stderr)


def setup(machine: prereqs.Machine | None = None) -> int:
    machine = machine or prereqs.Machine()
    needs = prereqs.check(machine)
    required = [need for need in needs if need.required]
    if required:
        report(required, "just setup: install these, open a new terminal, then run `just setup` again:")
        return 1

    targets = [target for system, target in LINT_TARGETS.items() if system != machine.system]
    for command in (rust_install(install_pinned.rust_channel(ROOT), ["rustfmt", "clippy"], targets),
                    rust_install(rust.nightly(), ["rustfmt"], [])):
        if command:
            print("+ " + " ".join(command), flush=True)
            subprocess.run(command, cwd=ROOT, check=True)

    if shutil.which("cargo-nextest") is None:
        print(f"installing cargo-nextest into {install_pinned.cargo_bin()}", flush=True)
        install_pinned.install_prebuilt("nextest", pins.load(), install_pinned.cargo_bin())

    chosen = any(machine.environ.get(name) for name in (llvm.sys_prefix_var(), "LLVM_PREFIX"))
    if machine.system == "windows" and not chosen:
        manifest = pins.load()
        if not llvm_release.is_ready(llvm_release.cached_prefix(machine.cpu, manifest)):
            print(f"setting up LLVM {manifest['llvm']}", flush=True)
            print(f"LLVM is in {llvm_release.ensure_cached(machine.cpu, manifest)}", flush=True)

    optional = [need for need in needs if not need.required]
    if optional:
        report(optional, "The git hooks (`just hooks`) also need these, for the files they name:")
    print("setup is done: run `just build`")
    return 0
