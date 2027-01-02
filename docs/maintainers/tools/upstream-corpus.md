# Upstream corpus

The corpus is a pinned snapshot of open-source Jai projects that `jaic` is measured against: applications, their dependencies, and libraries with their own tests. `tools/fetch_upstreams.py` lists the repositories, `corpus/upstreams.json` records each one's commit and what is checked in it, and the files themselves live in the gitignored `corpus/upstream/` of the main checkout, which worktrees share.

The projects are third-party code that nobody here has reviewed. Compile or run them only through the sandbox below.

## Fetching

```sh
python3 tools/fetch_upstreams.py                               # every pinned repository
python3 tools/fetch_upstreams.py --only owner/repo --update    # move one pin to its latest commit
```

The fetcher only downloads; it never builds or runs anything. It checks every file against its git object id, skips binaries, very large files and vendored copies of base-library modules, and removes files that the pinned tree doesn't have. A repository that has been deleted or made private is reported and keeps its pin. `JAIC_UPSTREAM_ROOT` moves the folder, for the sweep and the smoke tests too.

Reviewed projects keep their own module folders, but nobody opens, searches or quotes a file in a folder named like a base-library module, and diagnostic lines from one are never copied into tests or docs. Files that are listings of those modules' declarations are never written.

A project written with jacket may carry a copy of its standard library, so it measures nothing and is left out. The rules are the ones for citations (`tools/sources/exclusions.py`).

## Sweep and smoke tests

Each entry in `corpus/upstreams.json` has a list of `cases` and a list of `smoke` checks. The pin fields are written by the fetcher and the lists by hand. A case is an entry point that the sweep type-checks or runs; a smoke check builds a project with its own build program and runs it unattended, including servers, editors and games. The keys of each are described in `tools/corpus/upstream_manifest.py` and `upstream_smoke.py`.

```sh
python3 tools/differential/jaic_sweep.py --jaic target/release/jaic upstream
python3 tools/corpus/upstream_smoke.py --jaic target/release/jaic --filter focus -v
```

CI runs the smoke checks in `ci.yml`, and `upstream-corpus.yml` runs every case each night on Linux and macOS, interpreted and natively. It also formats every corpus file twice with `jaifmt` and fails if the second run changes one (`tools/corpus/check_format_idempotent.py`).

### Recorded outputs

A case's `expect` must come from the project, such as its documentation, tests or golden files. Output recorded from `jaic` would only freeze what it does today.

## Sandbox

Compiling a project runs its compile-time code. The sweep and the smoke tests therefore run every `jaic` invocation, setup command and built program through `tools/bench/sandbox.py`, which has no network, limits what can be read and allows writes only to a scratch copy of the project (`sandbox-exec` on macOS, `bwrap` on Linux, an AppContainer on Windows). Where no sandbox works, runs are unconfined on CI runners only, and elsewhere the tools refuse unless you pass `--no-sandbox`. To give a case more access, add exact paths.

## Adding projects

1. Find candidates with `python3 tools/corpus/discover_upstreams.py`; a daily workflow writes the same list to its job summary.
2. Add the repository to `REPOSITORIES`, `DEPENDENCIES` or `LIBRARIES` if someone has reviewed it. Otherwise it goes in `STAR_REPOSITORIES` (5 or more stars) or `RECENT_REPOSITORIES`.
3. Fetch it and run `python3 tools/corpus/scan_upstream.py owner--repo`, which reads the files without running them and rates what they could do.
4. Add `cases`, and a smoke check if it can run. The entry point is usually `first.jai` or `build.jai`. Prefer projects that check themselves, and turn a `jaic` or standard library bug they show into a regression test.
5. Commit `corpus/upstreams.json`, never `corpus/upstream/`. `-os` only type-checks, so verify on each platform in CI before trusting a smoke check.

### Review gate

Unreviewed repositories are pinned only after a person has read the lines behind every `high` finding of the scan. Their new cases carry `"review": "pending"` until someone has read the code they reach, and pending cases run only inside the sandbox. A repository without a licence is fine, since its files are fetched for testing and never committed or redistributed.

## Keeping pins current

```sh
python3 tools/corpus/corpus_updates.py status                   # which pins are behind
python3 tools/corpus/corpus_updates.py diff owner/repo --stat
python3 tools/corpus/corpus_updates.py pull owner/repo --sweep --jaic target/release/jaic
```

`status` needs `GH_TOKEN` or `GITHUB_TOKEN`, and the daily Scheduled checks page shows its result. `pull --sweep` runs the affected cases before and after moving the pin and lists the ones that changed; commit `corpus/upstreams.json` when you are happy with them. A dependency pinned at a submodule commit follows its consumer.

## Standard library references

`tools/corpus/stdlib_references.py --jaic target/release/jaic --out refs` collects which standard library declarations the corpus projects use, checking each one inside the sandbox.
