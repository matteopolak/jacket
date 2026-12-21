#!/usr/bin/env python3
"""The upstream sources the generated bindings are read from: check them for newer releases, bump them, fetch them.

    python3 tools/bindings/sources.py list
    python3 tools/bindings/sources.py check
    python3 tools/bindings/sources.py fetch [SOURCE...]
    python3 tools/bindings/sources.py update [SOURCE...] [--no-generate]

`tools/bindings/sources.json` holds every upstream source the repository pins: its version, download address and
hashes, and how to find its newest release (a tag pattern, the head of a branch, or why it has none). No headers are
committed: `fetch` puts the pinned ones in the cache the generator reads (`.work/bindings`), and generating fetches
whatever is missing.

`check` reads the upstream repositories with `git ls-remote` and needs no build and no token. It prints each source
that is behind and exits 1 when there is one. `update` moves the named sources (all of them by default) to their newest
release (rewriting only its entry in `sources.json`), with no waiting period since headers are never run, fetches
them, regenerates the modules that read them and prints what changed: each source's old and new version, the declaration files that changed with the declarations
added, removed and changed in each (names, not diffs), and any module that failed to generate. Docs:
docs/maintainers/tools/native-bindings.md#header-sources.

Exit status: 0 current (or done), 1 a source is behind (`check`) or a module failed (`update`), 3 an upstream could not be read.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
import zipfile
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from toolkit.upstream import Manifest, pin_of

CACHE = ROOT / ".work/bindings"
RAW = "https://raw.githubusercontent.com/{repository}/{revision}/{path}"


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
    done = subprocess.run(["git", "ls-remote", *options, url, *patterns], capture_output=True, text=True, timeout=120, encoding="utf-8")
    if done.returncode:
        raise LookupError(f"{url}: {done.stderr.strip() or 'git ls-remote failed'}")
    lines = [line.split("\t") for line in done.stdout.splitlines() if "\t" in line]
    return [ref.removeprefix("refs/tags/") if request == "tags" else sha for sha, ref in lines]


def check(manifest: Manifest, lookup=git_lookup) -> list[Row]:
    """One row for each source: its pinned revision, the newest release and whether the pin is behind it."""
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


def archive_member(data: bytes, root: str, path: str) -> bytes:
    """The file `path` of the archive `data` (a tar of any compression, or a zip) under its folder `root`."""
    if data[:2] == b"PK":
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            return archive.read(f"{root}/{path}")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:*") as archive:
        member = archive.extractfile(f"{root}/{path}")
        if member is None:
            raise ValueError(f"{root}/{path} is not a file of the archive")
        return member.read()


def update_pin(manifest: Manifest, row: Row, download) -> None:
    """Moves the pin of `row`'s source to its newest release in `sources.json`: the revision, the hash of the
    archive (its address and folder follow the revision) and the hash of each file, read from the archive when
    there is one and else from the new revision of the repository. Nothing else in the file changes."""
    if not row.behind:
        raise ValueError(f"{row.name} is not behind its newest release")
    entry = manifest.entry(row.name)
    new = row.latest
    current, moved = pin_of(entry), pin_of({**entry, "revision": new})
    swaps = {}
    data = None
    archive = entry.get("archive")
    if archive:
        if moved["archive"]["url"] == current["archive"]["url"]:
            raise ValueError(f"{row.name}: the archive address does not name the revision; make it a template")
        data = download(moved["archive"]["url"])
        swaps[archive["sha256"]] = hashlib.sha256(data).hexdigest()
    for path, digest in (entry.get("files") or {}).items():
        content = (archive_member(data, moved["archive"]["root"], path) if data is not None else
                   download(RAW.format(repository=entry["repository"], revision=new, path=path)))
        swaps[digest] = hashlib.sha256(content).hexdigest()

    file = manifest.path
    lines = file.read_text(encoding="utf-8").split("\n")
    start, end = entry_span(lines, ["sources", row.name])
    for index in range(start, end + 1):
        line = re.sub(r'("revision"\s*:\s*)"[^"]*"', lambda found: f'{found[1]}{json.dumps(new)}', lines[index])
        for was, now in swaps.items():
            line = line.replace(was, now)
        lines[index] = line
    file.write_text("\n".join(lines), encoding="utf-8")
    manifest.data = json.loads(file.read_text(encoding="utf-8"))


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
    from native_libs.build_native_libs import fetch

    pin = manifest.pin(name)
    if "archive" not in pin and "files" not in pin:
        return "fetched by the generator"
    archive = pin.get("archive")
    if archive and "root" not in archive:
        # A package the generator reads in place (the Windows metadata), not a tree of headers.
        from toolkit.download import pinned

        return str(pinned(archive["url"], archive["sha256"], f"pinned/{archive['sha256']}"))
    return str(fetch(pin, cache_folder(name)))


def modules_reading(name: str) -> list[str]:
    sys.path.insert(0, str(ROOT / "tools/bindings/generator"))
    import generate

    # A part of the GL declarations is generated by the module that merges it.
    return sorted({"GL" if module in generate.GL_PARTS else module
                   for module, names in generate.MODULES.items() if name in names})


def build_generator_tools() -> None:
    """Builds what `generate.py` runs: the release `jaic`, and `jaifmt` (a Jai program, built by that `jaic`)."""
    import importlib.util

    from toolkit.repo import cargo_binary

    # dev.py imports its sibling build_slot.py, so its folder is searched too.
    sys.path.insert(0, str(ROOT / "tools/dev"))
    spec = importlib.util.spec_from_file_location("jacket_dev", ROOT / "tools/dev/dev.py")
    dev = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(dev)

    jaic = cargo_binary("jaic", "release")
    if not jaic.is_file():
        built = subprocess.run([str(ROOT / "tools/dev/cargo-slot"), "build", "--release", "-p", "jaic-cli"], cwd=ROOT)
        if built.returncode:
            sys.exit("could not build jaic")
    if not dev.rebuild_jaifmt(jaic, quiet=True):
        sys.exit("could not build jaifmt with jaic")


def generate_modules(modules: list[str]) -> list[tuple[str, str]]:
    build_generator_tools()
    failures = []
    for module in modules:
        done = subprocess.run([sys.executable, str(ROOT / "tools/bindings/generator/generate.py"), "--module", module],
                              cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
        if done.returncode:
            failures.append((module, (done.stderr or done.stdout).strip().splitlines()[-1]))
    return failures


def changed_declaration_files() -> dict[str, tuple[str, str]]:
    names = subprocess.run(["git", "diff", "--name-only", "--", "stdlib"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout.split()
    files = {}
    for name in names:
        if not name.endswith(".jai"):
            continue
        old = subprocess.run(["git", "show", f"HEAD:{name}"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
        files[name] = (old, (ROOT / name).read_text(encoding="utf-8"))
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
        fetch_source(Manifest(manifest.path), row.name)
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
