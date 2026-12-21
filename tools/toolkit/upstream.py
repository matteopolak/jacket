"""The upstream sources the repository pins, read from `tools/bindings/sources.json`.

Every script that needs the version, address or hash of an upstream source, or the recipe of a native library,
reads them here:

    from toolkit.upstream import Manifest

    pin = Manifest().pin("lz4")          # {"repository": ..., "revision": ..., "archive": {...}, ...}
    libraries = Manifest().libraries()   # {"SDL3": {"source": "sdl3", ...}, ...}

A source entry holds everything about one upstream: `repository` and `revision`, the `archive` it is downloaded
as (`url`, `sha256` and the folder it unpacks to, `root`) or the `files` it is read from with their hashes, the
`license` files it ships, and how to find its newest release (`latest`, or `why` it has none). `url` and `root`
may name `{revision}` and `{version}`, so a bump changes the revision and the hashes only. `version` is the
revision as the archive names it: a pattern whose group is cut out of the revision, or the revision itself.
Docs: docs/maintainers/tools/native-bindings.md#header-sources.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

from toolkit.repo import ROOT

MANIFEST = ROOT / "tools/bindings/sources.json"

# Entry fields that say how to look for a newer release; the rest is what is pinned.
RELEASE_FIELDS = ("latest", "why", "version")


def version_of(entry: dict) -> str:
    """The revision of `entry` as its archive names it.

    >>> version_of({"revision": "release-3.4.18", "version": "^release-(.+)$"})
    '3.4.18'
    >>> version_of({"revision": "6.2"})
    '6.2'
    """
    revision = str(entry["revision"])
    pattern = entry.get("version")
    if not pattern:
        return revision
    found = re.match(pattern, revision)
    if not found:
        raise ValueError(f"revision {revision!r} does not match version pattern {pattern!r}")
    return found[1]


def expand(text: str, entry: dict) -> str:
    """`text` with `{revision}` and `{version}` filled in from `entry`.

    >>> expand("v/{revision}/x-{version}.tgz", {"revision": "v1.2", "version": "^v(.+)$"})
    'v/v1.2/x-1.2.tgz'
    """
    return text.replace("{revision}", str(entry["revision"])).replace("{version}", version_of(entry))


def pin_of(entry: dict) -> dict:
    """The pin of a source entry: what is pinned, with the archive's address and folder spelled out."""
    pin = {key: value for key, value in entry.items() if key not in RELEASE_FIELDS}
    if "archive" in pin:
        archive = dict(pin["archive"])
        for key in ("url", "root"):
            if key in archive:
                archive[key] = expand(archive[key], entry)
        pin["archive"] = archive
    return pin


class Manifest:
    """`sources.json`: the sources with how to find their newest release, the native libraries built from
    them and the host's own sources."""

    def __init__(self, path: Path | None = None):
        self.path = path or MANIFEST
        self.data = json.loads(self.path.read_text(encoding="utf-8"))

    def names(self) -> list[str]:
        return list(self.data["sources"])

    def entry(self, name: str) -> dict:
        """The raw entry of `name`, as written in the file."""
        try:
            return self.data["sources"][name]
        except KeyError:
            raise KeyError(f"{name}: no such source in {self.path.name}") from None

    def pin(self, name: str) -> dict:
        """What is pinned of `name`: its revision, the archive or files it is downloaded as, with their hashes,
        and the other facts of the source (licenses, usage), with `{revision}` and `{version}` filled in."""
        return pin_of(self.entry(name))

    def pins(self) -> dict[str, dict]:
        return {name: self.pin(name) for name in self.names()}

    def libraries(self) -> dict[str, dict]:
        """The native libraries and how each is built from its source."""
        return self.data.get("libraries", {})

    def host(self, name: str) -> dict:
        """A source the machine that generates provides, as `macos_sdk`."""
        return self.data["host"][name]

    def build(self) -> dict:
        """The sources as pins and the libraries, the shape `tools/native_libs/build_native_libs.py` works on."""
        return {"sources": self.pins(), "libraries": self.libraries()}


def load(path: Path | None = None) -> dict:
    """`Manifest(path).build()`."""
    return Manifest(path).build()
