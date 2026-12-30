import contextlib
import io
import json
import re
import tomllib
import zipfile
import tempfile
from unittest import mock
import unittest
from pathlib import Path

import release_smoke as smoke
from toolkit import github
from toolkit.fake_github import paged
from toolkit.repo import ROOT


class Sums(unittest.TestCase):
    def test_sha256sum_lines_are_read_by_asset_name(self):
        text = f"{'a' * 64}  jacket-linux-x64.tar.gz\n{'B' * 64} *jacket-windows-x64.zip\nnot a line\n"
        self.assertEqual(
            smoke.parse_sums(text),
            {"jacket-linux-x64.tar.gz": "a" * 64, "jacket-windows-x64.zip": "b" * 64},
        )


class Names(unittest.TestCase):
    def test_archive_names_follow_the_platform(self):
        self.assertEqual(smoke.asset_name("windows-arm64"), "jacket-windows-arm64.zip")
        self.assertEqual(smoke.asset_name("macos-x64"), "jacket-macos-x64.tar.gz")


class ShippedNotices(unittest.TestCase):
    def test_each_recipe_names_its_licences_and_gathered_notices(self):
        self.assertEqual(smoke.notice_names("lz4"), ["lib-LICENSE"])
        self.assertIn("THIRD-PARTY-NOTICES.txt", smoke.notice_names("sdl3"))
        self.assertIn("src-hidapi-LICENSE.txt", smoke.notice_names("sdl3"))
        self.assertIn("THIRD-PARTY-RUST.txt", smoke.notice_names("webgpu"))

    def test_an_absent_or_empty_licence_is_reported(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            for recipe in smoke.recipe_tests.names():
                shipped_for = "macos-arm64" if recipe == "metal" else "linux-x64"
                folder = root / "bindings" / shipped_for / "Extensions" / "Bindings" / smoke.module_name(recipe)
                folder.mkdir(parents=True)
                for name in ["module.jai", *smoke.notice_names(recipe)]:
                    (folder / name).write_text("x", encoding="utf-8")
            self.assertEqual(smoke.missing_notices(root, "linux-x64"), [])
            licence = root / "bindings" / "linux-x64" / "Extensions" / "Bindings" / "LZ4" / "lib-LICENSE"
            licence.write_text("", encoding="utf-8")
            self.assertEqual(smoke.missing_notices(root, "linux-x64"), [str(licence.relative_to(root))])

    def test_a_library_that_does_not_build_for_the_platform_is_not_looked_for(self):
        with tempfile.TemporaryDirectory() as work:
            for platform, expected in (("windows-x64", False), ("linux-x64", True)):
                absent = smoke.missing_notices(Path(work), platform)
                self.assertEqual(any("Mimalloc" in name for name in absent), expected, platform)

    def test_a_library_of_the_system_is_looked_for_in_every_platforms_folder(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            below = Path("bindings", "ios-arm64", "Extensions", "Bindings", "Metal")
            absent = [name for name in smoke.missing_notices(root, "linux-x64") if "Metal" in name]
            self.assertEqual(len(absent), 2)
            (root / below).mkdir(parents=True)
            (root / below / "module.jai").write_text("x", encoding="utf-8")
            absent = [name for name in smoke.missing_notices(root, "linux-x64") if "Metal" in name]
            self.assertEqual(absent, [str(below / "LICENSE.txt")])


class ShippedTargets(unittest.TestCase):
    def test_a_system_library_is_checked_for_the_targets_a_release_fills(self):
        source = (ROOT / "crates/jacket/src/recipe/target.rs").read_text(encoding="utf-8")
        table = source[source.index("fn targets(system: System)"):].split(".iter()")[0]
        filled = {name.lower(): re.findall(r'"([^"]+)"', triples)
                  for name, triples in re.findall(r"System::(\w+) => &\[(.*?)\]", table, re.DOTALL)}
        of_system = [recipe for name in smoke.recipe_tests.names()
                     if (recipe := smoke.recipe_tests.load(name)).of_system]
        self.assertTrue(of_system)
        for recipe in of_system:
            # The recipe tests name an OS version and Apple's `arm64`; `targets` names neither.
            checked = {re.sub(r"[\d.]+$", "", target).replace("arm64-", "aarch64-")
                       for target in smoke.released(recipe).targets}
            expected = {target for system in recipe.systems for target in filled[system]}
            self.assertEqual(checked, expected, recipe.name)


class ArchiveLicences(unittest.TestCase):
    def test_the_toolchain_and_playground_licences_are_required(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            self.assertEqual(
                smoke.missing_licences(root),
                ["licenses/llvm/LICENSE.TXT", "licenses/llvm/COPYRIGHT.regex", "licenses/zstd/LICENSE", "playground/THIRD_PARTY_RUST.txt"],
            )
            for name in smoke.missing_licences(root):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("x", encoding="utf-8")
            self.assertEqual(smoke.missing_licences(root), [])


class Frameworks(unittest.TestCase):
    OTOOL = """Load command 12
          cmd LC_LOAD_DYLIB
         name /usr/lib/libSystem.B.dylib (offset 24)
Load command 13
          cmd LC_RPATH
      cmdsize 40
         path /System/Library/Frameworks (offset 12)
"""

    def test_each_failing_program_of_the_shipped_libraries_is_named(self):
        def test_program(jacket, project, environment, recipe, program, synced):
            if program.stem != "second":
                raise smoke.recipe_tests.Failed(f"{program.stem} does not run")

        recipe = mock.Mock(tested_on=lambda target: True)
        programs = {"one": [Path("first.jai"), Path("second.jai")], "two": [Path("third.jai")]}

        with (mock.patch.object(smoke, "missing_notices", return_value=[]),
              mock.patch.object(smoke, "released", side_effect=lambda recipe: recipe),
              mock.patch.object(smoke.recipe_tests, "names", return_value=list(programs)),
              mock.patch.object(smoke.recipe_tests, "load", return_value=recipe),
              mock.patch.object(smoke.recipe_tests, "programs", side_effect=programs.get),
              mock.patch.object(smoke.recipe_tests, "test_program", side_effect=test_program),
              tempfile.TemporaryDirectory() as folder,
              contextlib.redirect_stdout(io.StringIO()) as printed):
            with self.assertRaisesRegex(SystemExit, "first.jai, third.jai"):
                smoke.shipped(Path(folder))
        self.assertIn("third does not run", printed.getvalue())
        self.assertIn("second.jai: ok", printed.getvalue())

    def test_the_dll_of_every_library_its_project_publishes_is_known(self):
        published = [f"lib{path.stem}.dll" for path in sorted((ROOT / "tools/bindings/recipes").glob("*.toml"))
                     if "prebuilt" in tomllib.loads(path.read_text(encoding="utf-8")).get("build", {})]

        self.assertTrue(published)
        for name in published:
            self.assertIn(name, smoke.UPSTREAM_BUILT)

    def test_the_rpaths_are_read_from_otools_load_commands(self):
        self.assertEqual(smoke.rpaths(self.OTOOL), ["/System/Library/Frameworks"])
        self.assertEqual(smoke.rpaths("cmd LC_LOAD_DYLIB\n name /x (offset 24)\n"), [])


class Published(unittest.TestCase):
    def test_a_successful_publish_job_means_a_release_exists(self):
        jobs = [
            {"name": "build (linux-x64)", "conclusion": "success"},
            {"name": "publish", "conclusion": "success"},
        ]
        self.assertTrue(smoke.run_published(jobs))

    def test_a_run_whose_publish_was_skipped_has_no_release(self):
        # A forced tag update: the build jobs ran, `publish` did not.
        jobs = [
            {"name": "build (linux-x64)", "conclusion": "success"},
            {"name": "publish", "conclusion": "skipped"},
        ]
        self.assertFalse(smoke.run_published(jobs))
        self.assertFalse(smoke.run_published([]))

    def test_a_publish_job_is_found_on_any_page(self):
        jobs = [{"name": f"build {i}", "conclusion": "success"} for i in range(40)]
        jobs.append({"name": "publish", "conclusion": "success"})
        with mock.patch.object(github, "get", side_effect=paged(jobs)):
            self.assertTrue(smoke.release_published("7"))


class Metal(unittest.TestCase):
    def test_every_apple_target_needs_the_declarations_and_the_licence(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for target in smoke.METAL_TARGETS:
                module = root / "bindings" / target / "Extensions/Bindings/Metal"
                module.mkdir(parents=True)
                for name in smoke.METAL_FILES:
                    (module / name).write_text("x", encoding="utf-8")
            self.assertEqual(smoke.missing_metal(root), [])
            (root / "bindings/ios-arm64/Extensions/Bindings/Metal/LICENSE.txt").unlink()
            self.assertEqual(smoke.missing_metal(root),
                             ["bindings/ios-arm64/Extensions/Bindings/Metal/LICENSE.txt"])


class VsixPins(unittest.TestCase):
    ARCHIVES = {"jacket-linux-x64.tar.gz": "a" * 64, "jacket-windows-x64.zip": "b" * 64}

    def check(self, pinned: dict) -> None:
        with tempfile.TemporaryDirectory() as work:
            dest = Path(work)
            sums = "".join(f"{digest}  {name}\n" for name, digest in self.ARCHIVES.items())
            (dest / "SHA256SUMS").write_text(sums, encoding="utf-8")
            path = dest / "jacket-vscode-1.0.0.vsix"
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("extension/package.json", json.dumps({"version": "1.0.0"}))
                z.writestr("extension/dist/extension.cjs", "")
                z.writestr("extension/syntaxes/jai.tmLanguage.json", "{}")
                z.writestr("extension/language-configuration.json", "{}")
                z.writestr("extension/toolchain-manifest.json", json.dumps({"version": "1.0.0", "sha256": pinned}))
            with mock.patch.object(smoke, "verified", return_value=path):
                smoke.vsix("v1.0.0", dest)

    def test_the_manifest_must_pin_the_release_s_archives(self):
        self.check(self.ARCHIVES)
        for wrong in ({}, {"jacket-linux-x64.tar.gz": "a" * 64}, dict(self.ARCHIVES, **{"jacket-windows-x64.zip": "c" * 64})):
            with self.subTest(wrong=wrong), self.assertRaises(SystemExit):
                self.check(wrong)


if __name__ == "__main__":
    unittest.main()
