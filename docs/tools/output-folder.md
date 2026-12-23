# Output folder

Every jacket command that writes files for a project writes them into one folder, `target/` beside `jacket.toml` unless you move it. `jacket clean` empties it, and a size limit stops it from growing without bound.

## Layout

```
target/
├── .gitignore              # "*": the whole folder is ignored
├── CACHEDIR.TAG            # backup tools skip the folder
├── lock/                   # one lock file per entry, and `folder`
├── out/
│   ├── <platform>/<profile>/   # what jacket build and run write: app, app.dSYM
│   ├── doc/                    # jacket doc
│   └── coverage/               # jacket test --coverage: lcov.info, coverage.html
├── cache/
│   ├── build/<key>/        # one build configuration's object files, IR, exe report
│   └── units/              # what the compiler keeps about the library and the compiled functions between builds, `jacket build` and `jacket run` pass `-cache target/cache/units`; `jacket clean` removes it
├── run/
│   └── <id>/               # that jacket's scratch: jacket test's builds
├── keep/
│   └── bench-baselines/    # jacket bench --save-baseline; never evicted
└── trash/                  # removed entries for the moment their files are deleted
```

The parts of those paths are:

- `<platform>`: the `--target` name, or `<os>-<cpu>` when `-os` or `-cpu` names another machine, or else `host`.
- `<profile>`: the [build profile](build-profiles.md).
- `<key>`: 16 hex digits hashing the `jaic` executable (its path and build id), the platform, the profile and the whole command line. Changing a flag gives that build its own folder, and changing it back finds the old one still there.

`out/` holds only what a command hands to you, under names that stay put, while intermediates live in `cache/`.

jacket owns the names above and nothing else, so it never reads or removes another tool's files in the folder, such as Cargo's `debug/` in a mixed repository. Each directory under `out/`, `cache/build/`, `run/` and `keep/` is an *entry*, of kind `out`, `build`, `run` or `keep`, and entries are what get claimed, sized, evicted and cleaned.

Two caches live elsewhere because every project shares them and they're keyed by toolchain: the jaic cache (`JAIC_CACHE_DIR`: the crash runtime and `jailsp`'s stdlib index) and jacket's user cache (`<user cache>/jacket`, holding test inputs for `--changed`, the doc theme binary and release dates). `jacket clean --user-cache` removes them, and the entries of `JACKET_TEST_DEPS_DIR` when it's set. In a folder that `JAIC_CACHE_DIR` or `JACKET_TEST_DEPS_DIR` names, it removes only what the tools wrote there.

## Which builds use it

`jacket build` and `jacket run` add `-output_path target/out/<platform>/<profile>`, `-intermediate_path target/cache/build/<key>` and `-cache target/cache/units` to jaic's command line, unless the command writes nothing (`-check`, `-interp`, `-deps`, `-help`) or your arguments already place the executable (`-output_path DIR`, or `-exe` with a folder). An `-intermediate_path` of yours replaces just that one. `--target web`, `android`, `ios` and `ios-simulator` use `out/<target>/<profile>` and `cache/build/<target>-<profile>`.

Without a `jacket.toml`, the folder is `target/` beside the entry file being built, with a `.gitignore` in it, and `jacket clean` run there empties it. A build program that sets its own `output_path` still writes its executable there, and workspaces that a metaprogram creates write wherever their options say. `jaic` run without jacket keeps writing beside its output, an unoptimized macOS build putting objects in `.build/`, unless given `-intermediate_path`.

`jacket test` and `jacket bench` build under `run/<id>/test`, which is removed when the run ends, though if a failed test kept its temporary folder, the scratch folder stays as an entry that can be evicted like any other. `jacket doc` writes `out/doc` unless you pass `--out`.

## Choosing the folder and the limit

| Setting | `jacket.toml` | Environment | Default |
|---|---|---|---|
| Folder | `[output] dir` (from `jacket.toml`) | `JACKET_TARGET_DIR` (from the working directory) | `target` |
| Limit | `[output] max-size` | `JACKET_TARGET_MAX_SIZE` | `5 GiB` |


```toml
[output]
dir = "target"          # relative to jacket.toml
max-size = "5 GiB"      # B, KB, MB, GB, TB (powers of 1000), KiB, MiB, GiB, TiB (powers of 1024); 0: no limit
```

A `max-size` or `JACKET_TARGET_MAX_SIZE` that isn't a size is an error naming which of the two it came from.

A folder that holds the project, such as `.` or `..`, is an error, because git ignores everything in the output folder and `jacket clean` removes `out/`, `cache/` and `run/` from it.

A value that isn't a size is rejected before anything is built. (`JACKET_OUTPUT_DIR` is something else: it's the Jacket repository's own build tree, below the toolchain checkout.)

After `build`, `run`, `test`, `bench` or `doc`, if the total is over the limit, jacket removes the least recently used entries until it's down to 80% of it, so the next command doesn't have to do it again, and says how many went and how large they were. It never removes `keep/` entries, entries another jacket is using or ones the current command used, and if that leaves the folder over the limit it says so. An entry's last use is the modification time of its lock file.

There's no watcher process: the folder only grows when jacket writes to it, so that's when jacket checks, including after each run of `jacket test --watch`. A watcher would have to be started, supervised and stopped, and couldn't run in CI or sandboxes that forbid background processes.

## `jacket clean`

```sh
jacket clean                  # remove every entry but keep/; then the folder, if nothing else is in it
jacket clean --dry-run        # print what would go and its size
jacket clean --all            # keep/ too (bench baselines)
jacket clean --kind build     # only one kind: out, build, run or keep (repeatable)
jacket clean --user-cache     # also the jaic cache and jacket's user cache (sizes found by walking them)
```

```text
> clean  dry run
  out        476.8 KiB  1 entry
  cache/build 0 B        1 entry
+ would remove 476.8 KiB from target
```

Entries another running jacket holds stay and are listed. A full clean with nothing in use also removes whatever is left in jacket's folders, then the lock files, and then `target/` itself if no other tool has anything in it.

## `jacket run`

On Unix, `jacket run` replaces itself with your program using `exec`, so signals, the process id and the exit status are the program's. It first clears close-on-exec on its lock file, so the program holds the claim on `out/<platform>/<profile>` until it exits and no other jacket can remove the folder it's running from. On Windows, jacket starts the program and waits, holding the claim itself.

## Lock files

`lock/` has an empty file per entry (`entry-out%2Fhost%2Fdebug` for `out/host/debug`) and one called `folder`, and the OS lock on them (`flock` on Unix, `LockFileEx` on Windows) is the whole protocol. A command locks the file of each entry it uses and holds it while it needs the entry. The OS releases it however the process ends, so a crash never leaves an entry claimed, with no pids, timeouts or heartbeats involved. A second claim of the same entry prints `waiting ... for another jacket that is using ...` and waits, while claims of different entries never do. Eviction and clean only try the lock, and leave anything they can't get. The `folder` lock stops a claim from opening a lock file just as it's being removed: claims hold it shared for that instant, and eviction and clean hold it exclusively while they move entries away.

There's no index, so sizes come from adding up the files of each entry that has a lock file, and a stray file outside any entry isn't counted. An earlier jacket kept a SQLite index, `jacket.sqlite`, which is deleted when the folder is opened. The entries it knew have no lock files, so they aren't counted or evicted until claimed again, though `jacket clean` removes them.

## Removing entries

Removing an entry takes its lock, renames its directory to `trash/<id>-<n>` and removes the lock file, all under the `folder` lock, and only then deletes `trash/`. A rename within a file system is quick however big the directory is, and whoever claims the same path next starts empty, never seeing a half-deleted one. A file system mounted inside the folder makes the rename fail with a cross-device error, and jacket reports it rather than copying. If jacket is killed before the delete, the next eviction or clean finishes it. On Windows a directory with an open file can't be renamed, so that entry stays and counts as in use.
