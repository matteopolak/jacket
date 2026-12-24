#!/usr/bin/env python3
"""Check that the `.pb.cc` and `.pb.h` files beside the GameNetworkingSockets recipe are what protoc writes from the
`.proto` files of its default version, after the recipe's patches.

    python3 tools/bindings/check_gns_protos.py --protoc path/to/protoc            # compare
    python3 tools/bindings/check_gns_protos.py --protoc path/to/protoc --write    # write them anew

protoc must be of the release the `protobuf-lite` recipe builds, whose runtime the files ask for; its release
archives are at https://github.com/protocolbuffers/protobuf/releases. `--archive` names the recipe's source
archive; without it the archive is downloaded. Either way it must have the sha256 the recipe pins.

Exit status: 0 the files match or were written, 1 they differ, 2 the check could not run.
"""

import argparse
import hashlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
from pathlib import Path

RECIPES = Path(__file__).resolve().parent / "recipes"
NAME = "gamenetworkingsockets"
PROTOS = "src/common"
GENERATED = (".pb.cc", ".pb.h")


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    sys.exit(2)


def load(name: str) -> dict:
    return tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))


def protoc_version(release: str) -> str:
    """What `protoc --version` prints for a release of the `protobuf-lite` recipe.

    >>> protoc_version("21.12")
    'libprotoc 3.21.12'
    """
    return f"libprotoc 3.{release}"


def source(recipe: dict, archive: Path | None, folder: Path) -> Path:
    """The default version's source in `folder`, patched as jacket patches it."""
    version = recipe["default"]
    tag = recipe["source"]["tag"].format(version=version)
    if archive is None:
        archive = folder / "source.tar.gz"
        with urllib.request.urlopen(recipe["source"]["url"].format(tag=tag, version=version)) as response:
            archive.write_bytes(response.read())
    if hashlib.sha256(archive.read_bytes()).hexdigest() != recipe["versions"][version]:
        fail(f"{archive} is not the archive the {NAME} recipe pins for {version}")
    with tarfile.open(archive) as packed:
        packed.extractall(folder, filter="data")
    tree = folder / recipe["source"]["root"].format(tag=tag, version=version)
    for patch in recipe["source"].get("patches", []):
        subprocess.run(["git", "apply", str(RECIPES / NAME / patch)], cwd=tree, check=True)
    return tree


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--protoc", default=shutil.which("protoc"), help="protoc; the one on PATH when left out")
    parser.add_argument("--archive", type=Path, help="the recipe's source archive, to download nothing")
    parser.add_argument("--write", action="store_true", help="write the files instead of comparing them")
    args = parser.parse_args()
    if not args.protoc:
        fail("there is no protoc on PATH; name one with --protoc")
    protoc = str(Path(args.protoc).resolve())
    wanted = protoc_version(load("protobuf-lite")["default"])
    said = subprocess.run([protoc, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    if said != wanted:
        fail(f"{args.protoc} is `{said}`; the files are written by `{wanted}`")

    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        protos = source(load(NAME), args.archive, folder) / PROTOS
        out = folder / "generated"
        out.mkdir()
        names = sorted(path.name for path in protos.glob("*.proto"))
        subprocess.run([protoc, "-I.", f"--cpp_out={out}", *names], cwd=protos, check=True)
        beside = RECIPES / NAME
        written = {path.name: path.read_bytes() for path in out.iterdir()}
        kept = {path.name: path for path in beside.iterdir() if path.name.endswith(GENERATED)}
        if args.write:
            for name in kept.keys() - written.keys():
                kept[name].unlink()
            for name, text in written.items():
                (beside / name).write_bytes(text)
            return 0
        # A checkout on Windows may have turned the line ends.
        differ = sorted(name for name in written.keys() | kept.keys()
                        if name not in written or name not in kept
                        or written[name] != kept[name].read_bytes().replace(b"\r\n", b"\n"))
        for name in differ:
            print(f"{beside / name} is not what {wanted} writes; run again with --write", file=sys.stderr)
        return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main())
