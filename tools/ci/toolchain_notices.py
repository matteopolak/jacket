#!/usr/bin/env python3
"""Write the licences of the C and C++ libraries a release archive carries from its toolchain.

`libjaic_backend` links LLVM and zstd statically. Each licence is read from its upstream repository at a release tag and checked against
a recorded hash, into `<out>/<project>/`.

    python3 tools/ci/toolchain_notices.py --out jacket-linux-x64/licenses
"""

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.download import pinned_to
from toolkit.repo import ROOT

ZSTD_TAG = "v1.5.7"
# The file under `--out`, its address (`{llvm}` is the pinned LLVM version) and its sha256.
LICENSES = (
    (
        "llvm/LICENSE.TXT",
        "https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-{llvm}/llvm/LICENSE.TXT",
        "8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee",
    ),
    # LLVM's regular expressions (LLVMSupport) are Henry Spencer's, under terms of their own.
    (
        "llvm/COPYRIGHT.regex",
        "https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-{llvm}/llvm/lib/Support/COPYRIGHT.regex",
        "0424e57d4303164dc59a8509c20dae0518b853692e5c2b0e98b11816fdbc97c7",
    ),
    (
        "zstd/LICENSE",
        "https://raw.githubusercontent.com/facebook/zstd/" + ZSTD_TAG + "/LICENSE",
        "7055266497633c9025b777c78eb7235af13922117480ed5c674677adc381c9d8",
    ),
)


def names() -> list[str]:
    """The files `write` makes.

    >>> names()
    ['llvm/LICENSE.TXT', 'llvm/COPYRIGHT.regex', 'zstd/LICENSE']
    """
    return [name for name, _, _ in LICENSES]


def write(out: Path) -> None:
    """Put every licence in `out`; a text that is not the recorded one is an error."""
    llvm = json.loads((ROOT / ".github/pins.json").read_text(encoding="utf-8"))["llvm"]
    for name, address, sha256 in LICENSES:
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        pinned_to(address.format(llvm=llvm), sha256, path)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", type=Path, required=True)
    write(parser.parse_args().out)


if __name__ == "__main__":
    main()
