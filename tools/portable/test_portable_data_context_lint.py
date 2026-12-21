"""Public import ownership and complete private lint coverage regressions."""

import ast
import unittest

import portable_data_context_lint as lint


class PortableDataContexts(unittest.TestCase):
    def test_a_failed_run_says_what_kept_it_from_passing(self):
        self.assertIn("exited 2", lint.why_incomplete(2, None))
        self.assertIn("no manifest", lint.why_incomplete(0, None))
        report = {"incomplete": True, "unvisited_files": ["a.jai"], "contexts": []}
        said = lint.why_incomplete(0, report)
        for part in ("incomplete", "a.jai", "no context"):
            self.assertIn(part, said)

    def test_files_a_profile_leaves_out_are_not_unexpectedly_unvisited(self):
        windows_only = lint.ROOT / "stdlib/Windows_Resources/api.jai"
        report = {"incomplete": False, "unvisited_files": [str(windows_only), "other.jai"], "contexts": []}
        self.assertEqual(lint.unexpected_unvisited(report, {windows_only}), ["other.jai"])
        said = lint.why_incomplete(0, report, {windows_only})
        self.assertIn("other.jai", said)
        self.assertNotIn("api.jai", said)

    def test_public_context_never_imports_internal_modules(self):
        source = lint.public_context_source()
        self.assertNotIn("internal/", source)
        for name in (
            "Ico_File",
            "Icon",
            "Simple_Package",
            "Subtitles",
            "Windows_Resources",
        ):
            self.assertIn(f'#import "{name}"', source)

    def test_every_owned_source_has_an_applicable_target_context(self):
        roots = []
        tree = ast.parse(
            (lint.ROOT / "tools/portable/portable_data/run.py").read_text(encoding="utf-8")
        )
        for node in tree.body:
            if isinstance(node, ast.Assign) and any(
                isinstance(target, ast.Name)
                and target.id in {"sources", "windows_sources"}
                for target in node.targets
            ):
                roots.extend(ast.literal_eval(node.value))
        owned = lint.owned_files([lint.ROOT / path for path in roots])
        required = set()
        for target_os, cpu in lint.PROFILES:
            library, fixtures = lint.profile_sources(owned, target_os)
            required.update(library + fixtures)
        self.assertEqual(required, set(owned))
        library, fixtures = lint.profile_sources(owned, "windows")
        for name in (
            "internal/resource-wire/tool-versions.jai",
            "Windows_Resources/manifest.jai",
            "Simple_Package/module.jai",
            "Subtitles/module.jai",
        ):
            self.assertIn(lint.ROOT / "stdlib" / name, library)
        self.assertIn(
            lint.ROOT / "stdlib/Windows_Resources/tests/discovery-windows.jai", fixtures
        )

    def test_portable_ico_producer_is_an_owned_golden_and_sdk_input(self):
        source = lint.ROOT / "stdlib/Ico_File/tests/gdi.jai"
        self.assertTrue(source.is_file())
        self.assertIn("\n//= exit 0\n", source.read_text(encoding="utf-8"))
        self.assertIn('args("$TEMP")', source.read_text(encoding="utf-8"))
        runner = ast.parse(
            (lint.ROOT / "tools/portable/portable_data/run.py").read_text(encoding="utf-8")
        )
        programs = next(
            ast.literal_eval(node.value)
            for node in runner.body
            if isinstance(node, ast.Assign)
            and any(
                isinstance(target, ast.Name) and target.id == "PROGRAMS"
                for target in node.targets
            )
        )
        self.assertEqual(programs["ico-gdi"], str(source.relative_to(lint.ROOT)))
        owned = lint.owned_files([source])
        for target_os, _ in lint.PROFILES:
            _, fixtures = lint.profile_sources(owned, target_os)
            self.assertIn(source, fixtures)

    def test_failed_or_unreported_bodies_do_not_establish_coverage(self):
        path = lint.ROOT / "stdlib/Windows_Resources/manifest.jai"
        report = {"contexts": [{"complete": False, "visited_files": [str(path)]}]}
        self.assertFalse(lint.complete_checked_paths(report, {path}))
        report["contexts"][0]["complete"] = True
        self.assertFalse(lint.complete_checked_paths(report, set()))
        self.assertEqual(lint.complete_checked_paths(report, {path}), {path})

    def test_missing_private_body_is_a_required_failure(self):
        path = lint.ROOT / "stdlib/internal/resource-wire/tool-versions.jai"
        with self.assertRaisesRegex(RuntimeError, "tool-versions"):
            lint.require_coverage({path}, set())


if __name__ == "__main__":
    unittest.main()
