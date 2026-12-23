#!/usr/bin/env python3
"""Write the licenses of the Rust crates linked into the shipped tools, for a release archive.

Starting from the packages of the tools an archive ships (`jacket`, `jaic-cli` for `jaic`, `jailint`,
`jai-language-server` and `jaic-backend`), it follows normal dependencies in `cargo metadata`, reads the license files that
each crate carries, and writes one text with each distinct license text once, followed by the crates
it covers. A crate that carries no license file and offers Apache-2.0 gets the toolchain's copy of that
text; any other such crate fails the run, since the release would ship it without its terms.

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

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

TOOLS = ("jacket", "jaic-cli", "jailint", "jai-language-server", "jaic-backend")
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
    """The license files of a crate, by path: those in its top folder, and those beside sources it vendors,
    as `libmimalloc-sys` does mimalloc's."""
    folder = Path(package["manifest_path"]).parent
    return sorted(
        f
        for f in folder.rglob("*")
        if f.is_file() and LICENSE_FILE.match(f.name) and (f.parent == folder or f.suffix in ("", ".txt", ".TXT", ".md"))
    )


def offers_apache(package):
    """Whether Apache-2.0 alone satisfies the declared license.

    >>> offers_apache({"license": "MIT OR Apache-2.0"}), offers_apache({"license": "Apache-2.0 AND MIT"})
    (True, False)
    """
    declared = package.get("license") or ""
    return "Apache-2.0" in declared and " AND " not in declared


def textless(packages):
    """The packages that carry no license file and whose text the toolchain cannot supply."""
    return [p for p in packages if not license_files(p) and not offers_apache(p)]


def standard_library(sysroot, version):
    """The entry of the standard library, which every binary links: its texts come from the toolchain's `rustc`
    component. It and the crates built into it offer Apache-2.0; `core` also holds Unicode's data."""
    folder = sysroot / "share/doc/rust/licenses"
    texts = [folder / name for name in ("Apache-2.0.txt", "Unicode-3.0.txt")]
    missing = [str(path) for path in texts if not path.is_file()]
    if missing:
        sys.exit(f"the toolchain lacks {', '.join(missing)}; reinstall it with `rustup toolchain install`")
    return ("Rust standard library", version, [path.read_text(encoding="utf-8") for path in texts], None)


def toolchain():
    """The sysroot and release of the `rustc` that built the tools."""
    said = subprocess.check_output(["rustc", "--print", "sysroot"], encoding="utf-8", cwd=ROOT).strip()
    version = subprocess.check_output(["rustc", "--version"], encoding="utf-8", cwd=ROOT).split()[1]
    return Path(said), version


def render(packages, subject="the jacket tools", standard=None):
    """The notices text for `packages` (dicts as in `cargo metadata`) and the standard library's entry, each
    distinct text once."""
    entries = [standard] if standard else []
    for package in packages:
        texts = [
            f.read_text(encoding="utf-8", errors="replace") for f in license_files(package)
        ]
        if not texts and standard and offers_apache(package):
            texts = standard[2][:1]
        declared = package.get("license") or package.get("license_file")
        entries.append((package["name"], package["version"], texts, declared))
    return render_texts(entries, subject)


def render_texts(entries, subject):
    """The notices text for `entries`, tuples of (name, version, license file texts, declared
    license), each distinct text once, then the crates that carry no text.

    >>> text = render_texts([("a", "1", ["MIT text"], "MIT"), ("b", "2", ["MIT text "], None),
    ...                      ("c", "3", [], "Zlib")], "x")
    >>> text.count("MIT text"), "Used by: a 1, b 2" in text, "c 3: Zlib" in text
    (1, True, True)
    """
    groups = {}
    bare = []
    for name, version, texts, declared in entries:
        if not texts:
            bare.append((name, version, declared))
        for text in texts:
            text = text.strip()
            key = hashlib.sha256(text.encode()).hexdigest()
            groups.setdefault(key, (text, []))[1].append(f"{name} {version}")
    out = [f"Rust crates linked into {subject}, and their licenses.", ""]
    for text, users in sorted(groups.values(), key=lambda g: (g[1][0], g[0])):
        out.append("=" * 78)
        out.append("Used by: " + ", ".join(users))
        out.append("=" * 78)
        out.append(text)
        out.append("")
    if bare:
        out.append("=" * 78)
        out.append(
            "Crates that carry no license file; the license is the one they declare:"
        )
        out.append("=" * 78)
        for name, version, declared in bare:
            out.append(f"{name} {version}: {declared or 'none declared'}")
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
    lacking = textless(packages)
    if lacking:
        sys.exit("no license text for " + ", ".join(f"{p['name']} {p['version']} ({p['license']})" for p in lacking))
    if not args.check:
        if not args.output:
            parser.error("--output is required without --check")
        args.output.write_text(render(packages, args.subject, standard_library(*toolchain())), encoding="utf-8")
        print(f"{len(packages)} crates, {args.output}")


if __name__ == "__main__":
    main()
