"""The upstream corpus manifest, `corpus/upstreams.json`: one entry per pinned repository with its
revision, its sweep `cases` and its run/screenshot `smoke` checks (docs/maintainers/tools/upstream-corpus.md).

A case is listed under the repository it reads, and its `path` starts with that repository's folder
(`owner--repo`). A driver case writes its own `files` (a short program under tools/corpus/upstream-drivers/,
for a module with `#module_parameters`), and the first `link` names the repository. Besides `id`, `path` and
`mode` (`run` or `check`), a case may hold:

- `expect`: output the run must print, always taken from the project, never from jaic's output;
- `only` and `only_reason`: the platforms it runs on, reported as unavailable elsewhere;
- `setup`: steps run once in the scratch copy, an `edit`/`replace`/`with` or `append` entry (paths from the
  entry point's folder, the replaced text must be there) or a command list with `{jaic}` or `{jacket}`;
- `interpreter_only` or `disabled`, each with a reason; `--include-disabled` runs disabled cases to check
  the reasons still hold (`unpinned-dependency`, `needs-platform`, `needs-native-lib`, `needs-data`,
  `needs-build-script`, `not-standalone`, `jaic-gap`, `upstream-broken`, `needs-older-version`);
- `why_check`: why a `check` case is not a `run` case;
- `review: "pending"`: nobody has read the code it reaches, so it only runs inside the sandbox.

    >>> manifest = {"projects": [{"repository": "o/r", "cases": [{"id": "a", "path": "o--r/x.jai", "mode": "run"}],
    ...                           "smoke": [{"id": "s", "steps": []}]}]}
    >>> [c["id"] for c in cases(manifest)]
    ['a']
    >>> smoke_checks(manifest)[0]["project"]
    'o--r'
"""

import json
from pathlib import Path

from toolkit.repo import ROOT

MANIFEST = ROOT / "corpus/upstreams.json"


def directory(repository: str) -> str:
    """The corpus folder of `owner/repo`.

    >>> directory("o/r")
    'o--r'
    """
    return repository.replace("/", "--", 1)


def owner(case: dict) -> str:
    """The folder of the repository a case belongs to: the first part of its path, or for a driver
    case whose path is a file the sweep writes (`files`), its first `link`.

    >>> owner({"path": "o--r/x.jai"})
    'o--r'
    >>> owner({"path": "driver.jai", "files": {"driver.jai": "d.jai"}, "link": ["o--r", "o--s"]})
    'o--r'
    """
    return case["link"][0] if "files" in case and "/" not in case["path"] and case.get("link") else case["path"].split("/")[0]


def load(path: Path = MANIFEST) -> dict:
    return json.loads(Path(path).read_text(encoding="utf-8"))


def _manifest(source) -> dict | list:
    return load(source) if isinstance(source, (str, Path)) else source


def cases(source=MANIFEST) -> list[dict]:
    """Every sweep case, in manifest order. `source` is the manifest (a path or the parsed dict), or a
    flat list of cases (a file for `JAIC_UPSTREAM_CASES`).

    >>> cases([{"id": "a"}])
    [{'id': 'a'}]
    """
    data = _manifest(source)
    if isinstance(data, list):
        return data
    return [case for project in data["projects"] for case in project.get("cases", [])]


def smoke_checks(source=MANIFEST) -> list[dict]:
    """Every smoke check with its repository folder as `project`."""
    data = _manifest(source)
    return [
        {"id": check["id"], "project": directory(project["repository"]), **{k: v for k, v in check.items() if k != "id"}}
        for project in data["projects"]
        for check in project.get("smoke", [])
    ]


def dump(manifest: dict) -> str:
    """The manifest as text: pin fields one per line, one case per line, smoke checks indented.

    >>> print(dump({"format": 3, "projects": [{"repository": "o/r", "cases": [{"id": "a"}]}]}), end="")
    {
      "format": 3,
      "projects": [
        {
          "repository": "o/r",
          "cases": [
            {"id": "a"}
          ]
        }
      ]
    }
    """
    def block(items: list, indent: str, one_line: bool) -> str:
        if one_line:
            rows = [indent + "  " + json.dumps(item, ensure_ascii=False) for item in items]
        else:
            rows = [indent + "  " + json.dumps(item, indent=2, ensure_ascii=False).replace("\n", "\n" + indent + "  ") for item in items]
        return "[\n" + ",\n".join(rows) + "\n" + indent + "]"

    projects = []
    for project in manifest["projects"]:
        lines = []
        for key, value in project.items():
            if key == "cases":
                lines.append(f'      "cases": {block(value, "      ", True)}')
            elif key == "smoke":
                lines.append(f'      "smoke": {block(value, "      ", False)}')
            else:
                lines.append(f"      {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}")
        projects.append("    {\n" + ",\n".join(lines) + "\n    }")
    head = [f"  {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in manifest.items() if k != "projects"]
    return "{\n" + ",\n".join(head + ['  "projects": [\n' + ",\n".join(projects) + "\n  ]"]) + "\n}\n"


def save(manifest: dict, path: Path = MANIFEST) -> None:
    temporary = Path(path).with_suffix(".json.tmp")
    temporary.write_text(dump(manifest), encoding="utf-8")
    temporary.replace(path)
