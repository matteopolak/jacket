# Output folder

Every jacket command that writes files for a project writes them into one folder. By default it is `target/` beside `jacket.toml`. `jacket clean` empties the folder, and a size limit keeps it from growing without bound. A lock file per entry records which running jacket uses it and when it was last used.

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

- `<platform>` is the `--target` name. It is `<os>-<cpu>` when `-os` or `-cpu` names another machine, and `host` otherwise.
- `<profile>` is the [build profile](build-profiles.md)'s name: `debug` by default, `release` with `--release`, or any `[profile.<name>]`.
- `<key>` is 16 hex digits. It hashes the `jaic` executable (path and build id), the platform, the profile and the full command line. Changing a flag gives the build its own `cache/build` entry, so switching back reuses the old one instead of overwriting it.
- `out/` holds only what a command hands you, under names that never change. Intermediates are in `cache/`.
- jacket owns only the names above. It never reads, evicts or cleans anything else in the folder, such as Cargo's `debug/` in a mixed repository.
- Each directory under `out/`, `cache/build/`, `run/` and `keep/` is an *entry*. An entry is the unit that jacket claims, sizes, evicts and cleans. Its kind is `out`, `build`, `run` or `keep`.

Two caches are not in the folder: the jaic cache (`JAIC_CACHE_DIR`, the crash runtime) and jacket's user cache (`<user cache>/jacket`: test inputs for `--changed`, the doc theme binary, release dates). Every project shares them and they are keyed by toolchain, so they stay global. `jacket clean --user-cache` removes them.

## Which builds use it

`jacket build` and `jacket run` add `-output_path target/out/<platform>/<profile>`, `-intermediate_path target/cache/build/<key>` and `-cache target/cache/units` to jaic's command line. They add none of them when:

- The command writes nothing (`-check`, `-interp`, `-deps`, `-help`).
- The arguments place the executable (`-output_path DIR`, or `-exe` with a folder).

Without a `jacket.toml` the folder is `target/` beside the entry file jacket builds (`first.jai`, `build.jai`, `main.jai`, or the file you name), and jacket writes a `.gitignore` there so the folder stays out of version control. A build program that sets its own `output_path` keeps writing its executable there. `jacket clean` in the folder empties it.

An `-intermediate_path DIR` that you give replaces only the intermediates' folder. Workspaces that a metaprogram creates write where their own build options say. Raw `jaic` without jacket keeps writing beside the output, and for an unoptimized macOS build its objects go into `.build/`, unless you give `-intermediate_path`.

`jacket test` and `jacket bench` build in `run/<id>/test`. The folder is removed when the run ends. If a failed test kept its temporary folder, the scratch folder stays as an entry, and eviction can remove it like the others. `jacket doc` writes `out/doc` unless you give `--out`.

## Choosing the folder and the limit

| Setting | `jacket.toml` | Environment | Default |
|---|---|---|---|
| Folder | `[output] dir` (from `jacket.toml`) | `JACKET_TARGET_DIR` (from the working directory) | `target` |
| Limit | `[output] max-size` | `JACKET_TARGET_MAX_SIZE` | `5 GiB` |

`JACKET_OUTPUT_DIR` is unrelated. It is this repository's own build tree (native libraries, test prerequisites), below the toolchain checkout.

## Size limit

```toml
[output]
dir = "target"          # relative to jacket.toml
max-size = "5 GiB"      # B, KB, MB, GB, TB (powers of 1000), KiB, MiB, GiB, TiB (powers of 1024); 0: no limit
```

`JACKET_TARGET_MAX_SIZE` overrides `max-size`. The default is 5 GiB. A value that is not a size is an error that names where it came from, before anything is built.

`build`, `run`, `test`, `bench` and `doc` check the limit when they finish. If the total is over it, jacket removes the entries whose last use is oldest, until the total is at most 80% of the limit. The next command then does not evict again at once. ccache's `max_size` works the same way.

These entries stay, even when that leaves the folder over the limit:

- `keep/` entries.
- Entries another jacket holds.
- Entries the current command used.

The last use of an entry is the modification time of its lock file, which every claim and release sets.

In that case jacket prints a note. Eviction prints how many entries went and their size.

There is no watcher process. The folder grows only when jacket writes to it, and jacket checks the limit right then, by adding up the entries' files. A watcher would be a process to start, supervise and stop, it would sit idle between builds, and it can't run in CI, containers or sandboxes that forbid background processes. Each run of `jacket test --watch` checks the limit.

## `jacket clean`

```sh
jacket clean                  # remove every entry but keep/; then the folder, if nothing else is in it
jacket clean --dry-run        # print what would go and its size
jacket clean --all            # keep/ too (bench baselines)
jacket clean --kind build     # only one kind: out, build, run or keep (repeatable)
jacket clean --user-cache     # also the jaic cache and jacket's user cache (sizes found by walking them)
```

```
$ jacket clean --dry-run
   1.2 MiB  target/out/              2 entries
  48.0 MiB  target/cache/build/      3 entries
  49.2 MiB  would remove from target
```

Entries that another running jacket holds stay and are listed. A full clean with nothing in use also removes anything left in the owned folders, then the lock files, and then `target/` itself when nothing of another tool's is in it.

## `jacket run`

On Unix, `jacket run` replaces itself with the program (`exec`), so signals, the process id and the exit status are the program's. Before the `exec`, it clears close-on-exec on its lock file. The program then holds the lock, and with it the claim on `out/<platform>/<profile>`, until it exits. No other jacket evicts or cleans the folder the program runs from. On Windows, jacket starts the program and waits, holding the claim itself.

## Lock files

`lock/` holds one lock file per entry (`entry-out%2Fhost%2Fdebug` for `out/host/debug`) and one called `folder`. They are empty. The OS lock on them (`flock` on Unix, `LockFileEx` on Windows) is the whole protocol:

- A command claims each entry it uses by locking the entry's file, and creates the entry's directory. It holds the lock until it is done with the entry. The OS releases it when the process ends, however it ends, so a crashed jacket never leaves an entry claimed. No pids, timeouts or heartbeats are involved.
- A second claim of the same entry waits until the first is released. It prints a `waiting` row: `for another jacket that is using ...`.
- Claims of different entries never wait for each other.
- Eviction and `jacket clean` try to lock an entry's file without waiting. An entry they cannot lock is in use, and they leave it.
- The `folder` lock keeps claims from opening an entry's lock file at the moment it is removed. A claim holds it shared for that moment only. Eviction and clean hold it exclusively while they move entries away.

**Sizes.** There is no index. The limit and `jacket clean --dry-run` add up the files of each entry that has a lock file. A file that something other than jacket writes into the folder is not counted unless it is inside an entry.

**Older folders.** An earlier jacket kept a SQLite index, `jacket.sqlite`. This jacket deletes it when it opens the folder. Entries the old index knew have no lock file, so they are not counted or evicted until a command claims them again; `jacket clean` removes them.

## Removing entries

Eviction and `jacket clean` remove an entry in three steps, all inside one hold of the `folder` lock except the last:

1. Lock the entry's lock file, which fails if another jacket holds the entry.
2. Rename its directory to `trash/<id>-<n>`, a name no one else uses, and remove its lock file. A rename within one file system is a metadata change, so this is quick whatever the directory holds. A file system mounted inside the folder makes the rename fail with a cross-device error, and jacket stops with that error instead of copying.
3. After letting go of the `folder` lock, delete `trash/`.

So a command that claims the same path afterwards starts with an empty directory, and a claim never sees half-deleted files. A jacket that is killed between steps 2 and 3 leaves files in `trash/`, which the next eviction or clean deletes. On Windows a directory with an open file cannot be renamed, so that entry stays and counts as in use.
