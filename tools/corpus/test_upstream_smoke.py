import json
import struct
import tempfile
import unittest
from pathlib import Path

import upstream_smoke as smoke
from corpus import upstream_manifest
PLATFORMS = {"linux-x64", "linux-arm64", "macos-arm64", "macos-x64", "windows-x64", "windows-arm64"}


def checks():
    return upstream_manifest.smoke_checks(smoke.CHECKS)


class LinkProjects(unittest.TestCase):
    def test_a_project_is_junctioned_where_windows_refuses_the_link(self):
        import errno
        from unittest import mock

        import fetch_upstreams

        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            (base / "upstream/dep").mkdir(parents=True)
            (base / "upstream/dep/a.jai").write_text("a", encoding="utf-8")
            (base / "work").mkdir()
            error = OSError(errno.EPERM, "privilege")
            error.winerror = fetch_upstreams.ERROR_PRIVILEGE_NOT_HELD
            with (
                mock.patch.object(smoke, "UPSTREAM", base / "upstream"),
                mock.patch.object(Path, "symlink_to", side_effect=error),
                mock.patch.object(fetch_upstreams, "make_junction") as junction,
            ):
                smoke.link_projects(base / "work", ["dep"])
            junction.assert_called_once_with(base / "work/dep", base / "upstream/dep")


class CheckFile(unittest.TestCase):
    def test_ids_are_unique(self):
        ids = [c["id"] for c in checks()]
        self.assertEqual(len(ids), len(set(ids)))

    def test_every_check_has_steps_or_a_skip_for_every_platform(self):
        for c in checks():
            with self.subTest(c["id"]):
                if not c["steps"]:
                    self.assertIn("*", c.get("skip", {}), "a check without steps is a documented skip")
                    self.assertGreater(len(c["skip"]["*"]), 20, "say why")

    def test_platform_names_are_known(self):
        for c in checks():
            with self.subTest(c["id"]):
                names = set(c.get("only", [])) | (set(c.get("skip", {})) - {"*"})
                for step in c["steps"]:
                    names |= set(step.get("only", []))
                self.assertLessEqual(names, PLATFORMS)

    def test_a_limited_check_says_why(self):
        for c in checks():
            if "only" in c:
                self.assertTrue(c.get("only_reason"), c["id"])

    def test_projects_exist_in_the_manifest(self):
        pinned = {p["repository"].replace("/", "--", 1) for p in json.loads((smoke.ROOT / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]}
        for c in checks():
            for name in [c["project"], *c.get("copy", []), *c.get("link", [])]:
                with self.subTest(c["id"], name=name):
                    self.assertTrue(name == "_modules" or name in pinned, name)

    def test_step_kinds_are_implemented(self):
        for c in checks():
            for step in c["steps"]:
                self.assertIn(step.get("kind", "run"), set(smoke.STEPS) | {"jaic"}, c["id"])


class SetupEdits(unittest.TestCase):
    def test_an_edit_changes_the_projects_scratch_copy(self):
        check = {"project": "dep", "setup": [{"edit": "a.jai", "replace": "using b", "with": "using #as b"}]}
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            (work / "dep").mkdir()
            (work / "dep/a.jai").write_bytes(b"using b: B;\r\n")
            smoke.apply_setup(check, work)
            self.assertEqual((work / "dep/a.jai").read_bytes(), b"using #as b: B;\r\n")

    def test_recorded_entries_are_edits(self):
        for c in checks():
            for step in c.get("setup", []):
                with self.subTest(c["id"]):
                    self.assertIsInstance(step, dict)


class SkipReason(unittest.TestCase):
    def test_only_and_skip(self):
        check = {"only": ["linux-x64"], "only_reason": "r", "skip": {"linux-x64": "no"}}
        self.assertEqual(smoke.skip_reason(check, "linux-x64"), "no")
        self.assertEqual(smoke.skip_reason({"only": ["linux-x64"], "only_reason": "r"}, "macos-arm64"), "r")
        self.assertIsNone(smoke.skip_reason({"only": ["linux-x64"]}, "linux-x64"))
        self.assertEqual(smoke.skip_reason({"skip": {"*": "everywhere"}}, "windows-x64"), "everywhere")


class ExpectedFailure(unittest.TestCase):
    check = {"id": "c", "expected_failure": {"reason": "why", "output_contains": "lacks 'x'"}}

    def test_matching_failure_is_xfail(self):
        self.assertEqual(smoke.judge(self.check, "linux-x64", "t: output lacks 'x'\ntail"), ("xfail", "why"))

    def test_a_changed_failure_fails(self):
        status, note = smoke.judge(self.check, "linux-x64", "t: exit 1, expected 0\ntail")
        self.assertEqual(status, "FAIL")
        self.assertIn("differently", note)

    def test_passing_is_xpass(self):
        status, note = smoke.judge(self.check, "linux-x64", None)
        self.assertEqual(status, "XPASS")
        self.assertIn("remove", note)

    def test_without_an_entry_pass_and_fail_are_unchanged(self):
        self.assertEqual(smoke.judge({"id": "c"}, "linux-x64", None), ("pass", ""))
        self.assertEqual(smoke.judge({"id": "c"}, "linux-x64", "boom\nmore"), ("FAIL", "boom"))

    def test_an_entry_can_be_per_platform(self):
        check = {"id": "c", "expected_failure": {"linux-x64": self.check["expected_failure"]}}
        self.assertEqual(smoke.judge(check, "linux-x64", "output lacks 'x'")[0], "xfail")
        self.assertEqual(smoke.judge(check, "windows-x64", "output lacks 'x'")[0], "FAIL")
        self.assertEqual(smoke.judge(check, "windows-x64", None)[0], "pass")

    def test_recorded_entries_name_a_reason_and_the_output(self):
        for c in checks():
            for plat in PLATFORMS:
                found = smoke.expected_failure(c, plat)
                if found:
                    with self.subTest(c["id"], plat=plat):
                        self.assertGreater(len(found["reason"]), 20)
                        self.assertTrue(found["output_contains"])


class Output(unittest.TestCase):
    def test_contains_ordered_and_absent(self):
        smoke.check_output("a b c", {"contains": ["b"], "ordered": ["a", "c"], "not_contains": ["z"]}, "t")
        with self.assertRaises(smoke.Failure):
            smoke.check_output("a b c", {"ordered": ["c", "a"]}, "t")
        with self.assertRaises(smoke.Failure):
            smoke.check_output("a b c", {"not_contains": ["b"]}, "t")


class Screenshots(unittest.TestCase):
    def bmp(self, path, pixels, width, height, top_down):
        rows = []
        for y in range(height):
            row = b"".join(bytes(pixels[y * width + x]) + b"\xff" for x in range(width))
            rows.append(row)
        if not top_down:
            rows.reverse()
        data = b"".join(rows)
        header = b"BM" + struct.pack("<IHHI", 54 + len(data), 0, 0, 54)
        dib = struct.pack("<IiiHHIIiiII", 40, width, -height if top_down else height, 1, 32, 0, len(data), 0, 0, 0, 0)
        Path(path).write_bytes(header + dib + data)

    def test_bitmap_rows_in_either_order(self):
        pixels = [(1, 2, 3), (4, 5, 6), (7, 8, 9), (10, 11, 12)]
        with tempfile.TemporaryDirectory() as d:
            for top_down in (True, False):
                path = Path(d) / f"s{top_down}.bmp"
                self.bmp(path, pixels, 2, 2, top_down)
                got = smoke.sample_bmp(path, cols=2, rows=2)
                self.assertEqual([bytes(p) for p in pixels], got)


if __name__ == "__main__":
    unittest.main()
