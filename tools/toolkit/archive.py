"""Unpacking tar archives the same way on every OS."""

from __future__ import annotations

import tarfile
from pathlib import Path

__all__ = ["extract"]


def extract(
    tar: tarfile.TarFile,
    dest: Path,
    strip: int = 0,
    members: tuple[str, ...] | None = None,
) -> None:
    """Unpack `tar` into `dest`, dropping `strip` leading path components of every member (symbolic links stay as they are).
    With `members`, only the entries of those names are unpacked. A folder gets the system's own access, not the mode
    the archive gives it: Python makes a folder with a mode as 0o700 first, which on Windows cuts it off from the
    access granted on its parent, so a sandboxed program could not read it."""
    for member in tar:
        parts = Path(member.name).parts[strip:]
        if not parts or (members is not None and Path(*parts).as_posix() not in members):
            continue
        member.name = Path(*parts).as_posix()
        if member.islnk():  # a hard link names another member of the archive
            member.linkname = Path(*Path(member.linkname).parts[strip:]).as_posix()
        if member.isdir() and hasattr(tarfile, "tar_filter"):
            member.mode = None
        tar.extract(
            member,
            dest,
            **({"filter": "tar"} if hasattr(tarfile, "tar_filter") else {}),
        )
