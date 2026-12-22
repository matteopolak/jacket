import io
import json
import os
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import fetch_upstreams


class UnavailableRepositoryTests(unittest.TestCase):
    """One deleted or private repository is one named failure: the others are fetched, linked and recorded."""

    def run_main(self, root: Path, *arguments: str) -> tuple[str, int, dict]:
        upstream = root / "corpus/upstream"
        manifest = root / "corpus/upstreams.json"
        manifest.parent.mkdir(exist_ok=True)
        pins = [{"repository": name, "revision": "0" * 40, "cases": [{"id": name}]} for name in ("o/a", "o/gone", "o/b")]
        manifest.write_text(json.dumps({"format": 3, "projects": pins}), encoding="utf-8")

        def fetch(repo, *_):
            if repo == "o/gone":
                raise fetch_upstreams.GitNetworkError(128, ["git", "clone"], b"", "Cloning...\nfatal: could not read Username")
            (upstream / repo.replace("/", "--")).mkdir(parents=True)
            return {"repository": repo, "revision": "1" * 40, "selection": "recent-source", "file_count": 0}

        output = io.StringIO()
        with (
            mock.patch.object(fetch_upstreams, "ROOT", root),
            mock.patch.object(fetch_upstreams, "DEFAULT_UPSTREAM_ROOT", upstream),
            mock.patch.object(fetch_upstreams, "upstream_root", lambda: upstream),
            mock.patch.object(fetch_upstreams, "fetch", fetch),
            mock.patch.object(fetch_upstreams, "REPOSITORIES", ("o/a", "o/gone", "o/b")),
            mock.patch.multiple(fetch_upstreams, DEPENDENCIES=(), LIBRARIES=(), STAR_REPOSITORIES=(),
                                RECENT_REPOSITORIES=(), INVENTORY_REPOSITORIES=()),
            mock.patch.object(fetch_upstreams, "MODULE_LINKS",
                              (("o--gone/modules/a", "o--a"), ("_modules/gone", "o--gone"), ("o--b/modules/a", "o--a"))),
            mock.patch.object(fetch_upstreams.sys, "argv", ["fetch_upstreams.py", *arguments]),
            mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}),
            redirect_stdout(output),
        ):
            with self.assertRaises(SystemExit) as stopped:
                fetch_upstreams.main()
        return output.getvalue(), stopped.exception.code, json.loads(manifest.read_text(encoding="utf-8"))

    def test_the_other_repositories_are_fetched_and_the_exit_status_is_one(self):
        for arguments in ((), ("--only", "o/a", "o/gone", "o/b")):
            with self.subTest(arguments=arguments), tempfile.TemporaryDirectory() as folder:
                root = Path(folder).resolve()
                text, code, manifest = self.run_main(root, *arguments)
                self.assertEqual(code, 1)
                self.assertEqual(
                    [line for line in text.splitlines() if line.startswith("::error")],
                    ["::error title=upstream repository not fetched::o/gone: fatal: could not read Username"],
                )
                pinned = {p["repository"]: p for p in manifest["projects"]}
                self.assertEqual(pinned["o/b"]["revision"], "1" * 40)
                # Its pin and hand-written cases stay, so the sweep still counts them.
                self.assertEqual(pinned["o/gone"], {"repository": "o/gone", "revision": "0" * 40, "cases": [{"id": "o/gone"}]})
                upstream = root / "corpus/upstream"
                self.assertTrue((upstream / "o--b/modules/a").is_dir())
                # No link makes up a folder for the missing repository, or points at it.
                self.assertFalse((upstream / "o--gone").exists())
                self.assertFalse((upstream / "_modules/gone").is_symlink())


if __name__ == "__main__":
    unittest.main()
