"""How the binding tool's build reaches libclang; no compiler runs."""

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from developer_checks import build_developer_bindings as build
from toolkit import llvm


@unittest.skipIf(os.name == "nt", "the tool is built on macOS and Linux only")
class InPlace(unittest.TestCase):
    def test_a_mac_build_in_place_links_the_sdk_and_copies_nothing(self):
        with tempfile.TemporaryDirectory() as work:
            root, sdk = Path(work) / "root", Path(work) / "sdk"
            tool = root / "stdlib/internal/developer-tools/clang-bindings"
            tool.mkdir(parents=True)
            (sdk / "include/clang-c").mkdir(parents=True)
            (sdk / "include/clang-c/Index.h").write_text("", encoding="utf-8")
            (sdk / "lib/clang" / llvm.major()).mkdir(parents=True)
            # No licence file anywhere, as in an SDK of nixpkgs: nothing is taken from it.
            (sdk / "lib/libclang.dylib").write_bytes(b"not an image")
            with mock.patch.object(build, "ROOT", root), \
                    mock.patch.object(build.platform, "system", return_value="Darwin"), \
                    mock.patch.object(build.subprocess, "run") as ran:
                build.build(sdk, in_place=True)
            self.assertEqual((tool / "libclang.dylib").readlink(), sdk / "lib/libclang.dylib")
            self.assertIn("-Wl,-rpath," + str(sdk / "lib"), ran.call_args_list[0].args[0])


if __name__ == "__main__":
    unittest.main()
