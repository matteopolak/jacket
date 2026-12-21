#!/usr/bin/env python3
"""Write the wiki's Scheduled checks page: the latest scheduled run of every workflow that runs on a timer,
the tool pins that are behind upstream (check_pin_updates.py) and the pinned upstream
repositories whose files changed (tools/corpus/corpus_updates.py) and the public Jai repositories the
corpus does not pin yet (the saved result of tools/corpus/discover_upstreams.py).

Usage (from the repository root):

    python3 tools/ci/scheduled_report.py                 # print the page
    python3 tools/ci/scheduled_report.py --out WIKI_DIR  # write WIKI_DIR/Scheduled-checks.md
    python3 tools/ci/scheduled_report.py --discovered discovered.json  # add the "New repositories" table

The workflows are the ones under .github/workflows with a `schedule:` trigger, so a new timer shows up
without a change here. Needs `GITHUB_REPOSITORY` (owner/name) and a token in `GITHUB_TOKEN` or `GH_TOKEN`.
Exit status: 0 written, 3 GitHub or an upstream answer could not be read.

Workflows that run on a timer (the nightly test tier, fuzzing, the differential (backends and metamorphic) and lsp-compare runs, the corpus sweep, sanitizers, mutants, coverage, determinism, WebSocket interop) report in one place: the [Scheduled checks](https://github.com/matteopolak/jacket/wiki/Scheduled-checks) page of the wiki. It has one row per workflow with the result of its latest scheduled run, a link to that run and the jobs that failed, failures first, a list of the tool pins that are behind upstream, a list of the test data sources that are, a list of the header sources of the generated bindings that have a newer release, and the pinned corpus repositories whose pinned files changed (newest first, with commits behind and a compare link). Its summary counts the repositories that follow their default branch and names how many more are held at a consumer's submodule commit. A "New repositories" section lists public Jai repositories the corpus does not pin yet (stars, last push and `.jai` file count, newest push first, the first 25 with a count of the rest), with a link to Adding projects.

The `scheduled report` workflow (`.github/workflows/scheduled-report.yml`) rewrites the page with `tools/ci/scheduled_report.py` when one of those workflows finishes a scheduled run, daily at 12:17 UTC, and by hand. The new repositories come from the `discovered` artifact of the latest successful daily `discover upstreams` run, so the report makes no GitHub search calls; the section shows the date of that run, says when it is more than 3 days old, and says so when no result exists. Nothing else edits the page. A workflow counts when it has a `schedule:` trigger; the report workflow lists the same workflows under `workflow_run`, and `tools/ci/test_scheduled_report.py` fails when the two lists differ.

```sh
GITHUB_REPOSITORY=matteopolak/jacket GH_TOKEN=$(gh auth token) python3 tools/ci/scheduled_report.py
```
prints the page (the corpus section needs only the token: no clones or builds); `--discovered FILE` adds the new repositories from a saved result (`gh run download <run> --name discovered`); `--out DIR` writes `DIR/Scheduled-checks.md`.
"""

import argparse
import json
import os
import re
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import check_pin_updates as pins
import check_test_data
from bindings import sources as header_sources
from toolkit.test_data import entries
from corpus import corpus_updates
from toolkit import github
from toolkit.github import LookupFailed
from toolkit.repo import ROOT

PAGE = "Scheduled-checks.md"
WORKFLOWS = ROOT / ".github" / "workflows"
# The workflow that writes the page, which runs on a timer too.
SELF = "scheduled-report.yml"
# Failed jobs listed per workflow before the rest are counted.
SHOWN_JOBS = 5
# New repositories listed before the rest are counted, and the age after which a discovery result is called old.
SHOWN_NEW = 25
DISCOVERY_STALE = timedelta(days=3)
ADDING_PROJECTS = "https://github.com/matteopolak/jacket/blob/main/docs/maintainers/tools/upstream-corpus.md#adding-projects"


@dataclass(frozen=True)
class Workflow:
    file: str
    name: str


@dataclass(frozen=True)
class Run:
    workflow: Workflow
    result: str
    when: str
    url: str
    failed: tuple[str, ...]


def scheduled_workflows(directory: Path = WORKFLOWS) -> list[Workflow]:
    """The workflows in `directory` with a `schedule:` trigger, by name, apart from this report's own."""
    found = []
    for path in sorted(directory.glob("*.yml")):
        if path.name == SELF:
            continue
        text = path.read_text(encoding="utf-8")
        if not re.search(r"^\s+schedule:\s*$", text, re.MULTILINE):
            continue
        name = re.search(r"^name:\s*(.+?)\s*$", text, re.MULTILINE)
        found.append(Workflow(path.name, name.group(1).strip("'\"") if name else path.stem))
    return sorted(found, key=lambda w: w.name.lower())


def result_of(run: dict) -> str:
    """`passed`, `failed`, `cancelled`, `running` ... for a workflow run as the API gives it."""
    if run.get("status") != "completed":
        return "running"
    return {"success": "passed", "failure": "failed", "timed_out": "timed out"}.get(
        run.get("conclusion") or "", run.get("conclusion") or "unknown")


def latest_run(repo: str, workflow: Workflow) -> Run | None:
    """The newest scheduled run of `workflow`, with the jobs that failed in it; None if it never ran."""
    try:
        runs = github.get(f"/repos/{repo}/actions/workflows/{workflow.file}/runs?event=schedule&per_page=1")
    except github.NotFound:
        # Not on the default branch yet.
        return None
    if not runs.get("workflow_runs"):
        return None
    run = runs["workflow_runs"][0]
    failed: tuple[str, ...] = ()
    if run.get("conclusion") in ("failure", "timed_out"):
        jobs = github.get(f"/repos/{repo}/actions/runs/{run['id']}/jobs?filter=latest&per_page=100")
        failed = tuple(j["name"] for j in jobs.get("jobs", []) if j.get("conclusion") in ("failure", "timed_out"))
    return Run(workflow, result_of(run), run["created_at"][:10], run["html_url"], failed)


def jobs_text(failed: tuple[str, ...]) -> str:
    shown = ", ".join(failed[:SHOWN_JOBS])
    rest = len(failed) - SHOWN_JOBS
    return f"{shown} and {rest} more" if rest > 0 else shown


def corpus_section(rows: list[corpus_updates.Row]) -> list[str]:
    """The "Corpus updates" lines: pinned upstream repositories whose pinned files changed, newest first."""
    changed = corpus_updates.changed(rows)
    lines = ["", "## Corpus updates", "",
             f"{corpus_updates.summary(rows, corpus_updates.held_count())} "
             "([how to look at and pull them](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/tools/upstream-corpus.md"
             "#keeping-pins-current))."]
    if changed:
        lines += ["", "| Repository | Commits behind | Changed pinned files | Newest commit | Compare |",
                  "| --- | --- | --- | --- | --- |"]
        for r in changed:
            files = "unknown" if r.changed_files is None else str(r.changed_files)
            lines.append(f"| [{r.repository}](https://github.com/{r.repository}) | {r.behind} | {files} | "
                         f"{r.newest_commit[:10]} | [compare]({r.compare_url}) |")
    missing = [r.repository for r in rows if r.state == "missing"]
    if missing:
        lines += ["", f"Deleted or private: {', '.join(missing)}."]
    return lines


@dataclass(frozen=True)
class Discovery:
    """The saved result of discover_upstreams.py: when it ran and the candidates it listed (None: no result)."""
    generated: datetime | None
    repositories: list[dict]
    partial: bool = False


def load_discovery(path: Path | None) -> Discovery:
    """Read `{"generated": ISO time, "repositories": [...]}` from `path`; a missing or unreadable file is no result."""
    try:
        data = json.loads(path.read_text(encoding="utf-8")) if path else None
        return Discovery(datetime.fromisoformat(data["generated"].replace("Z", "+00:00")), list(data["repositories"]),
                         data.get("partial") is True)
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return Discovery(None, [])


def discovery_section(found: Discovery, now: datetime) -> list[str]:
    """The "New repositories" lines: public Jai repositories the corpus does not pin, newest push first."""
    lines = ["", "## New repositories", ""]
    if found.generated is None:
        return lines + ["No discovery result yet: the daily `discover upstreams` run has not finished."]
    age = now - found.generated
    note = f"Found by the `discover upstreams` run of {found.generated:%Y-%m-%d}"
    if age > DISCOVERY_STALE:
        note += f" ({age.days} days ago, out of date)"
    rows = found.repositories
    if found.partial:
        note += " (partial: GitHub's rate limit ended the code search early)"
    lines.append(f"{note}: {len(rows)} public Jai repositories the corpus does not pin "
                 f"([how to add them]({ADDING_PROJECTS})).")
    if rows:
        lines += ["", "| Repository | Stars | Last push | .jai files |", "| --- | --- | --- | --- |"]
        for r in rows[:SHOWN_NEW]:
            lines.append(f"| [{r['repository']}](https://github.com/{r['repository']}) | {r['stars']} | "
                         f"{r['pushed']} | {r['jai_files']} |")
        if len(rows) > SHOWN_NEW:
            lines += ["", f"{len(rows) - SHOWN_NEW} more: run `discover_upstreams.py` for the full list."]
    return lines


def headers_section(rows: list) -> list[str]:
    """The "Header sources" lines: the upstream sources of the generated bindings with a newer release."""
    behind = [row for row in rows if row.behind]
    lines = ["", "## Header sources", ""]
    if not behind:
        return lines + ["Every header source is current."]
    lines += ["These sources of the generated bindings have a newer upstream release "
              "([how to move one](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/tools/native-bindings.md#header-sources)):",
              "", "| Source | Pinned | Latest |", "| --- | --- | --- |"]

    def short(version: str) -> str:
        """A tag as it is, a commit by its first digits."""
        return version[:9] if len(version) == 40 else version

    return lines + [f"| {row.name} | `{short(row.current)}` | `{short(row.latest)}` |" for row in behind]


def test_data_section(rows: list) -> list[str]:
    """The "Test data" lines: the fetched test suites whose upstream has moved past the pin in `tools/test-data.toml`."""
    lines = ["", "## Test data", ""]
    if not rows:
        return lines + ["Every test data source is current."]
    lines += ["These test data sources have a newer upstream "
              "([how to move one](https://github.com/matteopolak/jacket/blob/main/tools/toolkit/test_data.py)):",
              "", "| Source | Pinned | Latest |", "| --- | --- | --- |"]
    return lines + [f"| {r.name} | `{check_test_data.short(r.current)}` | `{check_test_data.short(r.latest)}` |" for r in rows]


def page(runs: list[Run], never: list[Workflow], behind: list[pins.Row], now: datetime, sha: str,
         corpus: list[corpus_updates.Row] | None = None, discovery: Discovery | None = None,
         headers: list | None = None, test_data: list | None = None) -> str:
    """The page text. Failures come first; the rest are by name."""
    order = {"failed": 0, "timed out": 0, "cancelled": 1, "running": 2}
    runs = sorted(runs, key=lambda r: (order.get(r.result, 3), r.workflow.name.lower()))
    lines = ["# Scheduled checks", "",
             f"The latest scheduled run of each workflow that runs on a timer, as of {now:%Y-%m-%d %H:%M} UTC "
             f"(commit `{sha[:9]}`).",
             "", "| Workflow | Result | Run | Failed jobs |", "| --- | --- | --- | --- |"]
    lines += [f"| {r.workflow.name} | {r.result} | [{r.when}]({r.url}) | {jobs_text(r.failed)} |" for r in runs]
    lines += [f"| {w.name} | not run yet | | |" for w in never]
    lines += ["", "## Tool pins", ""]
    if behind:
        lines += ["These pins are behind the latest stable upstream release "
                  "([how to move one](https://github.com/matteopolak/jacket/blob/main/tools/ci/check_pin_updates.py)):",
                  "", "| Pin | Pinned | Latest | File |", "| --- | --- | --- | --- |"]
        lines += [f"| {r.name} | `{r.pinned}` | {r.latest} | `{r.where}` |" for r in behind]
    else:
        lines.append("Every pin is current.")
    if headers is not None:
        lines += headers_section(headers)
    if test_data is not None:
        lines += test_data_section(test_data)
    if corpus is not None:
        lines += corpus_section(corpus)
    if discovery is not None:
        lines += discovery_section(discovery, now)
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, help=f"write {PAGE} into this folder (a wiki checkout)")
    parser.add_argument("--discovered", type=Path,
                        help="the saved discover_upstreams.py result (JSON with `generated` and `repositories`)")
    args = parser.parse_args()
    repo = os.environ.get("GITHUB_REPOSITORY")
    if not repo:
        raise SystemExit("GITHUB_REPOSITORY is not set (owner/name)")
    now = datetime.now(timezone.utc)
    runs, never = [], []
    try:
        for workflow in scheduled_workflows():
            run = latest_run(repo, workflow)
            if run:
                runs.append(run)
            else:
                never.append(workflow)
        behind = pins.gather(now)
        corpus = corpus_updates.status()
        headers = header_sources.check(header_sources.Manifest())
        test_data = check_test_data.behind(entries(), now)
    except (LookupFailed, LookupError) as error:
        print(error, file=sys.stderr)
        return 3
    text = page(runs, never, behind, now, os.environ.get("GITHUB_SHA", "local"), corpus,
                load_discovery(args.discovered) if args.discovered else None, headers, test_data)
    if args.out:
        (args.out / PAGE).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
