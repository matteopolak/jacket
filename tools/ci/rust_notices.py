#!/usr/bin/env python3
"""Write the licenses of the Rust crates linked into the shipped tools, for a release archive.

Starting from the tools an archive ships (`jacket`, `jaic`, `jailint`, `jai-language-server`,
`jaic-backend`), it follows normal dependencies in `cargo metadata`, reads the license files that
each crate carries, and writes one text with each distinct license text once, followed by the crates
it covers. A crate that carries no license file is listed with its declared license expression.

    python3 tools/ci/rust_notices.py --output jacket-linux-x64/THIRD_PARTY_RUST.txt

The browser release ships the compiler as WebAssembly, so it asks for that crate graph instead:

    python3 tools/ci/rust_notices.py --roots jai-wasm --filter-platform wasm32-unknown-unknown \\
        --subject "the jacket browser compiler" --output stage/THIRD_PARTY_RUST.txt

Run it after the build, so the crate sources are in the Cargo registry. `--check` only verifies that
every crate has a declared license.
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

from toolkit.repo import ROOT

TOOLS = ("jacket", "jaic", "jailint", "jai-language-server", "jaic-backend")
LICENSE_FILE = re.compile(r"(?i)^(licen[sc]e|copying|unlicen[sc]e|notice)([-_. ].*)?$")


def shipped_crates(metadata, roots=TOOLS):
    """The packages reachable from `roots` through normal dependencies, without the roots' own
    workspace crates, sorted by name and version.

    >>> metadata = {
    ...     "packages": [
    ...         {"id": "a", "name": "tool", "version": "1", "source": None},
    ...         {"id": "b", "name": "dep", "version": "2", "source": "registry+x"},
    ...         {"id": "c", "name": "build_only", "version": "3", "source": "registry+x"},
    ...     ],
    ...     "resolve": {"nodes": [
    ...         {"id": "a", "deps": [
    ...             {"pkg": "b", "dep_kinds": [{"kind": None}]},
    ...             {"pkg": "c", "dep_kinds": [{"kind": "build"}]},
    ...         ]},
    ...         {"id": "b", "deps": []},
    ...         {"id": "c", "deps": []},
    ...     ]},
    ... }
    >>> [p["name"] for p in shipped_crates(metadata, ("tool",))]
    ['dep']
    """
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] in roots]
    seen = set(todo)
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            if dep["pkg"] in seen or not any(
                k["kind"] is None for k in dep["dep_kinds"]
            ):
                continue
            seen.add(dep["pkg"])
            todo.append(dep["pkg"])
    found = [packages[i] for i in seen if packages[i].get("source")]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def license_files(package):
    """The license files in a crate's top folder, by name."""
    folder = Path(package["manifest_path"]).parent
    return sorted(
        f for f in folder.iterdir() if f.is_file() and LICENSE_FILE.match(f.name)
    )


def render(packages, subject="the jacket tools"):
    """The notices text for `packages` (dicts as in `cargo metadata`), each distinct text once."""
    groups = {}
    bare = []
    for package in packages:
        files = license_files(package)
        if not files:
            bare.append(package)
        for file in files:
            text = file.read_text(encoding="utf-8", errors="replace").strip()
            key = hashlib.sha256(text.encode()).hexdigest()
            groups.setdefault(key, (text, []))[1].append(package)
    out = [f"Rust crates linked into {subject}, and their licenses.", ""]
    for text, users in sorted(groups.values(), key=lambda g: (g[1][0]["name"], g[0])):
        out.append("=" * 78)
        out.append(
            "Used by: " + ", ".join(f"{p['name']} {p['version']}" for p in users)
        )
        out.append("=" * 78)
        out.append(text)
        out.append("")
    if bare:
        out.append("=" * 78)
        out.append(
            "Crates that carry no license file; the license is the one they declare:"
        )
        out.append("=" * 78)
        for p in bare:
            out.append(
                f"{p['name']} {p['version']}: {p.get('license') or p.get('license_file') or 'none declared'}"
            )
        out.append("")
    return "\n".join(out)


def undeclared(packages):
    """The packages that declare no license and carry no license file."""
    return [p for p in packages if not p.get("license") and not license_files(p)]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--output", type=Path, help="where to write the notices")
    parser.add_argument(
        "--check",
        action="store_true",
        help="only fail when a crate declares no license",
    )
    parser.add_argument("--manifest-path", type=Path, default=ROOT / "Cargo.toml")
    parser.add_argument(
        "--roots", nargs="+", default=list(TOOLS), help="workspace crates to start from"
    )
    parser.add_argument(
        "--filter-platform", help="only dependencies built for this target triple"
    )
    parser.add_argument(
        "--subject",
        default="the jacket tools",
        help="what the crates are linked into, for the heading",
    )
    args = parser.parse_args()
    command = [
        "cargo",
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--manifest-path",
        str(args.manifest_path),
    ]
    if args.filter_platform:
        command += ["--filter-platform", args.filter_platform]
    metadata = json.loads(subprocess.check_output(command))
    packages = shipped_crates(metadata, tuple(args.roots))
    if not packages:
        sys.exit(f"no crates found below {', '.join(args.roots)}")
    missing = undeclared(packages)
    if missing:
        print(
            "no license declared: "
            + ", ".join(f"{p['name']} {p['version']}" for p in missing),
            file=sys.stderr,
        )
        sys.exit(1)
    if not args.check:
        if not args.output:
            parser.error("--output is required without --check")
        args.output.write_text(render(packages, args.subject), encoding="utf-8")
        print(f"{len(packages)} crates, {args.output}")


if __name__ == "__main__":
    main()
