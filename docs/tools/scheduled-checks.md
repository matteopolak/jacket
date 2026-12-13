# Scheduled checks

Workflows that run on a timer (the nightly test tier, fuzzing, the differential and lsp-compare runs, the corpus sweep, sanitizers, mutants, coverage, determinism, WebSocket interop) report in one place: the [Scheduled checks](https://github.com/matteopolak/jacket/wiki/Scheduled-checks) page of the wiki. It has one row per workflow with the result of its latest scheduled run, a link to that run and the jobs that failed, failures first, a list of the [tool pins](pin-updates.md) that are behind upstream, and the [pinned corpus repositories](upstream-corpus.md#keeping-pins-current) whose pinned files changed (newest first, with commits behind and a compare link).

The `scheduled report` workflow (`.github/workflows/scheduled-report.yml`) rewrites the page with `tools/ci/scheduled_report.py` when one of those workflows finishes a scheduled run, daily at 12:17 UTC, and by hand. Nothing else edits the page. A workflow counts when it has a `schedule:` trigger; the report workflow lists the same workflows under `workflow_run`, and `tools/ci/test_scheduled_report.py` fails when the two lists differ.

```sh
GITHUB_REPOSITORY=matteopolak/jacket GH_TOKEN=$(gh auth token) PYTHONPATH=tools python3 tools/ci/scheduled_report.py
```

prints the page (the corpus section needs only the token: no clones or builds); `--out DIR` writes `DIR/Scheduled-checks.md`.
