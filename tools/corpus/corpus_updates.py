#!/usr/bin/env python3
"""See what changed in the pinned upstream repositories, look at it, and move pins.

    corpus_updates.py status [--json]             # every pin against its default branch's head
    corpus_updates.py diff OWNER/REPO [--stat]    # pinned files, pin to head
    corpus_updates.py pull OWNER/REPO...          # move pins (fetch_upstreams.py --update)
    corpus_updates.py pull --all-changed          # every repository whose pinned files changed
    corpus_updates.py pull --all-changed --sweep --jaic target/release/jaic

`status` makes one GraphQL request per 50 repositories and one compare request per repository that
moved; it needs `GH_TOKEN` or `GITHUB_TOKEN` and clones nothing. "Pinned files" are the files
`fetch_upstreams.select_paths` keeps (Jai sources, data, native sources; no binaries or vendored
base modules). The selection runs on the changed paths only, so a vendored module that lives
beside changed files can be counted as changed.

`diff` uses the fetcher's bare cache under `target/cache/upstream` and never touches `corpus/upstream`.
`pull` moves the pins through `fetch_upstreams.py --only ... --update`, lists the cases of
the `cases` of `corpus/upstreams.json` that read those repositories and prints the sandboxed sweep command that
runs them; `--sweep` runs the cases before and after and reports the ones that changed outcome.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass, field
from pathlib import Path

from corpus import select_upstream_cases
from fetch_upstreams import SUBMODULE_SOURCES, cache_dir, clone_bare, remote_head, select_paths
from repo_output import output_dir
from toolkit import github
from toolkit.github import LookupFailed
from toolkit.repo import ROOT

MANIFEST = ROOT / "corpus/upstreams.json"
GRAPHQL = "https://api.github.com/graphql"
# Repositories per GraphQL request.
BATCH = 50
# Compare pages of 100 files read per repository (3000 files is the API's own limit).
MAX_FILE_PAGES = 30
# Changed pinned files listed per repository in the JSON.
SHOWN_FILES = 20


@dataclass
class Row:
    repository: str
    pinned: str
    # "current", "moved", "missing" (deleted or private) or "unknown" (compare failed).
    state: str
    head: str = ""
    branch: str = ""
    newest_commit: str = ""
    behind: int = 0
    # Count of changed pinned files, and the first few of them (`None`: not known).
    changed_files: int | None = None
    files: list[str] = field(default_factory=list)
    compare_url: str = ""
    note: str = ""

    @property
    def pinned_changed(self) -> bool:
        return bool(self.changed_files) or (self.state == "unknown")


def pinned_revisions(manifest: Path = MANIFEST) -> dict[str, str]:
    """repository -> pinned commit, for every repository with files in the corpus that follows its default branch.
    Dependencies held at a consumer's submodule commit (`SUBMODULE_SOURCES`) stay where they are.

    >>> import json, tempfile
    >>> from pathlib import Path
    >>> with tempfile.TemporaryDirectory() as d:
    ...     p = Path(d, "u.json")
    ...     _ = p.write_text(json.dumps({"projects": [
    ...         {"repository": "a/b", "revision": "1" * 40, "selection": "recent-source"},
    ...         {"repository": "c/d", "revision": "2" * 40, "selection": "stale-excluded"}]}))
    ...     list(pinned_revisions(p))
    ['a/b']
    """
    projects = json.loads(manifest.read_text())["projects"]
    return {p["repository"]: p["revision"] for p in projects if p.get("selection") != "stale-excluded" and p["repository"] not in SUBMODULE_SOURCES}


def token() -> str:
    found = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not found:
        raise LookupFailed("set GH_TOKEN or GITHUB_TOKEN (a token with public read access) to ask GitHub")
    return found


def graphql(query: str) -> dict:
    """The JSON answer of one GraphQL request (errors for single repositories stay in `errors`)."""
    request = urllib.request.Request(
        GRAPHQL,
        data=json.dumps({"query": query}).encode(),
        headers={"Authorization": f"Bearer {token()}", "User-Agent": "jacket-corpus-updates"},
    )
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            return json.loads(response.read())
    except urllib.error.HTTPError as error:
        raise LookupFailed(f"GitHub answered {error.code} for the GraphQL API") from error
    except (OSError, ValueError) as error:
        raise LookupFailed(f"could not reach GitHub's GraphQL API: {error}") from error


def heads_query(repos: list[str]) -> str:
    """One query asking for the default branch head of each repository, aliased `r0`, `r1`, ...

    >>> print(heads_query(["a/b"]))  # doctest: +ELLIPSIS
    {
      r0: repository(owner: "a", name: "b") { nameWithOwner defaultBranchRef { name target { ... on Commit { oid committedDate } } } }
    }
    """
    lines = []
    for index, repo in enumerate(repos):
        owner, name = repo.split("/", 1)
        lines.append(
            f"  r{index}: repository(owner: {json.dumps(owner)}, name: {json.dumps(name)}) "
            "{ nameWithOwner defaultBranchRef { name target { ... on Commit { oid committedDate } } } }"
        )
    return "{\n" + "\n".join(lines) + "\n}"


def heads(repos: list[str], ask=graphql) -> dict[str, dict | None]:
    """repository -> {"branch", "oid", "date"} of its default branch head, `None` for a deleted or private one.

    >>> answers = iter([{"data": {"r0": {"defaultBranchRef": {"name": "main",
    ...     "target": {"oid": "a" * 40, "committedDate": "2026-01-02T03:04:05Z"}}}, "r1": None}}])
    >>> heads(["x/y", "x/gone"], ask=lambda query: next(answers))["x/gone"]
    >>> heads(["x/y"], ask=lambda query: {"data": {"r0": {"defaultBranchRef": {"name": "main",
    ...     "target": {"oid": "a" * 40, "committedDate": "2026-01-02T03:04:05Z"}}}}})["x/y"]["branch"]
    'main'
    """
    found: dict[str, dict | None] = {}
    for start in range(0, len(repos), BATCH):
        batch = repos[start : start + BATCH]
        answer = ask(heads_query(batch))
        data = answer.get("data") or {}
        for error in answer.get("errors") or []:
            # A missing repository is a NOT_FOUND error with its alias in the path; any other error is a failure.
            if error.get("type") != "NOT_FOUND":
                raise LookupFailed(f"GitHub's GraphQL API: {error.get('message')}")
        for index, repo in enumerate(batch):
            node = data.get(f"r{index}")
            ref = (node or {}).get("defaultBranchRef") or {}
            target = ref.get("target") or {}
            found[repo] = (
                {"branch": ref["name"], "oid": target["oid"], "date": target["committedDate"]}
                if target.get("oid")
                else None
            )
    return found


def compare(repo: str, pinned: str, head: str, get=github.get) -> tuple[int, list[str]]:
    """(commits the head has beyond the pin, every path changed between them).

    >>> files = [{"filename": "a.jai"}, {"filename": "old.jai", "previous_filename": "b.jai"}]
    >>> compare("o/r", "1" * 40, "2" * 40, get=lambda path: {"ahead_by": 3, "files": files})
    (3, ['a.jai', 'b.jai', 'old.jai'])
    """
    paths: set[str] = set()
    ahead = 0
    for page in range(1, MAX_FILE_PAGES + 1):
        answer = get(f"/repos/{repo}/compare/{pinned}...{head}?per_page=100&page={page}")
        ahead = answer.get("ahead_by", 0)
        files = answer.get("files") or []
        for entry in files:
            paths.add(entry["filename"])
            if entry.get("previous_filename"):
                paths.add(entry["previous_filename"])
        if len(files) < 100:
            break
    return ahead, sorted(paths)


def row_for(repo: str, pinned: str, head: dict | None, get=github.get) -> Row:
    """The status of one repository from its head (see `heads`).

    >>> row_for("o/r", "1" * 40, None).state
    'missing'
    >>> head = {"branch": "main", "oid": "1" * 40, "date": "2026-01-01T00:00:00Z"}
    >>> row_for("o/r", "1" * 40, head).state
    'current'
    """
    if head is None:
        return Row(repo, pinned, "missing", note="deleted or private")
    base = Row(repo, pinned, "current", head["oid"], head["branch"], head["date"])
    if head["oid"] == pinned:
        return base
    base.state = "moved"
    base.compare_url = f"https://github.com/{repo}/compare/{pinned[:12]}...{head['oid'][:12]}"
    try:
        base.behind, paths = compare(repo, pinned, head["oid"], get)
    except LookupFailed as error:
        base.state, base.note = "unknown", str(error)
        return base
    changed = select_paths(repo, paths)
    base.changed_files, base.files = len(changed), changed[:SHOWN_FILES]
    return base


def status(repos: dict[str, str] | None = None, ask=graphql, get=github.get) -> list[Row]:
    """A `Row` for every pinned repository, the repositories with the newest changes first."""
    repos = pinned_revisions() if repos is None else repos
    found = heads(list(repos), ask)
    with ThreadPoolExecutor(max_workers=8) as pool:
        rows = list(pool.map(lambda repo: row_for(repo, repos[repo], found[repo], get), repos))
    rank = {"moved": 0, "unknown": 0, "current": 1, "missing": 2}
    return sorted(rows, key=lambda r: (rank[r.state], _neg(r.newest_commit), r.repository.lower()))


def _neg(text: str) -> tuple[int, ...]:
    """A sort key that puts later ISO dates first."""
    return tuple(-ord(c) for c in text)


def changed(rows: list[Row]) -> list[Row]:
    """The rows whose pinned files changed (or could not be compared)."""
    return [r for r in rows if r.state in ("moved", "unknown") and r.pinned_changed]


def table(rows: list[Row]) -> str:
    """The readable status: one line per repository that is not current, then a summary."""
    moved = [r for r in rows if r.state != "current"]
    lines = [f"{'repository':42} {'behind':>6} {'pinned files':>12}  {'newest commit':10}  state"]
    for r in moved:
        files = "?" if r.changed_files is None else str(r.changed_files)
        lines.append(f"{r.repository:42} {r.behind:>6} {files:>12}  {r.newest_commit[:10]:10}  {r.state}"
                     + (f" ({r.note})" if r.note else ""))
    lines.append("")
    lines.append(summary(rows, held_count()))
    return "\n".join(lines)


def held_count(manifest: Path = MANIFEST) -> int:
    """How many manifest repositories are held at a consumer's submodule commit instead of following their default branch."""
    projects = json.loads(manifest.read_text())["projects"]
    return sum(p.get("selection") != "stale-excluded" and p["repository"] in SUBMODULE_SOURCES for p in projects)


def summary(rows: list[Row], held: int = 0) -> str:
    """One line: how many pins follow their default branch, how many moved, how many changed pinned files.
    `held` repositories (see `held_count`) are pinned at a submodule commit and are not in `rows`.

    >>> rows = [Row("a/b", "1", "current"), Row("c/d", "2", "moved", changed_files=3), Row("e/f", "3", "missing")]
    >>> summary(rows)
    '3 followed repositories: 1 moved, 1 with changed pinned files, 1 missing'
    >>> summary(rows, held=6)
    "3 followed repositories (6 more held at a consumer's submodule commit): 1 moved, 1 with changed pinned files, 1 missing"
    """
    moved = sum(r.state in ("moved", "unknown") for r in rows)
    missing = sum(r.state == "missing" for r in rows)
    extra = f" ({held} more held at a consumer's submodule commit)" if held else ""
    return (f"{len(rows)} followed repositories{extra}: {moved} moved, {len(changed(rows))} with changed pinned files, "
            f"{missing} missing")


# --- diff --------------------------------------------------------------------------------------


def git(cache: Path, *args: str, stdin: str | None = None, capture: bool = True) -> str:
    result = subprocess.run(["git", "--git-dir", str(cache), *args], input=stdin, text=True, check=True,
                            capture_output=capture)
    return result.stdout if capture else ""


def diff(repo: str, stat: bool = False) -> int:
    """Print the diff of the pinned files of `repo` between its pin and its current head."""
    pinned = pinned_revisions().get(repo)
    if pinned is None:
        raise SystemExit(f"{repo} is not pinned")
    cache = cache_dir(repo)
    cache.parent.mkdir(parents=True, exist_ok=True)
    if not cache.exists():
        clone_bare(repo, cache)
    head = remote_head(repo)
    git(cache, "fetch", "-q", "--filter=blob:none", "--depth=1", "origin", pinned, head, capture=False)
    names = git(cache, "diff", "--name-only", "--no-renames", "-z", pinned, head).split("\0")
    wanted = select_paths(repo, [n for n in names if n])
    if not wanted:
        print(f"{repo}: no pinned file changed between {pinned[:12]} and {head[:12]}")
        return 0
    flags = ["--stat"] if stat else []
    sys.stdout.write(git(cache, "diff", *flags, "--no-renames", pinned, head, "--pathspec-from-file=-",
                         "--pathspec-file-nul", stdin="\0".join(wanted) + "\0"))
    return 0


# --- pull --------------------------------------------------------------------------------------


def covering_cases(repos: list[str], cases: list[dict]) -> list[dict]:
    """The enabled cases that read any of `repos` (their project, copies or links).

    >>> cases = [{"id": "a", "path": "o--r/x.jai"}, {"id": "b", "path": "p--q/x.jai", "link": ["o--r"]},
    ...          {"id": "c", "path": "o--r/y.jai", "disabled": "why"}, {"id": "d", "path": "z--z/x.jai"}]
    >>> [c["id"] for c in covering_cases(["o/r"], cases)]
    ['a', 'b']
    """
    wanted = set(repos)
    return [c for c in cases if "disabled" not in c and wanted & set(select_upstream_cases.repositories([c]))]


def sweep_args(jaic: str, results: Path | None = None, status: bool = False) -> list[str]:
    """The arguments that run the sweep over the upstream cases (the case file comes from the environment).

    `status` also records the outcomes in this platform's tools/corpus/sweep-status file.

    >>> sweep_args("target/release/jaic", Path("r.json"))[-4:]
    ['target/release/jaic', '--results', 'r.json', 'upstream']
    >>> sweep_args("jaic", status=True)[-2:]
    ['--status', 'upstream']
    """
    parts = ["python3", "tools/differential/jaic_sweep.py", "--jaic", jaic]
    if results:
        parts += ["--results", str(results)]
    if status:
        parts.append("--status")
    return parts + ["upstream"]


def sweep_command(jaic: str, cases_file: Path, results: Path | None = None) -> str:
    """The shell command that runs a case file inside the sandbox.

    >>> sweep_command("target/release/jaic", Path("c.json"))
    'JAIC_UPSTREAM_CASES=c.json python3 tools/differential/jaic_sweep.py --jaic target/release/jaic upstream'
    """
    return " ".join([f"JAIC_UPSTREAM_CASES={cases_file}", *sweep_args(jaic, results)])


def run_sweep(jaic: str, cases: list[dict], label: str) -> dict[str, str]:
    """case id -> outcome of running `cases` through the sandboxed sweep.

    The run labelled "after" also refreshes this platform's committed sweep status.
    """
    folder = output_dir("corpus-updates")
    folder.mkdir(parents=True, exist_ok=True)
    cases_file, results = folder / "cases.json", folder / f"{label}.json"
    cases_file.write_text(json.dumps(cases, indent=1))
    results.unlink(missing_ok=True)
    subprocess.run(sweep_args(jaic, results, status=label == "after"), cwd=ROOT, check=False,
                   env={**os.environ, "JAIC_UPSTREAM_CASES": str(cases_file)})
    if not results.exists():
        raise SystemExit(f"the sweep wrote no results ({results})")
    return {row["id"]: row["outcome"] for row in json.loads(results.read_text())}


def outcome_changes(before: dict[str, str], after: dict[str, str]) -> tuple[list[str], list[str]]:
    """(cases that newly fail, cases that newly pass).

    >>> outcome_changes({"a": "pass", "b": "fail", "c": "pass"}, {"a": "fail", "b": "pass", "c": "pass"})
    (['a'], ['b'])
    """
    failing = sorted(i for i, o in after.items() if o == "fail" and before.get(i) != "fail")
    passing = sorted(i for i, o in after.items() if o == "pass" and before.get(i) == "fail")
    return failing, passing


def pull(repos: list[str], all_changed: bool, sweep: bool, jaic: str | None, jobs: int = 4) -> int:
    if sweep and not jaic:
        raise SystemExit("--sweep needs --jaic PATH")
    pins = pinned_revisions()
    if all_changed:
        repos = [r.repository for r in changed(status(pins))]
        print(f"{len(repos)} repositories with changed pinned files")
    unknown = [r for r in repos if r not in pins]
    if unknown:
        raise SystemExit(f"not pinned: {', '.join(unknown)}")
    if not repos:
        return 0
    cases = covering_cases(repos, select_upstream_cases.load())
    before = run_sweep(jaic, cases, "before") if sweep and cases else {}
    subprocess.run([sys.executable, str(ROOT / "tools/fetch_upstreams.py"), "--only", *repos, "--update",
                    "--keep-going", "--jobs", str(jobs)], cwd=ROOT, check=True)
    now = pinned_revisions()
    for repo in repos:
        print(f"{repo}: {pins[repo][:12]} -> {now[repo][:12]}")
    print(f"\n{len(cases)} cases read these repositories:")
    for case in cases:
        print(f"  {case['id']}")
    folder = output_dir("corpus-updates")
    folder.mkdir(parents=True, exist_ok=True)
    cases_file = folder / "cases.json"
    cases_file.write_text(json.dumps(cases, indent=1))
    print(f"\nCompare before and after (run once before pulling, once after, with --results):\n  "
          f"{sweep_command(jaic or 'target/release/jaic', cases_file, folder / 'RESULTS.json')}")
    if sweep and cases:
        after = run_sweep(jaic, cases, "after")
        failing, passing = outcome_changes(before, after)
        print(f"\nnewly failing ({len(failing)}): {', '.join(failing) or 'none'}")
        print(f"newly passing ({len(passing)}): {', '.join(passing) or 'none'}")
    print("\nCommit corpus/upstreams.json when the result is acceptable.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    s = commands.add_parser("status", help="every pin against its default branch's head")
    s.add_argument("--json", action="store_true", help="print JSON instead of a table")
    d = commands.add_parser("diff", help="diff of the pinned files between the pin and the head")
    d.add_argument("repo", metavar="OWNER/REPO")
    d.add_argument("--stat", action="store_true")
    p = commands.add_parser("pull", help="move pins to the current head")
    p.add_argument("repos", nargs="*", metavar="OWNER/REPO")
    p.add_argument("--all-changed", action="store_true", help="every repository whose pinned files changed")
    p.add_argument("--sweep", action="store_true", help="run the covering cases before and after")
    p.add_argument("--jaic", help="the jaic the sweep runs")
    p.add_argument("--jobs", type=int, default=4, help="repositories fetched at once (default 4)")
    args = parser.parse_args(argv)
    try:
        if args.command == "status":
            rows = status()
            print(json.dumps([asdict(r) for r in rows], indent=1) if args.json else table(rows))
            return 0
        if args.command == "diff":
            return diff(args.repo, args.stat)
        if not args.repos and not args.all_changed:
            parser.error("pull needs repositories or --all-changed")
        return pull(args.repos, args.all_changed, args.sweep, args.jaic, args.jobs)
    except LookupFailed as error:
        print(error, file=sys.stderr)
        return 3


if __name__ == "__main__":
    sys.exit(main())
