#!/usr/bin/env python3
"""Fetch pinned Khronos glTF fixtures. Pass --samples for the 1.1 GB sample models."""
import os
import shutil
import sys
import tarfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import archive, source



def fetch(samples=False):
    """Stage the validator's core test data and, with `samples`, the two core sample variants.
    The samples are a 1.1 GB download, so only the CI leg that tests them fetches them."""
    root = output_dir("gltf-conformance")
    suites = [("gltf-validator", "validator")]
    if samples:
        suites.append(("gltf-sample-assets", "samples"))
    for name, folder in suites:
        commit = source(name).commit
        target = root / folder
        stamp = target / ".complete"
        if stamp.exists() and stamp.read_text(encoding="utf-8") == commit:
            continue
        packed = archive(name)
        if target.exists():
            shutil.rmtree(target)
        target.mkdir(parents=True)
        with tarfile.open(packed) as tar:
            members = []
            for member in tar.getmembers():
                parts = member.name.split("/")[1:]
                selected = (len(parts) >= 4 and parts[0] == "Models" and parts[2] in ("glTF", "glTF-Binary")) if folder == "samples" else parts[:3] == ["test", "base", "data"]
                if selected:
                    # The platform's separator: a `\\?\` output folder (the canonical paths `jacket test`
                    # passes) does not treat `/` as one, so a member named with it cannot be listed there.
                    member.name = os.sep.join(parts)
                    members.append(member)
            tar.extractall(target, members=members, filter="data")
        stamp.write_text(commit, newline="\n", encoding="utf-8")
    return root


if __name__ == "__main__":
    print(fetch(samples="--samples" in sys.argv[1:]))
