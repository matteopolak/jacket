# Upstream corpus

Pinned snapshots of open-source Jai projects that `jaic` is measured against: applications, their dependencies and libraries (some with their own tests). The authoritative lists are `REPOSITORIES`, `DEPENDENCIES`, `LIBRARIES`, `STAR_REPOSITORIES`, `RECENT_REPOSITORIES` and `INVENTORY_REPOSITORIES` in `tools/fetch_upstreams.py`.

Files live in the gitignored `corpus/upstream/`. The committed `corpus/upstreams.json` records each repository's commit, selection and file count; the fetcher recomputes the file list from the repository tree and checks each file against its object id. The corpus and cache live in the main checkout, so worktrees share them. The projects are unreviewed third-party code: run them only through the sandbox below.

## Fetching

`tools/fetch_upstreams.py` downloads every file of each pinned repository into `corpus/upstream/<owner>--<repo>/`. It never builds or runs a project. Files are read from the blobless git cache in `target/cache/upstream`, so only git talks to GitHub. A rate limit or transient server error pauses every worker (the server's `Retry-After`, else a doubling delay, up to 15 minutes in all). A repository that cannot be fetched (deleted, private, no Jai change in its last 128 commits) is named, with an error annotation on CI; the rest are fetched, its pin stays in the manifest, and the exit status is 1. The checks still run after that: the cases of a missing repository fail by name.

- Existing pins are kept; `--update` moves each selected pin to the latest commit of its default branch (`--only owner/repo --update` for one). `--since YYYY-MM-DD` is the recency cutoff for new repositories.
- `JAIC_UPSTREAM_ROOT=<folder>` writes the repository directories to another folder than `corpus/upstream/` (the path must be absolute or relative to the working directory). Module links are not made under another folder. `scan_upstream.py`, `upstream_smoke.py`, `jaic_sweep.py` and the benchmarks read the same folder.
- `--only owner/repo ...` fetches just those repositories and replaces their manifest records; the other records stay. `--jobs N` fetches N repositories at once (default 1).
- Binaries are never pinned (`is_forbidden_file`, `BINARY_SUFFIXES`, `BINARY_MAGIC`), nor vendored base-library modules (`vendored_base_module`), `.psd` files, or files over 10 MB (`DEFAULT_MAX_FILE_BYTES`). Everything else is pinned, so data a project reads (images, fonts, puzzle inputs) is in the corpus without a per-repository list.
- `LEFT_OUT_FILES` names files by repository and path that are never written, and a fetch deletes a copy that is there: listings of the official modules' declarations. Add such a file when its name shows what it is; do not open it.
- Reviewed projects keep their own module folders, but nobody opens, searches or quotes a file in a folder named like a base-library module, and lines a diagnostic prints from one are not copied into tests or docs. The folders: `focus-editor/focus` `modules/`, `DavidColson/Photon` `modules/File_Watcher` and `modules/Input`, `UnNabbo/no_api` `modules/vulkan`, `kevinw/sgpu` `modules/Metal`, `kooparse/ui_builder` `demo/modules/Pixel_Maker/bindings/{D3D11,Metal}`, `kujukuju/JaiWasmGL` `modules/`, `ostef/Vk-Engine` `Modules/ImGui`.
- Every file must hash to its object id, so a truncated download fails instead of being pinned.
- `MODULE_LINKS` symlinks dependencies into consumers' `modules/` and libraries into `corpus/upstream/_modules/` (cases pass `-I ../../_modules`). A project's submodules are pinned at the commit it records (`SUBMODULE_SOURCES`) and linked at their submodule paths, so `#import "tbx/math"` finds the toolbox modules under `jai-toolbox--tbx/` or `_modules/tbx/`. A submodule whose repository is not public cannot be fetched; the case that needs one says so in its reason. `SOURCE_PREFIXES` limits a repository to some directories; `MAX_FILE_BYTES` raises the size cap for one repository.
- A fetch deletes files that are not in the pinned tree (module links stay). Nothing checks the tree between fetches, so a build that writes into the corpus leaves its outputs there, and a copy to another machine carries them along. Restore the repository with `fetch_upstreams.py --only OWNER/REPO` and give the case a `setup` step that avoids the write.

## Projects that used jacket

A project written with jacket may copy its standard library, so it measures nothing and is not in the corpus. The rules and lists are the citation ones (`tools/sources/exclusions.py`): an owner or repository in `docs/sources/excluded-owners.tsv`, a `jacket.toml`, or the word `jaic`, unless `docs/sources/allowed-repos.tsv` lists the repository. The fetcher refuses a listed repository, and checks every new commit before writing it; `discover_upstreams.py` leaves such repositories out. Refresh the owner list from the issue tracker with `python3 tools/sources/exclusions.py --refresh --scan corpus/upstream`, then remove any project `test_star_corpus.py` names.

## Sweep cases

Each entry of `corpus/upstreams.json` holds the repository'"'"'s pin, its `cases` (one per line) and its `smoke` checks. A case is listed under the repository it reads; its `path` starts with that repository'"'"'s folder (`owner--repo`), or for a driver case that writes its own `files`, the first `link` names the repository. The file is hand-edited except for the pin fields, which `fetch_upstreams.py` rewrites in a fixed layout and keeps the lists intact.

```json
{"repository": "o/r", "revision": "<sha>", "latest_jai_change": "...", "source_of_truth": "...", "selection": "recent-source", "file_count": 12,
 "cases": [{"id": "r-tests", "path": "o--r/tests.jai", "mode": "run"}],
 "smoke": [{"id": "r", "steps": [{"name": "build", "kind": "jaic", "argv": ["main.jai"]}]}]}
```

Working entry points are cases, run by the sweep ([testing](testing.md)). Heavy ones use `check` mode, with `setup` commands for prerequisites.

```json
{"id": "ttwj-16-16.3-enum-specified", "mode": "run",
 "path": "Ivo-Balbaert--The_Way_to_Jai/examples/16/16.3_enum_specified.jai",
 "expect": {"stdout_ordered": ["enum 'Direction' is", "specified"],
            "source": "The_Way_to_Jai `// =>` annotations, lines 20, 22, 26"}}
```

- `expect` values must come from the project (docs, tests, golden outputs), never from jaic's output, which only freezes current behaviour.
- `only` (platform names) and `only_reason`: reported as unavailable elsewhere instead of failing. `tools/corpus/select_upstream_cases.py --platform linux-x64|windows-x64` selects them for CI, so a new platform-only case needs no workflow edit. A case still awaiting review may use `only` to leave out hosts it does not build on, but never names `windows-x64`, where a runner whose sandbox does not work runs cases unconfined.
- A module that declares `#module_parameters` cannot be a case's main file. Give the case a driver: a short program under `tools/corpus/upstream-drivers/` that does `#import,dir "owner--repo";`, listed in `files` with the repository in `link` and `"copy": []`, so the module is checked the way a program imports it.
- `setup` runs once in the case's scratch copy before the sweep, and a step that fails fails the case. Change text with `{"edit": "a.jai", "replace": "old", "with": "new"}` (every occurrence; the text must be there) or `{"append": "a.jai", "text": "..."}`, not `sed`; paths start at the entry point's folder. A list is a command: `{jaic}` is the compiler under test (`focus-native-build` builds its macOS rendering view with it), and `{jacket}` is the `jacket` built beside `--jaic`, run with the user's git configuration ignored: `["{jacket}", "migrate", "--apply", "--allow-no-vcs", "."]` rewrites a project written for an older Jai ([migrate](../../tools/jacket-migrate.md)), so the case tests the migrated code.
- `interpreter_only` with a reason: only the interpreted sweep runs the case; the native sweep lists it as not run. Use it when the expected text is printed at compile time (`#run`, a build program) or the program links a library that is not built for the host.
- `disabled` with a reason: the case is skipped and counted separately. The reason names what blocks it today.
- `why_check`: one line on why a `check` case isn't promoted to `run`.
- `jaic_sweep.py --include-disabled` runs the disabled cases too, to check that their reasons still hold. Reason prefixes: `unpinned-dependency` (a module no pinned repository or stdlib provides), `needs-platform`, `needs-native-lib`, `needs-data`, `needs-build-script`, `not-standalone` (a file only an importing program can check), `jaic-gap` (a construct other public code uses that `jaic` does not accept yet) and `upstream-broken` (no other public code uses the construct), and `needs-older-version` (written for an earlier version of a library or module interface that the corpus's bindings or stdlib have moved past).
- `JAIC_UPSTREAM_CASES=<file>` reads cases from another manifest or from a plain JSON list of cases, for triage.
- A case that uses `#target_features` passes with a warning.

## Nightly sweep

`.github/workflows/upstream-corpus.yml` runs every enabled case of `corpus/upstreams.json` each night, on Linux (bwrap, windowed programs under `xvfb-run`) and macOS (`sandbox-exec`, windowed programs only built), in four shards each. Each shard sweeps interpreted, then natively for `run` cases (`--native --mode run`). Run cases must exit 0 and match their `expect`. `$GITHUB_STEP_SUMMARY` counts outcomes per mode and lists failures, and the `--results` files are uploaded as artifacts.

The same workflow's `format` job runs `tools/corpus/check_format_idempotent.py`: it formats a scratch copy of every corpus `.jai` file twice with jaifmt and fails, naming the files, when the second run changes any. It only reads the corpus; nothing is compiled. Run it locally with `python3 tools/corpus/check_format_idempotent.py`.

```sh
python3 tools/differential/jaic_sweep.py --jaic target/release/jaic --shard 1/4 --results out.json upstream
python3 tools/corpus/sweep_summary.py interpreted=out.json
```

## Smoke tests

`tools/corpus/upstream_smoke.py` builds each project with its own entry point and runs it unattended. Checks are the `smoke` lists of `corpus/upstreams.json` (validated by `test_upstream_smoke.py`); CI runs them in the `upstream-smoke` job.

```sh
python3 tools/fetch_upstreams.py --only $(python3 tools/corpus/upstream_smoke.py --jaic x --projects)
python3 tools/corpus/upstream_smoke.py --jaic target/release/jaic
python3 tools/corpus/upstream_smoke.py --jaic target/release/jaic --filter focus -v
```

Each check copies its project into a scratch directory and runs steps in order. Step `kind`: `jaic` (`outputs` must exist, `contains`/`ordered`/`not_contains`), `run` (default; `stdin`, `exit`), `gui` (still running after `seconds`, and the screen changed), `serve` (free port via `{port}`, fetch `get`), `lsp` (`initialize` over stdio). `needs`, `only` and `skip` limit steps; a check with no steps is a documented skip. Servers, editors and games need `serve` or `gui`, never a bare `run`. GUI programs run under `xvfb-run` on Linux, with Mesa's software `opengl32.dll` beside them on Windows. A bare X server has no window manager, so before a `gui` step the check creates the atoms a window manager would (`desktop_atoms` in `upstream_smoke.py`) and holds them for the step; a program that only looks atoms up would get atom 0 and be stopped by `BadAtom`.

A check's `setup` edits the scratch copy of its project before the steps, in the `edit` and `append` forms of a case's `setup` (commands are not taken), with paths from the project's folder. It is for an upstream line that jaic rejects on purpose, so that the rest of the project is still built and run.

A check that fails on purpose, because jaic applies a strict rule, records it in `expected_failure`: `{"reason": "...", "output_contains": "..."}`, or a map from platform name (or `"*"`) to that. While the check fails with output containing `output_contains` its status is `xfail` and the job stays green. A failure with other output is `FAIL`. A check that passes is `XPASS` and fails the job until the entry is removed. The summary line counts `xfail` and `XPASS`.

Some projects only type-check (they need a database, a GPU, prebuilt binaries or another OS, or the upstream is broken); the reason is recorded in the check or case.

## Sandbox

Compiling a project runs its compile-time code, so `jaic_sweep.py upstream` and `upstream_smoke.py` run every `jaic` invocation, setup command and executable through `tools/bench/sandbox.py`: no network, writes only to the case's scratch copy, reads limited to the system, the `jaic` build tree, `stdlib/`, `JAIC_NATIVE_LIBS`, `corpus/upstream` and the case's own temporary folders. macOS uses `sandbox-exec`, Linux `bwrap`. Servers and X11 clients get loopback (`Sandbox(loopback=True)`). A case that builds, has `setup` steps, or is a `run` case built natively (`--native`) works in a scratch copy of its project, so a build program may write `.build/` and objects beside its source.

`corpus/upstream` sits inside the repository, whose `jacket.toml` jaic would otherwise find above a program and apply, or fail to read inside the sandbox. `fetch_upstreams.py`, `jaic_sweep.py` and `upstream_smoke.py` write an empty `jacket.toml` at the upstream root (`repo_output.mark_upstream_standalone`), so every case compiles as a standalone project.

Windows uses an AppContainer: the prefix is `tools/bench/contain.py`, which starts the command in the container. Where no sandbox works, runs are unconfined on CI runners only: `tools/corpus/upstream_sandbox.py` refuses outside `CI` unless `--no-sandbox` is passed. Add extra reads or writes as exact paths, never by opening the sandbox wholesale. Tests: `test_upstream_sandbox.py`.

## Star-qualified and recent repositories

Two lists hold repositories nobody on this project has reviewed:

- `STAR_REPOSITORIES`: every repository with at least `STAR_THRESHOLD` (5) stars that contains Jai, whenever it last changed. GitHub often labels Jai repositories C, C++ or nothing, so the search is by `.jai` files, not by `language:Jai` alone.
- `RECENT_REPOSITORIES`: repositories with fewer stars whose Jai source changed since `--since`. Only those where Jai is the substance are listed (a fifth of the files, or 20 or more `.jai` files, and fewer than 1500 files in all).

They are unreviewed:

- **Scan first.** `tools/corpus/scan_upstream.py [owner--repo ...]` reads the pinned files (never runs anything) and prints a per-repository risk: process spawning, networking, deletes, credential paths, environment access, unusual `#foreign_library`, `#asm`, encoded blobs, binaries. A finding in a `#run` or build program is build-context and rated higher. Exit 1 means a `high` finding.
- **High risk is read, not skipped.** A repository with a `high` finding is pinned only after a person has read those lines.
- **No licence needed.** A repository with no licence file is pinned like any other: its files are fetched for testing, never committed or redistributed. Repositories that used jacket are excluded (below).
- **Excluded** (`EXCLUDED_REPOSITORIES`): jaithon (its own language), this repository, repositories whose `.jai` files are incidental, vendored copies of base-library modules, forks of pinned upstreams, and mostly-binary repositories.
- **Review gate.** A new star repository's cases carry `"review": "pending"` until someone has read the code they reach. Pending cases are never selected for unconfined jobs and run only inside the sandbox. `test_star_corpus.py` enforces this.

## Keeping pins current

`tools/corpus/corpus_updates.py` compares every pin with its repository's default branch head and moves pins. It needs `GH_TOKEN` or `GITHUB_TOKEN` and clones nothing; the daily Scheduled checks page lists the result.

```sh
python3 tools/corpus/corpus_updates.py status          # table, newest change first
python3 tools/corpus/corpus_updates.py status --json
python3 tools/corpus/corpus_updates.py diff owner/repo --stat
python3 tools/corpus/corpus_updates.py diff owner/repo
python3 tools/corpus/corpus_updates.py pull owner/repo
python3 tools/corpus/corpus_updates.py pull --all-changed --jobs 8 --sweep --jaic target/release/jaic
```

- `status` lists each repository that moved with its commits behind, the number of changed pinned files (the files `fetch_upstreams.py` would pin: a binary or vendored base module does not count), the date of its newest commit and a compare link. Deleted or private repositories are marked `missing`. Dependencies held at a consumer's submodule commit (`SUBMODULE_SOURCES` in `fetch_upstreams.py`, each naming its consumer and the submodule's path) are not listed. After a consumer's pin moves, `fetch_upstreams.py --only OWNER/REPO --update` pins the dependency at the commit the consumer's new tree records, with no commit to edit by hand.
- `diff` shows only the pinned files between the pin and the head, from the fetcher's bare cache; `corpus/upstream` is not touched.
- `pull` runs `fetch_upstreams.py --only ... --update`, then lists the cases of `corpus/upstreams.json` that read those repositories and the sandboxed sweep command for them. `--jobs` fetches that many repositories at once (default 4). With `--sweep` it runs those cases before and after the move and prints the cases that newly fail and newly pass. Commit `corpus/upstreams.json` when the result is acceptable.
- `status` covers the repositories that follow their default branch; those held at a consumer's submodule commit are counted separately in the summary, and new ones are found by the searches under "Adding projects".

## Adding projects

- **Add a project:** add it to `REPOSITORIES`, `DEPENDENCIES` or `LIBRARIES`, run `fetch_upstreams.py`, commit `corpus/upstreams.json` (never `corpus/upstream/`), add `cases` to its entry, and a `smoke` check if it can run. Prefer projects that check themselves.
- `INVENTORY_REPOSITORIES`: repositories from the GitHub inventory of public Jai code, neither listed nor excluded. Unreviewed, held to `--since`. Repositories with a `high` scan finding are left out of the list until read, and their directories stay in the root.
- **Add a star or recent repository:** append to `STAR_REPOSITORIES` (5 or more stars) or `RECENT_REPOSITORIES`, fetch, run `scan_upstream.py`, read any `high` finding, then add `"review": "pending"` cases.
- **Find candidates:** `python3 tools/corpus/discover_upstreams.py` (`--days N` or `--since DATE`, `--json`). It searches repositories GitHub labels Jai with 0 to 4 stars and with 5 or more, code search for `.jai` files under any label, and the links of `Jai-Community/awesome-jai`; keeps those pushed within the last 30 days; drops everything `fetch_upstreams.py` lists, excludes or pins as a dependency or submodule; and keeps those where Jai is the substance (a fifth of the files, or 20 or more `.jai` files, and fewer than 1500 files in all). It prints each with stars, push date and `.jai` count and pins nothing. Code search waits out the rate limits GitHub states, for up to 20 minutes in all; past that it stops and the result is marked partial (`"partial": true` in `--json`), and a size bucket ends after 6 pages or at its first page with no new repository. Each bucket's query leaves out the repositories that filled the pages before it, since a dozen of them hold half of all `.jai` files, and the check for the word `jaic` reads the candidate's archive, so neither spends the code search limit. A daily workflow (`discover-upstreams.yml`) writes the same list to its job summary and saves the `--json` result as the `discovered` artifact, which the Scheduled checks page shows as "New repositories". Append what is worth pinning to `STAR_REPOSITORIES` (5 or more stars) or `RECENT_REPOSITORIES` (0 to 4 stars, Jai source pushed within 30 days, passes the substance rule), and add the incidental ones to `EXCLUDED_REPOSITORIES`.
- **Try it:** the entry point is usually `first.jai` or `build.jai`. Try `jaic -check`, then build, then run. Classify: passes; jaic or stdlib bug (reduce to a test under `tests/compiler/regressions/` and fix); needs native libraries or another platform; broken upstream.
- Verify on every platform before trusting a smoke check: `-os` flags only type-check. Push a `tmp/...` branch, run CI, delete it.

Needs Python 3.11+ and network access to GitHub; `gh` for searching; clang for cases that compile vendored C. Native libraries come from native libraries (`JAIC_NATIVE_LIBS`).

## Standard library references

`tools/corpus/stdlib_references.py` checks every case of `corpus/upstreams.json`, and entry points of the other projects (under `corpus/upstream` and the cloned reference repositories), with `jaic -check -emit_references` inside the sandbox above. It collects the standard library declarations each project's own files use. A project that does not check is skipped and listed in `units.jsonl`.

```sh
python3 tools/corpus/stdlib_references.py --jaic target/release/jaic --out refs
python3 tools/corpus/stdlib_references.py --jaic target/release/jaic --out refs --filter focus --jobs 2
```
