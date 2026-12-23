"""The Nix package builds from a set of the repository's files (nix/toolchain.nix): every file a crate embeds in
what it builds has to be in that set, or `nix build` fails to compile it."""

import os
import re
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

EMBEDS = re.compile(r'include_(?:str|bytes)!\(\s*(?:concat!\(\s*)?"(\.\./[^"]+)"')


def packaged() -> list[str]:
    """The files and folders the package's `fileset` names whole."""
    text = (ROOT / "nix/toolchain.nix").read_text(encoding="utf-8")
    block = text[text.index("fileset = lib.fileset.unions ["):]
    return re.findall(r"^ +\.\./([\w./-]+)$", block[:block.index("];")], re.M)


class Embedded(unittest.TestCase):
    def test_every_file_a_crate_embeds_is_in_the_package_s_sources(self):
        listed = subprocess.check_output(["git", "ls-files", "crates/*/src/*.rs"], cwd=ROOT, text=True,
                                         encoding="utf-8").splitlines()
        roots = packaged()
        self.assertIn("crates", roots)
        missing = []
        for file in listed:
            # A unit test module is last in its file, and the package builds none.
            built = (ROOT / file).read_text(encoding="utf-8").split("\n#[cfg(test)]\nmod tests {")[0]
            for match in EMBEDS.finditer(built):
                # A `concat!` names a folder, and a file in it.
                named = os.path.normpath(os.path.join(os.path.dirname(file), match[1])).replace(os.sep, "/")
                if not any(named == root or named.startswith(root + "/") for root in roots):
                    missing.append(f"{file} embeds {named}")
        # `bad.jai` of each lint rule comes in by a filter over tests/lint.
        self.assertEqual([line for line in missing if not line.endswith(" embeds tests/lint")], [])


if __name__ == "__main__":
    unittest.main()
