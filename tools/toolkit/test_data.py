"""The pinned sources of the tests' published data, read from `tools/test-data.toml`.

    source("json-test-suite").commit       the pin of one entry
    archive("json-test-suite")             the source as a cached `.tar.gz` (a repository at its commit) or the download
    tree_files("json-test-suite")          {path below the entry's `path`: bytes} of a repository's files
    repo_file("zlib", "test/infcover.c")   one file of a repository at its commit

A `repo` entry is pinned by its commit, which fixes the content, so it needs no `sha256`; a `url` entry needs one,
and so does a `file` entry, a third-party file committed to the repository.
Downloads go to the cache `toolkit.download.cache_dir()` names (`$XDG_CACHE_HOME/jaic`), once. Unknown names and
entries without the keys a call needs stop with a message naming the entry.
"""

from __future__ import annotations

import tarfile
import tomllib
from dataclasses import dataclass
from pathlib import Path

from toolkit.download import cache_dir, fetch, pinned
from toolkit.hashing import sha256_file
from toolkit.repo import ROOT

FILE = ROOT / "tools" / "test-data.toml"

__all__ = ["FILE", "Source", "archive", "entries", "raw_url", "repo_file", "source", "tree_files"]


@dataclass(frozen=True)
class Source:
    name: str
    license: str
    repo: str | None = None
    commit: str | None = None
    path: str = ""
    url: str | None = None
    sha256: str | None = None
    file: str | None = None
    extra: tuple = ()

    def get(self, key: str, default=None):
        """A key the entry has beyond the common ones (`files`, `sample`)."""
        return dict(self.extra).get(key, default)


def entries(file: Path = FILE) -> dict[str, Source]:
    """Every entry of the file, by name."""
    found = {}
    for name, table in tomllib.loads(file.read_text(encoding="utf-8")).items():
        known = {"repo", "commit", "path", "url", "sha256", "license", "file"}
        entry = Source(
            name,
            table.get("license", ""),
            table.get("repo"),
            table.get("commit"),
            table.get("path", ""),
            table.get("url"),
            table.get("sha256"),
            table.get("file"),
            tuple((k, tuple(v) if isinstance(v, list) else v) for k, v in table.items() if k not in known),
        )
        if sum(map(bool, (entry.repo, entry.url, entry.file))) != 1:
            raise SystemExit(
                f"{file.name}: [{name}] needs `repo` and `commit`, `url` and `sha256`, or `file` and `sha256`"
            )
        if entry.repo and not entry.commit:
            raise SystemExit(f"{file.name}: [{name}] has `repo` but no `commit`")
        if (entry.url or entry.file) and not entry.sha256:
            raise SystemExit(f"{file.name}: [{name}] has `url` or `file` but no `sha256`")
        if not entry.license:
            raise SystemExit(f"{file.name}: [{name}] has no `license`")
        found[name] = entry
    return found


def source(name: str) -> Source:
    """The entry `name`."""
    table = entries()
    if name not in table:
        raise SystemExit(f"{FILE.name} has no entry [{name}]")
    return table[name]


def archive(name: str) -> Path:
    """The cached archive of entry `name`: the repository's tarball at its commit, the `url` file checked
    against its `sha256`, or the committed `file` checked against it."""
    entry = source(name)
    if entry.file:
        path = ROOT / entry.file
        digest = sha256_file(path)
        if digest != entry.sha256:
            raise SystemExit(f"{entry.file}: SHA-256 {digest} does not match the pinned {entry.sha256}")
        return path
    if entry.url:
        return pinned(entry.url, entry.sha256, f"test-data/{name}/{entry.sha256[:16]}-{Path(entry.url).name}")
    path = cache_dir() / "test-data" / name / f"{entry.commit}.tar.gz"
    if not path.exists():
        url = f"https://codeload.github.com/{entry.repo}/tar.gz/{entry.commit}"
        path.parent.mkdir(parents=True, exist_ok=True)
        partial = path.with_name(path.name + ".part")
        partial.write_bytes(fetch(url, timeout=600))
        partial.replace(path)
    return path


def tree_files(name: str) -> dict[str, bytes]:
    """The files of a repository entry below its `path`, by path relative to it."""
    entry = source(name)
    prefix = entry.path.strip("/") + "/" if entry.path else ""
    found = {}
    with tarfile.open(archive(name)) as tar:
        for member in tar.getmembers():
            relative = member.name.split("/", 1)[1] if "/" in member.name else ""
            if member.isfile() and relative.startswith(prefix):
                found[relative[len(prefix) :]] = tar.extractfile(member).read()
    return found


def raw_url(name: str, relative: str) -> str:
    """The address of one file of a repository entry at its commit."""
    entry = source(name)
    if not entry.repo:
        raise SystemExit(f"{FILE.name}: [{name}] is not a `repo` entry")
    return f"https://raw.githubusercontent.com/{entry.repo}/{entry.commit}/{relative}"


def repo_file(name: str, relative: str) -> bytes:
    """One file of a repository entry at its commit, cached."""
    entry = source(name)
    if not entry.repo:
        raise SystemExit(f"{FILE.name}: [{name}] is not a `repo` entry")
    path = cache_dir() / "test-data" / name / entry.commit / relative
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        data = fetch(raw_url(name, relative), timeout=120)
        partial = path.with_name(path.name + ".part")
        partial.write_bytes(data)
        partial.replace(path)
    return path.read_bytes()
