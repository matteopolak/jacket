import tempfile
import unittest
from pathlib import Path

import pins


class Pins(unittest.TestCase):
    def test_the_workflows_match_the_manifest(self):
        self.assertEqual(pins.run(pins.ROOT, pins.load(), write=False), [])

    def test_sync_rewrites_only_the_pinned_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / ".github/workflows").mkdir(parents=True)
            (root / ".github/actions/a").mkdir(parents=True)
            workflow = root / ".github/workflows/w.yml"
            workflow.write_text(
                "node-version: '22'\nenv:\n  MESA_VERSION: 1.2.3\n", encoding="utf-8"
            )
            (root / ".github/actions/a/action.yml").write_text(
                "python-version: '3.1'\n", encoding="utf-8"
            )
            manifest = {name: "9" for name in pins.RULES}
            manifest["mesa"] = "9.9.9"
            manifest["node"] = "24"
            manifest["python"] = "3.14"
            problems = pins.run(root, manifest, write=False)
            self.assertTrue(any("`node` differs" in p for p in problems))
            self.assertTrue(any("no workflow mentions `ruff`" in p for p in problems))
            pins.run(root, manifest, write=True)
            self.assertEqual(
                workflow.read_text(encoding="utf-8"),
                "node-version: '24'\nenv:\n  MESA_VERSION: 9.9.9\n",
            )
            self.assertEqual(
                (root / ".github/actions/a/action.yml").read_text(encoding="utf-8"),
                "python-version: '3.14'\n",
            )

    def test_toml_python_pin_does_not_rewrite_tools_python(self):
        text = "python-version: '3.14'\nTOML_PYTHON_VERSION: '3.15.0'\npython-version: '${{ env.TOML_PYTHON_VERSION }}'\n"
        _, regex = pins.RULES['python_toml'][0]
        updated, count, changed = pins.rewrite(text, regex, '3.15.1')
        self.assertEqual((count, changed), (1, 1))
        self.assertIn("python-version: '3.14'", updated)
        self.assertIn("TOML_PYTHON_VERSION: '3.15.1'", updated)
        self.assertIn("python-version: '${{ env.TOML_PYTHON_VERSION }}'", updated)

    def test_the_xcode_pin_is_the_developer_directory_the_runners_install(self):
        self.assertEqual(
            pins.xcode.developer_dir(pins.load()["xcode"]),
            f"/Applications/Xcode_{pins.load()['xcode']}.app/Contents/Developer",
        )

    def test_llvm_forms_derive_from_the_one_pin(self):
        self.assertEqual(
            pins.llvm_env({"llvm": "31.4.1"}),
            {
                "LLVM_VERSION": "31.4.1",
                "LLVM_MAJOR": "31",
                "LLVM_SYS_PREFIX_VAR": "LLVM_SYS_314_PREFIX",
            },
        )

    def test_grpc_python_pin_does_not_rewrite_tools_python(self):
        text = "python-version: '3.14'\nGRPC_PEER_PYTHON: '3.14.3'\npython-version: '${{ env.GRPC_PEER_PYTHON }}'\n"
        _, regex = pins.RULES['python_grpc'][0]
        updated, count, changed = pins.rewrite(text, regex, '3.14.4')
        self.assertEqual((count, changed), (1, 1))
        self.assertIn("python-version: '3.14'", updated)
        self.assertIn("GRPC_PEER_PYTHON: '3.14.4'", updated)
        self.assertIn("python-version: '${{ env.GRPC_PEER_PYTHON }}'", updated)

    def test_the_full_llvm_version_is_spelled_out_in_pins_json_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / ".github").mkdir()
            (root / ".github/pins.json").write_text('{"llvm": "31.4.1"}', encoding="utf-8")
            (root / "tools/ci").mkdir(parents=True)
            (root / "tools/ci/a.sh").write_text("install llvm 31.4.1\n", encoding="utf-8")
            (root / "tools/ci/b.sh").write_text("version 31.4.10 and 131.4.1\n", encoding="utf-8")
            (root / "docs").mkdir()
            (root / "docs/c.md").write_text("LLVM 31 (31.4)\n", encoding="utf-8")
            self.assertEqual(
                pins.literal_llvm_versions(root, "31.4.1"), ["tools/ci/a.sh"]
            )

    def test_unknown_pins_are_reported(self):
        manifest = pins.load() | {"zig": "0.1"}
        self.assertTrue(
            any(
                "`zig` has no rule" in p
                for p in pins.run(pins.ROOT, manifest, write=False)
            )
        )


if __name__ == "__main__":
    unittest.main()
