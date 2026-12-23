#!/usr/bin/env python3
"""Copy the part of a browser compiler bundle that `jacket doc` reads into the `playground/` folder of a release archive.

    stage_playground.py --bundle DIR --output DIR

`DIR` of `--bundle` is what `build_scripting_wasm.py --release --output DIR` writes. The copy holds the files
`jacket doc` copies into every site (crates/jacket/src/doc/playground.rs): the five it requires and every file
`examples.json` lists. Prints the number of files and their size.
"""

import argparse
import json
from pathlib import Path
import shutil

REQUIRED = ("jai_wasm.wasm", "engine.mjs", "jaifmt-playground.jai", "examples.json", "THIRD_PARTY_RUST.txt")


def listed_files(bundle):
    """The paths of the bundle that are staged, in a fixed order."""
    names = list(REQUIRED)
    for name in REQUIRED:
        if not (bundle / name).is_file():
            raise SystemExit(f"{bundle} has no {name}; build it with tools/browser/build_scripting_wasm.py --release")
    index = json.loads((bundle / "examples.json").read_text(encoding="utf-8"))
    for entry in index["examples"]:
        for file in [*entry["files"], *entry.get("assets", [])]:
            path = f"{entry['name']}/{file}"
            parts = path.split("/")
            if "\\" in path or ":" in path or any(part in ("", ".", "..") for part in parts):
                raise SystemExit(f"examples.json lists an unsafe path {path!r}")
            if not (bundle / path).is_file():
                raise SystemExit(f"{bundle} has no {path}, which examples.json lists")
            names.append(path)
    return sorted(set(names))


def stage(bundle, output):
    """Replaces `output` with the staged files and returns their paths."""
    names = listed_files(bundle)
    shutil.rmtree(output, ignore_errors=True)
    for name in names:
        destination = output / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(bundle / name, destination)
    return names


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    names = stage(args.bundle, args.output)
    size = sum((args.output / name).stat().st_size for name in names)
    print(f"{args.output}: {len(names)} files, {size} bytes")


if __name__ == "__main__":
    main()
