#!/usr/bin/env python3
"""The upstream sources the generated bindings are read from: check them for newer releases, bump them, fetch them.

    PYTHONPATH=tools python3 tools/bindings/sources.py list
    PYTHONPATH=tools python3 tools/bindings/sources.py check
    PYTHONPATH=tools python3 tools/bindings/sources.py fetch [SOURCE...]
    PYTHONPATH=tools python3 tools/bindings/sources.py update [SOURCE...] [--no-generate]

`tools/bindings/sources.json` lists every source `tools/bindings/native/generate.py` reads. An entry says where
the source's pin (its version, download address and hash) is recorded, and how to find its newest release (a tag
pattern, the head of a branch, or why it has none). No headers are committed: `fetch` puts the pinned ones in the
cache the generator reads (`.work/bindings`), and generating fetches whatever is missing.

`check` reads the upstream repositories with `git ls-remote` and needs no build and no token. It prints each source
that is behind and exits 1 when there is one. `update` moves the named sources (all of them by default) to their newest
release, with no waiting period since headers are never run, fetches them, regenerates the modules that read them and
prints what changed: each source's old and new version, the declaration files that changed with the declarations
added, removed and changed in each (names, not diffs), and any module that failed to generate. Docs:
docs/tools/native-bindings.md#header-sources.

Exit status: 0 current (or done), 1 a source is behind (`check`) or a module failed (`update`), 3 an upstream could not be read.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

from toolkit.repo import ROOT

MANIFEST = ROOT / "tools/bindings/sources.json"
CACHE = ROOT / ".work/bindings"
RAW = "https://raw.githubusercontent.com/{repository}/{revision}/{path}"


class Manifest:
    """`sources.json` and the pin files its entries point at."""

    def __init__(self, path: Path = MANIFEST, base: Path = ROOT):
        self.path = path
        self.base = base
        self.data = json.loads(path.read_text())

    def names(self) -> list[str]:
        return list(self.data["sources"])

    def entry(self, name: str) -> dict:
        try:
            return self.data["sources"][name]
        except KeyError:
            raise KeyError(f"{name}: no such source in {self.path.name}") from None

    def host(self, name: str) -> dict:
        """A source the machine that generates provides, as `macos_sdk`."""
        return self.data["host"][name]

    def location(self, name: str) -> tuple[Path, list[str]]:
        """The pin file of `name` and the keys that lead to its pin in it."""
        file, _, path = self.entry(name)["pin"].partition(":")
        return self.base / file, path.split(".")

    def pin(self, name: str) -> dict:
        """The pin of `name`: its revision, and the archive or files it is downloaded as, with their hashes."""
        file, keys = self.location(name)
        value = json.loads(file.read_text())
        for key in keys:
            if not isinstance(value, dict) or key not in value:
                raise ValueError(f"{name}: {file.name} has no {'.'.join(keys)}")
            value = value[key]
        return value


@dataclass
class Row:
    name: str
    current: str
    latest: str | None
    behind: bool
    note: str = ""


def version_key(tag: str) -> tuple[int, ...]:
    """The numbers of a tag, to order releases: `release-1.10.0` is after `release-1.9.9`.

    >>> version_key('release-1.10.0') > version_key('release-1.9.9')
    True
    """
    return tuple(int(number) for number in re.findall(r"\d+", tag))


def git_lookup(url: str, request: str) -> list[str]:
    """The tags of the repository at `url`, or its head's commit (`request` is `tags` or `head`)."""
    options, patterns = (["--tags", "--refs"], []) if request == "tags" else ([], ["HEAD"])
    done = subprocess.run(["git", "ls-remote", *options, url, *patterns], capture_output=True, text=True, timeout=120)
    if done.returncode:
        raise LookupError(f"{url}: {done.stderr.strip() or 'git ls-remote failed'}")
    lines = [line.split("\t") for line in done.stdout.splitlines() if "\t" in line]
    return [ref.removeprefix("refs/tags/") if request == "tags" else sha for sha, ref in lines]


def check(manifest: Manifest, lookup=git_lookup) -> list[Row]:
    """One row for each source: where its pin is, the newest release and whether the pin is behind it."""
    rows = []
    for name in manifest.names():
        entry = manifest.entry(name)
        current = str(manifest.pin(name)["revision"])
        latest = entry.get("latest")
        if not latest:
            rows.append(Row(name, current, None, False, entry.get("why", "")))
        elif latest.get("head"):
            newest = lookup(latest["git"], "head")[0]
            rows.append(Row(name, current, newest, newest != current))
        else:
            pattern = re.compile(latest["tag"])
            tags = [tag for tag in lookup(latest["git"], "tags") if pattern.search(tag)]
            if not tags:
                raise LookupError(f"{name}: {latest['git']} has no tag matching {latest['tag']}")
            newest = max(tags, key=version_key)
            rows.append(Row(name, current, newest, version_key(newest) > version_key(current)))
    return rows


def summary(rows: list[Row]) -> str:
    """The sources that are behind, one to a line (`name: old -> new`)."""
    behind = [f"{row.name}: {row.current[:12]} -> {row.latest[:12]}" if len(row.current) == 40
              else f"{row.name}: {row.current} -> {row.latest}" for row in rows if row.behind]
    return "\n".join(behind) if behind else "Every header source is current."


# Rewriting a pin


def entry_span(lines: list[str], keys: list[str]) -> tuple[int, int]:
    """The lines of the object at `keys` in the JSON text `lines`, from its key to its closing brace."""
    start, indent = 0, ""
    for key in keys:
        pattern = re.compile(rf'^{indent}\s*"{re.escape(key)}"\s*:\s*\{{')
        start = next((i for i in range(start, len(lines)) if pattern.match(lines[i])), -1)
        if start < 0:
            raise ValueError(f"no {'.'.join(keys)} in the file")
        indent = re.match(r"\s*", lines[start])[0]
    end = next(i for i in range(start + 1, len(lines)) if lines[i].startswith(indent + "}"))
    return start, end


def download_digest(url: str, download) -> str:
    return hashlib.sha256(download(url)).hexdigest()


def update_pin(manifest: Manifest, row: Row, download) -> None:
    """Moves the pin of `row`'s source to its newest release in the pin file: the revision, the address, root and
    hash of the archive, or the hash of each file at the new revision. Nothing else in the file changes."""
    if not row.behind:
        raise ValueError(f"{row.name} is not behind its newest release")
    entry = manifest.entry(row.name)
    pin = manifest.pin(row.name)
    file, keys = manifest.location(row.name)
    old, new = str(pin["revision"]), row.latest
    swaps = {old: new}
    version = entry["latest"].get("version")
    if version:
        before, after = re.match(version, old), re.match(version, new)
        if before and after:
            swaps[before[1]] = after[1]

    def rewritten(text: str) -> str:
        for was, now in swaps.items():
            text = text.replace(was, now)
        return text

    archive = pin.get("archive")
    if archive:
        url = rewritten(archive["url"])
        swaps[archive["sha256"]] = download_digest(url, download)
    for path, digest in (pin.get("files") or {}).items():
        swaps[digest] = download_digest(RAW.format(repository=pin["repository"], revision=new, path=path), download)

    lines = file.read_text().split("\n")
    start, end = entry_span(lines, keys)
    for index in range(start, end + 1):
        lines[index] = rewritten(lines[index])
    file.write_text("\n".join(lines))


# Reporting what a bump changed

TOP_LEVEL = re.compile(r"^([A-Za-z_]\w*)(?::[^:\n]*)? ::", re.M)


def declarations(text: str) -> dict[str, str]:
    """The top-level declarations of generated Jai, by name, each with its lines.

    >>> sorted(declarations('A :: 1;\\nB :: struct {\\n    x: s32;\\n}\\n'))
    ['A', 'B']
    """
    found: dict[str, str] = {}
    name, chunk = None, []
    for line in text.split("\n"):
        match = TOP_LEVEL.match(line)
        if match:
            if name:
                found.setdefault(name, "\n".join(chunk))
            name, chunk = match[1], [line]
        elif name and (line.startswith((" ", "\t", "}")) or not line):
            chunk.append(line)
        elif name and not line.startswith("//"):
            found.setdefault(name, "\n".join(chunk))
            name, chunk = None, []
    if name:
        found.setdefault(name, "\n".join(chunk))
    return {key: value.rstrip() for key, value in found.items()}


def declaration_changes(old: str, new: str) -> tuple[list[str], list[str], list[str]]:
    """The names of the declarations `new` adds, removes and changes from `old`."""
    before, after = declarations(old), declarations(new)
    return (sorted(set(after) - set(before)), sorted(set(before) - set(after)),
            sorted(name for name in set(before) & set(after) if before[name] != after[name]))


@dataclass
class Change:
    name: str
    old: str
    new: str


def report(changes: list[Change], files: dict[str, tuple[str, str]], modules: dict[str, str],
           failures: list[tuple[str, str]]) -> str:
    """What an update did: the versions, then each changed declaration file by module, then the failures."""
    lines = ["Sources"]
    lines += [f"  {change.name}: {change.old} -> {change.new}" for change in changes]
    lines += ["", "Declaration files"]
    for path, (old, new) in sorted(files.items()):
        added, removed, changed = declaration_changes(old, new)
        lines.append(f"  {path} ({modules.get(path, '?')})")
        for label, names in (("added", added), ("removed", removed), ("changed", changed)):
            if names:
                lines.append(f"    {label} {', '.join(names)}")
    if not files:
        lines.append("  none changed")
    if failures:
        lines += ["", "Generation failures"]
        lines += [f"  {module}: {why}" for module, why in failures]
    return "\n".join(lines)


# Fetching and regenerating


def cache_folder(name: str) -> Path:
    return CACHE / name


def fetch_source(manifest: Manifest, name: str) -> str:
    """Puts the pinned source in the cache; the sysroots, SDKs and archives behind a login are fetched by the generator."""
    from native.build_native_libs import fetch

    pin = manifest.pin(name)
    if "archive" not in pin and "files" not in pin:
        return "fetched by the generator"
    return str(fetch(pin, cache_folder(name)))


def modules_reading(name: str) -> list[str]:
    sys.path.insert(0, str(ROOT / "tools/bindings/native"))
    import generate

    return sorted(module for module, names in generate.MODULES.items() if name in names)


def generate_modules(modules: list[str]) -> list[tuple[str, str]]:
    failures = []
    for module in modules:
        done = subprocess.run([sys.executable, str(ROOT / "tools/bindings/native/generate.py"), "--module", module],
                              cwd=ROOT, capture_output=True, text=True, env={**os.environ, "PYTHONPATH": str(ROOT / "tools")})
        if done.returncode:
            failures.append((module, (done.stderr or done.stdout).strip().splitlines()[-1]))
    return failures


def changed_declaration_files() -> dict[str, tuple[str, str]]:
    names = subprocess.run(["git", "diff", "--name-only", "--", "stdlib"], cwd=ROOT, capture_output=True, text=True).stdout.split()
    files = {}
    for name in names:
        if not name.endswith(".jai"):
            continue
        old = subprocess.run(["git", "show", f"HEAD:{name}"], cwd=ROOT, capture_output=True, text=True).stdout
        files[name] = (old, (ROOT / name).read_text())
    return files


def update(manifest: Manifest, names: list[str], generate: bool) -> int:
    from toolkit.download import fetch

    rows = [row for row in check(manifest) if row.behind and (not names or row.name in names)]
    if not rows:
        print("Nothing to update.")
        return 0
    for row in rows:
        update_pin(manifest, row, fetch)
        print(f"{row.name}: {row.current} -> {row.latest}", flush=True)
    failures = []
    modules: dict[str, list[str]] = {}
    for row in rows:
        fetch_source(Manifest(manifest.path, manifest.base), row.name)
        for module in modules_reading(row.name):
            modules.setdefault(module, []).append(row.name)
    if generate:
        failures = generate_modules(sorted(modules))
    owners = {}
    files = changed_declaration_files()
    for path in files:
        owners[path] = next((m for m in modules if f"/{m}/" in path or path.startswith(f"stdlib/{m}/")), "?")
    print()
    print(report([Change(row.name, row.current, row.latest) for row in rows], files, owners, failures))
    return 1 if failures else 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="every source with its pinned version")
    commands.add_parser("check", help="the sources with a newer upstream release")
    fetching = commands.add_parser("fetch", help="put the pinned sources in the cache")
    fetching.add_argument("names", nargs="*")
    updating = commands.add_parser("update", help="move sources to their newest release and regenerate")
    updating.add_argument("names", nargs="*")
    updating.add_argument("--no-generate", action="store_true", help="only move the pins")
    args = parser.parse_args(argv)
    manifest = Manifest()
    try:
        if args.command == "list":
            for name in manifest.names():
                pin = manifest.pin(name)
                where = (pin.get("archive") or {}).get("url") or pin.get("repository", "")
                print(f"{name}: {pin['revision']}  {where}")
            return 0
        if args.command == "check":
            rows = check(manifest)
            print(summary(rows))
            for row in rows:
                if row.note:
                    print(f"  not checked, {row.name}: {row.note}", file=sys.stderr)
            return 1 if any(row.behind for row in rows) else 0
        if args.command == "fetch":
            for name in args.names or manifest.names():
                print(f"{name}: {fetch_source(manifest, name)}", flush=True)
            return 0
        return update(manifest, args.names, not args.no_generate)
    except LookupError as error:
        print(error, file=sys.stderr)
        return 3


if __name__ == "__main__":
    sys.exit(main())
