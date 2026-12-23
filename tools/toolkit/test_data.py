"""The pinned sources of the tests' published data, read from `tools/test-data.toml`.

    source("json-test-suite").commit       the pin of one entry
    archive("json-test-suite")             the source as a cached `.tar.gz` (a repository at its commit) or the download
    tree_files("json-test-suite")          {path below the entry's `path`: bytes} of a repository's files
    repo_file("zlib", "test/infcover.c")   one file of a repository at its commit

A `repo` entry is pinned by its commit, which fixes the content, so it needs no `sha256`; a `url` entry needs one,
and so does a `file` entry, a third-party file committed to the repository.
Downloads go to the cache `toolkit.download.cache_dir()` names (`$XDG_CACHE_HOME/jaic`), once. Unknown names and
entries without the keys a call needs stop with a message naming the entry.

Published test suites and large generated case files are not committed, with one exception: Markus Kuhn's 23 KB UTF-8 stress test, whose license allows it, is kept in the tree. Each of the others is fetched on demand, checked against a pin and written to `target/<suite>-conformance/` (or `JACKET_OUTPUT_DIR`), where the tests read it. Only small hand-written tests, tiny fixtures a test explains and tables the library needs at run time stay in the tree.

## Fetching

`jacket test` fetches what the selected tests need before it runs them. To fetch everything by hand:

```sh
python3 tools/portable/build_portable.py data
```
The tests that draw text (`--needs test_font`) read the font at `JAIC_TEST_FONT_PATH`; `python3 tools/conformance/font/fetch.py` unpacks the pinned DejaVu Sans and prints its path.

One suite alone: `python3 tools/conformance/fetch.py json` (`fetch.py list` names the suites; each suite's own `fetch.py` also runs on its own). A test whose data is missing fails with that command; it never passes without its data. Without a network, the run stops with the download that failed. Once a download is in the cache, no network is needed.

Downloads are kept in `$XDG_CACHE_HOME/jaic/` (`~/.cache/jaic/` by default), the same cache as the other pinned downloads. Delete a file there to download it again.

## Generated cases

Cases a script makes from a format's description (`tools/conformance/image/generate.py` for the PNG, GIF and ICO cases of Image) are written to the same folder when a test that reads them is selected, and the test inserts them at compile time (`#insert #run read_entire_file(output_path(...))`). They are not committed.

## Pins

`tools/test-data.toml` has one table per source. Every fetcher reads its pin through `tools/toolkit/test_data.py`; no script holds a commit or a digest.

```toml
[json-test-suite]
repo = "nst/JSONTestSuite"
commit = "1ef36fa01286573e846ac449e8683f8833c5b26a"
path = "test_parsing"
license = "MIT"

[utf8-stress-test]
file = "stdlib/Extensions/Text/tests/fixtures/utf8/UTF-8-test.txt"
sha256 = "b51cfe9a8d2689c90b10a13a3624092d546e0837c6ff835b6e5d713c5749c8c6"
license = "CC-BY-4.0"
```
- `repo` and `commit`: a GitHub repository at one commit. The commit fixes the content, so no digest is needed.
- `url` and `sha256`: a plain download, checked against the digest. A download that does not match stops the run.
- `file` and `sha256`: a third-party file committed to the repository with its license text beside it. Nothing is downloaded; the fetcher checks the file against the digest. A file that does not match stops the run.
- `license`: required; the notice goes in third-party material.
- `path`: the folder of the repository the suite uses.
- `tag`: the release the commit belongs to; the update check follows releases instead of the default branch.
- `follow = false`: the update check skips the entry (a toolchain release's test data that is not tracked).
- Other keys (`files`, `large_files`) are read by the one fetcher that needs them.
- `version`, `feed`, `tag_prefix`, `tag_pattern`, `series`: how the update check finds newer releases of a `url` entry (below).

Every fetcher reads its pins from this file, including PostgreSQL, WebSocket, Protobuf schemas, Unicode, the benchmark inputs and the image corpora. What stays beside the fetchers is not a pin: `tools/protobuf_schemas/schemas.json` says which files each set takes and the digest of the result, and the image manifests hold the digest of every file (the inventory their gates check). Sources those digests describe have `follow = false`, so they move by hand with them.

## Keeping pins current

The scheduled report lists each `repo` source whose upstream has a newer release (with `tag`) or a newer commit on the default branch, at least 14 days old, on the wiki's Scheduled checks page.

```sh
python3 tools/ci/check_test_data.py            # list what is behind
python3 tools/ci/check_test_data.py --update   # move the entries to the newest
```
A `url` entry is checked when it has a `feed` and the `version` its `url` spells:

```toml
[websockets]
url = "https://files.pythonhosted.org/.../websockets-15.0.1-py3-none-any.whl"
sha256 = "..."
version = "15.0.1"
feed = "pypi:websockets"
```
- `pypi:<project>`: the newest release with a file named like the current one. The file's url and sha256 come from PyPI.
- `github-release:<owner/repo>`: the repository's releases; `tag_prefix` is dropped from the tag to get the version.
- `github-tags:<owner/repo>`: its tags matching `tag_pattern` (a regular expression whose groups are joined with `.`), within `series`.

For the last two, `--update` replaces the version in the `url`, downloads the file and writes its sha256. An entry with no feed is never reported.

`--update` rewrites `tools/test-data.toml` only; run the suite afterwards, as a newer suite can have cases the module does not pass yet. Entries without a feed change by hand.

## In CI

The jobs that run the stdlib tests fetch every suite in a step of their own (`.github/actions/pinned-test-data`, `fetch.py all`) before any test runs. A host that cannot be reached fails that step, and the error names it.

The pinned-downloads cache (`.github/actions/pinned-downloads-cache`) keeps `~/.cache/jaic` between runs, keyed by the job, its matrix leg, the fetch scripts and `tools/test-data.toml`, saved from `main` only. A leg with no entry of its own restores the newest entry of any leg of the same job, and the downloader fetches only the files missing from it. Small texts a test reads (the RFCs) are committed as `file` entries instead, so a cold cache never needs their host.
"""

from __future__ import annotations

import shutil
import tarfile
import tempfile
import tomllib
from dataclasses import dataclass
from pathlib import Path

from toolkit.download import cache_dir, fetch, pinned
from toolkit.hashing import sha256_file
from toolkit.repo import ROOT

FILE = ROOT / "tools" / "test-data.toml"

__all__ = ["FILE", "Source", "archive", "entries", "raw_url", "repo_file", "source", "tree_files", "unpack"]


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


def unpack(name: str, destination: Path) -> Path:
    """Replace `destination` with the files of entry `name`'s archive, without its single top folder."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=destination.name + "-extract-", dir=destination.parent) as fresh:
        with tarfile.open(archive(name)) as tar:
            tar.extractall(fresh, filter="data")
        [top] = Path(fresh).iterdir()
        if destination.exists():
            shutil.rmtree(destination)
        shutil.move(str(top), destination)
    return destination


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
