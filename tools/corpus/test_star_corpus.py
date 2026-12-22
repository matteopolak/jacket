"""The star-qualified (unreviewed) part of the upstream corpus: lists, binary guard, review gate."""

import json
import unittest

import fetch_upstreams as fetch
import select_upstream_cases as sel
from corpus import upstream_manifest
from toolkit.repo import ROOT



def directory(repo: str) -> str:
    return repo.replace("/", "--", 1)


class Lists(unittest.TestCase):
    def test_lists_are_disjoint(self):
        star, recent = set(fetch.STAR_REPOSITORIES), set(fetch.RECENT_REPOSITORIES)
        excluded = set(fetch.EXCLUDED_REPOSITORIES)
        other = set(fetch.REPOSITORIES + fetch.DEPENDENCIES + fetch.LIBRARIES)
        self.assertEqual(len(star), len(fetch.STAR_REPOSITORIES))
        self.assertEqual(len(recent), len(fetch.RECENT_REPOSITORIES))
        inventory = set(fetch.INVENTORY_REPOSITORIES)
        self.assertEqual(len(inventory), len(fetch.INVENTORY_REPOSITORIES))
        for a, b in ((star, excluded), (star, other), (recent, excluded), (recent, other), (star, recent), (inventory, excluded), (inventory, other), (inventory, star), (inventory, recent)):
            self.assertFalse(a & b, a & b)

    def test_no_unreviewed_repository_is_empty(self):
        projects = json.loads((ROOT / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]
        empty = {p["repository"] for p in projects if not p["file_count"]}
        self.assertFalse(empty & set(fetch.UNREVIEWED_REPOSITORIES), empty)

    def test_star_repositories_are_in_the_manifest(self):
        pinned = {p["repository"] for p in json.loads((ROOT / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]}
        self.assertTrue(set(fetch.UNREVIEWED_REPOSITORIES) <= pinned)


class Exclusions(unittest.TestCase):
    """Repositories that used jacket are not in the corpus (`tools/sources/exclusions.py`)."""

    def test_no_listed_or_pinned_repository_used_jacket(self):
        listed = set(fetch.REPOSITORIES + fetch.DEPENDENCIES + fetch.LIBRARIES + fetch.UNREVIEWED_REPOSITORIES)
        listed |= {p["repository"] for p in json.loads((ROOT / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]}
        excluded = fetch.exclusions.Exclusions(fetch.exclusions.load_owners())
        self.assertEqual(sorted(r for r in listed if f"https://github.com/{r}" in excluded), [])

    def test_the_fetcher_refuses_them(self):
        for repo, reason in (("ctzcs/anything", None), ("o/r", "holds a jacket.toml"), ("o/r", "names jaic")):
            with self.assertRaisesRegex(ValueError, "stays out of the corpus"):
                fetch.refuse_excluded(repo, reason)
        fetch.refuse_excluded("o/r")
        fetch.refuse_excluded("ostef/old-modules", "names jaic")  # allowed-repos.tsv


class BinaryGuard(unittest.TestCase):
    def test_suffixes_and_magic(self):
        for name in ("a.dll", "dir/b.so", "c.so.1", "d.DYLIB", "e.exe", "f.a", "g.lib", "h.o", "i.bin", "j.zip", "k.tar.gz", "l.wasm"):
            self.assertTrue(fetch.is_forbidden_file(name), name)
        for name in ("a.jai", "b.h", "README.md", "c.png", "fonts/d.ttf", "lib/e.jai"):
            self.assertFalse(fetch.is_forbidden_file(name), name)
        self.assertTrue(fetch.is_forbidden_file("notes.txt", b"MZ\x90\x00"))
        self.assertTrue(fetch.is_forbidden_file("x.jai", b"\x7fELF\x02\x01"))
        self.assertTrue(fetch.is_forbidden_file("x.h", b"\xcf\xfa\xed\xfe"))
        self.assertFalse(fetch.is_forbidden_file("x.jai", b"main :: () {}"))

    def test_selection_takes_no_binary(self):
        paths = ["a.jai", "lib/x.dll", "bin/tool.exe", "src/b.c", "README.md", "LICENSE", "d.so.1"]
        self.assertEqual(fetch.select_paths("someone/star", paths), ["LICENSE", "README.md", "a.jai", "src/b.c"])

    def test_manifest_lists_no_files(self):
        manifest = json.loads((ROOT / "corpus/upstreams.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["format"], 3)
        for project in manifest["projects"]:
            self.assertNotIn("files", project, project["repository"])

    def test_selection_takes_data_files_but_not_psd_or_huge_files(self):
        paths = ["a.jai", "data/c.png", "fonts/d.ttf", "art/e.psd", "big.dat", "input.txt"]
        sizes = {"big.dat": fetch.DEFAULT_MAX_FILE_BYTES + 1}
        self.assertEqual(
            fetch.select_paths("someone/star", paths, sizes),
            ["a.jai", "data/c.png", "fonts/d.ttf", "input.txt"],
        )

    def test_vendored_base_modules_are_left_out(self):
        paths = {"modules/Basic/module.jai", "modules/Basic/x.jai", "modules/Mine/module.jai", "modules/Math.jai", "src/Basic.jai"}
        self.assertTrue(fetch.vendored_base_module("modules/Basic/x.jai", paths))
        self.assertTrue(fetch.vendored_base_module("modules/Basic/module.jai", paths))
        self.assertTrue(fetch.vendored_base_module("modules/Math.jai", paths))
        self.assertFalse(fetch.vendored_base_module("modules/Mine/module.jai", paths))
        self.assertFalse(fetch.vendored_base_module("src/Basic.jai", paths))

    def test_renamed_and_unlisted_copies_are_left_out(self):
        # By path alone: lower-cased directory and file names, a module missing from the first
        # version of the list, and a directory in `modules` that has no `module.jai`.
        paths = {
            "src/modules/curl/module.jai",
            "jai/modules/autorun.jai",
            "codex_view/modules/Codex/module.jai",
            "codex_view/modules/Codex/read.jai",
            "vendor/modules/Windows/windows.jai",
            "src/curl/module.jai",
            "src/modules/colors/module.jai",
            "src/modules/mybasic.jai",
            "src/mine/curl.jai",
        }
        for path in (
            "src/modules/curl/module.jai",
            "jai/modules/autorun.jai",
            "codex_view/modules/Codex/module.jai",
            "codex_view/modules/Codex/read.jai",
            "vendor/modules/Windows/windows.jai",
            "src/curl/module.jai",
        ):
            self.assertTrue(fetch.vendored_base_module(path, paths), path)
        for path in ("src/modules/colors/module.jai", "src/modules/mybasic.jai", "src/mine/curl.jai"):
            self.assertFalse(fetch.vendored_base_module(path, paths), path)

    def test_a_repositorys_own_bindings_are_kept(self):
        paths = ["sokol/gl/module.jai", "sokol/gfx/module.jai"]
        self.assertEqual(fetch.select_paths("colinbellino/sokol-jai", paths), ["sokol/gfx/module.jai", "sokol/gl/module.jai"])
        self.assertEqual(fetch.select_paths("farzher/clipman", ["src/modules/curl/module.jai", "src/main.jai"]), ["src/main.jai"])


class ReviewGate(unittest.TestCase):
    def cases(self):
        return upstream_manifest.cases()

    def test_pending_cases_are_never_selected_for_a_platform(self):
        cases = [
            {"id": "a", "path": "o--r/x.jai", "only": ["windows-x64"], "review": "pending"},
            {"id": "b", "path": "o--s/x.jai", "only": ["windows-x64"]},
        ]
        self.assertEqual([c["id"] for c in sel.select(cases, "windows-x64")], ["b"])

    def test_pending_cases_never_name_a_host_without_a_sandbox(self):
        # A CI host whose sandbox does not work runs cases unconfined, so unreviewed code does not ask
        # for Windows; a case may still leave out the hosts its code does not build on.
        pending = [c for c in self.cases() if sel.pending(c)]
        self.assertGreater(len(pending), 0)
        for case in pending:
            self.assertNotIn("windows-x64", case.get("only", []), case["id"])

    def test_no_reviewed_case_borrows_a_pending_repository(self):
        # `_modules` is a folder of links to repositories, not a repository: a case reads only the modules it imports.
        pending = {d for c in self.cases() if sel.pending(c) for d in sel.directories(c)} - {"_modules"}
        for case in self.cases():
            if not sel.pending(case):
                self.assertFalse(pending & set(sel.directories(case)), case["id"])

    def test_the_smoke_checks_use_no_star_repository(self):
        star = {directory(r) for r in fetch.UNREVIEWED_REPOSITORIES}
        checks = upstream_manifest.smoke_checks()
        self.assertFalse({c.get("project") for c in checks} & star)


class ManifestLayout(unittest.TestCase):
    def test_every_case_belongs_to_the_repository_that_lists_it(self):
        manifest = upstream_manifest.load()
        seen = set()
        for project in manifest["projects"]:
            folder = upstream_manifest.directory(project["repository"])
            for case in project.get("cases", []):
                self.assertEqual(upstream_manifest.owner(case), folder, case["id"])
                self.assertNotIn(case["id"], seen)
                seen.add(case["id"])

    def test_smoke_checks_are_nested_without_a_project(self):
        for project in upstream_manifest.load()["projects"]:
            for check in project.get("smoke", []):
                self.assertNotIn("project", check, check["id"])

    def test_the_file_is_in_its_canonical_form(self):
        text = upstream_manifest.MANIFEST.read_text(encoding="utf-8")
        self.assertEqual(upstream_manifest.dump(json.loads(text)), text)


if __name__ == "__main__":
    unittest.main()
