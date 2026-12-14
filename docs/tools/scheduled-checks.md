# Scheduled checks

Workflows that run on a timer (the nightly test tier, fuzzing, the differential (backends and metamorphic) and lsp-compare runs, the corpus sweep, sanitizers, mutants, coverage, determinism, WebSocket interop) report in one place: the [Scheduled checks](https://github.com/matteopolak/jacket/wiki/Scheduled-checks) page of the wiki. It has one row per workflow with the result of its latest scheduled run, a link to that run and the jobs that failed, failures first, a list of the [tool pins](pin-updates.md) that are behind upstream, and the [pinned corpus repositories](upstream-corpus.md#keeping-pins-current) whose pinned files changed (newest first, with commits behind and a compare link). Its summary counts the repositories that follow their default branch and names how many more are held at a consumer's submodule commit. A "New repositories" section lists public Jai repositories the corpus does not pin yet (stars, last push and `.jai` file count, newest push first, the first 25 with a count of the rest), with a link to [Adding projects](upstream-corpus.md#adding-projects).

The `scheduled report` workflow (`.github/workflows/scheduled-report.yml`) rewrites the page with `tools/ci/scheduled_report.py` when one of those workflows finishes a scheduled run, daily at 12:17 UTC, and by hand. The new repositories come from the `discovered` artifact of the latest successful daily `discover upstreams` run, so the report makes no GitHub search calls; the section shows the date of that run, says when it is more than 3 days old, and says so when no result exists. Nothing else edits the page. A workflow counts when it has a `schedule:` trigger; the report workflow lists the same workflows under `workflow_run`, and `tools/ci/test_scheduled_report.py` fails when the two lists differ.

```sh
GITHUB_REPOSITORY=matteopolak/jacket GH_TOKEN=$(gh auth token) PYTHONPATH=tools python3 tools/ci/scheduled_report.py
```

prints the page (the corpus section needs only the token: no clones or builds); `--discovered FILE` adds the new repositories from a saved result (`gh run download <run> --name discovered`); `--out DIR` writes `DIR/Scheduled-checks.md`.
