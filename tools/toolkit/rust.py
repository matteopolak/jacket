"""The pinned nightly Rust, for the few tools that need it (docs/maintainers/tools/development.md).

The workspace builds, tests and lints on the stable Rust of `rust-toolchain.toml`. Three things need a nightly:
Miri, cargo-fuzz and the sanitizers, and `rustfmt` with the unstable options of `rustfmt.toml`. They all use the one
nightly that `.github/pins.json` names as `rust_nightly`.

    nightly()                the pinned nightly, such as `nightly-2026-12-15`
    nightly_env(env)         a copy of `env` that makes every `cargo` and `rustc` in it the nightly
    rustfmt_command(*args)   the command that runs the nightly `rustfmt`
    cargo_fmt_command(*args) the command that runs the nightly `cargo fmt`

Example: `subprocess.run(rust.cargo_fmt_command("--all", "--", "--check"))`. Standard library only.
"""

from __future__ import annotations

import json
import os
from collections.abc import Mapping

from toolkit.repo import ROOT

__all__ = ["cargo_fmt_command", "nightly", "nightly_env", "rustfmt_command"]


def nightly() -> str:
    """The pinned nightly of `.github/pins.json`."""
    return json.loads((ROOT / ".github" / "pins.json").read_text(encoding="utf-8"))["rust_nightly"]


def nightly_env(env: Mapping[str, str] | None = None) -> dict[str, str]:
    """A copy of `env` (default: the process environment) in which rustup runs the pinned nightly."""
    return {**(os.environ if env is None else env), "RUSTUP_TOOLCHAIN": nightly()}


def rustfmt_command(*args: str) -> list[str]:
    """`rustfmt *args` on the pinned nightly, which `rustfmt.toml`'s unstable options need."""
    return ["rustup", "run", nightly(), "rustfmt", *args]


def cargo_fmt_command(*args: str) -> list[str]:
    """`cargo fmt *args` on the pinned nightly."""
    return ["rustup", "run", nightly(), "cargo", "fmt", *args]
