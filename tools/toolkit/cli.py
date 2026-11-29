"""Command-line arguments the scripts under tools/ share."""

import argparse
from pathlib import Path
import sys


from toolkit.repo import cargo_binary

__all__ = ["add_jaic_argument", "default_jaic", "utf8_output"]


def utf8_output() -> None:
    """Print any Unicode text: the Windows console codec (cp1252) raises on characters such as box drawing."""
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="backslashreplace")


def default_jaic(profile: str = "debug") -> Path:
    """`<cargo target dir>/<profile>/jaic` (with `.exe` on Windows)."""
    return cargo_binary("jaic", profile)


def add_jaic_argument(
    parser: argparse.ArgumentParser,
    *,
    required: bool = False,
    profile: str = "debug",
    type=Path,
    help: str | None = None,
) -> None:
    """Add `--jaic`. Optional unless `required`, defaulting to `default_jaic(profile)`; `type` converts it."""
    parser.add_argument(
        "--jaic",
        type=type,
        required=required,
        default=None if required else type(default_jaic(profile)),
        help=help or ("the compiler to test" if required else f"the compiler to test (default: {profile} build in the target dir)"),
    )
