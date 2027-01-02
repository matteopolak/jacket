"""The pinned nightly Rust, for the few tools that need it (docs/maintainers/tools/development.md).

The workspace builds, tests and lints on the stable Rust of `rust-toolchain.toml`. Three things need a nightly:
Miri, cargo-fuzz and the sanitizers, and `rustfmt` with the unstable options of `rustfmt.toml`. They all use the one
nightly that `.github/pins.json` names as `rust_nightly`.

    nightly()                the pinned nightly, such as `nightly-2026-12-15`
    nightly_env(env)         a copy of `env` that makes every `cargo` and `rustc` in it the nightly
    rustfmt_command(*args)   the command that runs the nightly `rustfmt`
    rustfmt_commands(o, f)   `rustfmt o f`, as several commands when one would be too long for Windows
    cargo_fmt_command(*args) the command that runs the nightly `cargo fmt`

Example: `subprocess.run(rust.cargo_fmt_command("--all", "--", "--check"))`. Standard library only.
"""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Mapping

from toolkit.repo import ROOT

__all__ = ["cargo_fmt_command", "nightly", "nightly_env", "rustfmt_command", "rustfmt_commands"]


def nightly() -> str:
    """The pinned nightly of `.github/pins.json`."""
    return json.loads((ROOT / ".github" / "pins.json").read_text(encoding="utf-8"))["rust_nightly"]


def nightly_env(env: Mapping[str, str] | None = None) -> dict[str, str]:
    """A copy of `env` (default: the process environment) in which rustup runs the pinned nightly."""
    return {**(os.environ if env is None else env), "RUSTUP_TOOLCHAIN": nightly()}


def rustfmt_command(*args: str) -> list[str]:
    """`rustfmt *args` on the pinned nightly, which `rustfmt.toml`'s unstable options need."""
    return ["rustup", "run", nightly(), "rustfmt", *args]


# Windows starts no command line over 32767 characters; leave room for the program's own path.
COMMAND_LINE_LIMIT = 30000


def rustfmt_commands(options: list[str], files: list[str]) -> list[list[str]]:
    """`rustfmt_command(*options, *files)`, split into as many commands as Windows needs to start them."""
    commands = [rustfmt_command(*options)]
    start = length = len(subprocess.list2cmdline(commands[0]))

    for file in files:
        added = len(subprocess.list2cmdline([file])) + 1

        if length + added > COMMAND_LINE_LIMIT and length > start:
            commands.append(rustfmt_command(*options))
            length = start

        commands[-1].append(file)
        length += added

    return commands


def cargo_fmt_command(*args: str) -> list[str]:
    """`cargo fmt *args` on the pinned nightly."""
    return ["rustup", "run", nightly(), "cargo", "fmt", *args]
