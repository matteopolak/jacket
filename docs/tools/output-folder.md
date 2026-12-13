# Output folder

Every jacket command that writes files for a project writes them into one folder. By default it is `target/` beside `jacket.toml`. `jacket clean` empties the folder, and a size limit keeps it from growing without bound. A SQLite index in the folder records what is in it, how big each part is and which running jacket uses which part.

## Layout

```
target/
├── .gitignore              # "*": the whole folder is ignored
├── CACHEDIR.TAG            # backup tools skip the folder
├── jacket.sqlite           # the index (with -wal and -shm beside it while open)
├── out/
│   ├── <platform>/<profile>/   # what jacket build and run write: app, app.dSYM
│   ├── doc/                    # jacket doc
│   └── coverage/               # jacket test --coverage: lcov.info, coverage.html
├── cache/
│   └── build/<key>/        # one build configuration's object files, IR, exe report
├── run/
│   ├── <id>.lock           # one per running jacket
│   └── <id>/               # that jacket's scratch: jacket test's builds
├── keep/
│   └── bench-baselines/    # jacket bench --save-baseline; never evicted
└── trash/                  # removed entries while their files are deleted
```

- `<platform>` is the `--target` name. It is `<os>-<cpu>` when `-os` or `-cpu` names another machine, and `host` otherwise.
- `<profile>` is the [build profile](build-profiles.md)'s name: `debug` by default, `release` with `--release`, or any `[profile.<name>]`.
- `<key>` is 16 hex digits. It hashes the `jaic` executable (path, size, modification time), the platform, the profile and the full command line. Changing a flag gives the build its own `cache/build` entry, so switching back reuses the old one instead of overwriting it.
- `out/` holds only what a command hands you, under names that never change. Intermediates are in `cache/`.
- jacket owns only the names above. It never reads, evicts or cleans anything else in the folder, such as Cargo's `debug/` in a mixed repository.
- Each directory under `out/`, `cache/build/`, `run/` and `keep/` is an *entry*. An entry is the unit that the index sizes, claims, evicts and cleans. Its kind is `out`, `build`, `run` or `keep`.

Two caches are not in the folder: the jaic cache (`JAIC_CACHE_DIR`, the crash runtime) and jacket's user cache (`<user cache>/jacket`: test inputs for `--changed`, the doc theme binary, release dates). Every project shares them and they are keyed by toolchain, so they stay global. `jacket clean --user-cache` removes them.

## Which builds use it

`jacket build` and `jacket run` in a project add `-output_path target/out/<platform>/<profile>` and `-intermediate_path target/cache/build/<key>` to jaic's command line. They add neither when:

- There is no `jacket.toml`. The build is plain `jaic`, with output beside the source.
- The command writes nothing (`-check`, `-interp`, `-deps`, `-help`).
- The arguments place the executable (`-output_path DIR`, or `-exe` with a folder).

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

`build`, `run`, `test`, `bench` and `doc` check the limit when they finish. If the recorded total is over it, jacket removes the least recently used entries until the total is at most 80% of the limit. The next command then does not evict again at once. ccache's `max_size` works the same way.

These entries stay, even when that leaves the folder over the limit:

- `keep/` entries.
- Entries another jacket holds.
- Entries the current command used.

In that case jacket prints a note. Eviction prints how many entries went and their size.

There is no watcher process. The folder grows only when jacket writes to it, and jacket checks the limit right then, with one `SUM`. A watcher would be a process to start, supervise and stop, it would sit idle between builds, and it can't run in CI, containers or sandboxes that forbid background processes. The detached deleter is not a watcher: it starts only when there are files to delete and exits when they are gone. Each run of `jacket test --watch` checks the limit.

## `jacket clean`

```sh
jacket clean                  # remove every entry but keep/; then the folder, if nothing else is in it
jacket clean --dry-run        # print what would go and its size, from the index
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

Entries that another running jacket holds stay and are listed. A full clean with no other jacket running also removes anything left in the owned folders, then the index, and then `target/` itself when nothing of another tool's is in it.

## `jacket run`

On Unix, `jacket run` replaces itself with the program (`exec`), so signals, the process id and the exit status are the program's. Before the `exec`, it clears close-on-exec on its lock file. The program then holds the lock, and with it the claim on `out/<platform>/<profile>`, until it exits. No other jacket evicts or cleans the folder the program runs from. On Windows, jacket starts the program and waits, holding the claim itself.

## The index

`jacket.sqlite`, in WAL mode. Tables:

| Table | Row |
|---|---|
| `meta` | `layout` (the layout version), `reaper` (the holder deleting removed files) |
| `entry` | path in the folder, kind, bytes, created, last used |
| `holder` | one running jacket: its id, pid, start time |
| `lease` | an entry and the holder using it |
| `trash` | an entry removed whose files are not yet deleted |

**Sizes.** When a command finishes with an entry, it sums the sizes of that entry's files once and stores the total. Every size query after that (`jacket clean --dry-run`, the limit) is a `SUM` over `entry`. No command walks the folder. A file that something other than jacket writes into the folder is not counted until its entry is claimed again.

**Holders and leases.** Opening the index creates `run/<id>.lock` and takes an exclusive OS lock on it (`flock` on Unix, `LockFileEx` on Windows). The OS releases the lock when the process ends, however it ends. A holder is therefore alive exactly when nobody else can lock its lock file. No pids, timeouts or heartbeats are involved.

- A command claims each entry it uses (a lease) before touching it.
- A second claim of the same entry waits until the first is released or its holder dies. It prints a `waiting` row: `for another jacket that is using ...`.
- Claims of different entries never wait for each other. There is no lock over the folder.
- A holder found dead has its leases dropped, and the entries it held are measured once.

**Transactions.** Every change is one short `BEGIN IMMEDIATE` transaction, so concurrent jackets serialise only for the length of a transaction. A claim costs about 0.1 ms.

**Layout version.** The index records the layout it was made with. A jacket that finds another version refuses the folder and names the version, rather than reading it as its own. `jacket clean`, or the jacket that made the folder, fixes that. Any layout change bumps the version.

## Removing entries

Removing an entry takes two steps, so a command never waits for file deletion and nothing deletes files that are still in use:

1. **Remove** (eviction or `jacket clean`): in one transaction, an entry with no live lease moves from `entry` to `trash`. Its size stops counting at once. Its files stay where they are.
2. **Delete:** a deleter takes a batch of `trash` rows and, in the same transaction, renames each entry's directory to `trash/<deleter id>-<n>`, a name no one else uses. After the transaction it deletes those directories.

Every state in between is safe:

- An entry is removed only while no live holder leases it, checked in the same transaction that removes it. Claims take their lease in the same kind of transaction, so a removal and a claim never interleave.
- A claim of a path that is still in `trash` deletes the `trash` row in its own transaction and then deletes the old files itself, before it writes. No deleter touches the path after that.
- A deleter only ever deletes directories it renamed to its own name, so a new entry created at the same path after the rename is never touched.
- A rename within one file system is a metadata change on every common file system (APFS, ext4, XFS, Btrfs, NTFS, ReFS, exFAT, NFS, SMB). No data is copied, whatever the directory holds. A file system mounted inside the folder makes the rename fail with a cross-device error, and jacket stops with that error instead of copying.
- On Windows a directory with an open file cannot be renamed. Its row stays in `trash`, and a later pass retries it.
- A deleter that crashes leaves either the `trash` row (the next deleter finds the path gone and drops the row) or its renamed directory (any jacket deletes `trash/<id>-*` once holder `<id>` is dead).

**The detached deleter.** After a command evicts, it starts `jacket internal-empty-trash <folder>`.

- It runs without standard streams, in its own process group, and nothing waits for it. Ctrl-C in the terminal does not reach it.
- It takes the `reaper` role in `meta`. A second deleter that finds a live one exits at once.
- It gives up the role only in a transaction that finds `trash` empty, so rows added at the last moment are never left without a deleter.
- A command that finds rows in `trash` and no live deleter starts one.
- `jacket clean` deletes in its own process, because the folder should be gone when it returns.

## Benchmarks

`crates/jacket-output/benches/contention.rs` measures these operations:

- Opening the index.
- Claims from 1 and N holders, on separate entries and on one shared entry.
- Size queries over 20 000 entries.
- Eviction and deletion.

Threads stand in for processes. Each opens its own index, with its own connection and lock file. `--dir` puts the folder on another file system.

```sh
tools/dev/cargo-slot bench -p jacket-output --bench contention
tools/dev/cargo-slot bench -p jacket-output --bench contention -- --dir "$OTHER_FS" --workers 32
```

On an M-series Mac (APFS, internal SSD), a claim takes 0.1–0.3 ms. The total over 20 000 entries takes 0.5 ms. Evicting all 20 000 takes 61 ms. Deleting their files, which the detached deleter does, takes 6 s. Renames and deletions dominate, at about 0.25 ms each on APFS and 2–3 ms on exFAT.

## Changing it

- **Source:** `crates/jacket-output` holds the layout, index, limit and cleaning. `crates/jacket/src/output.rs` is how the commands use it.
- **A new kind of output**: pick its folder under `out/`, `cache/` or `keep/`, and claim it (`Session::claim`, or `Session::hold` for the whole command) before writing. Add a `Kind` only for a new eviction rule.
- **A layout change**: bump `LAYOUT` in `crates/jacket-output/src/lib.rs`. Old folders are then refused with a message to clean them.
- **Build reuse**: `cache/build/<key>` survives between runs of the same configuration.
- **Tests**: `crates/jacket-output/src/index/tests.rs` (claims, crashes, eviction, deletion, cleaning), `crates/jacket/src/output.rs` (folder, limit, profile, platform, key) and `crates/jacket/tests/output_folder.rs` (the commands end to end).

Dependencies:

- `rusqlite` with `bundled`: SQLite compiled into jacket, so nothing is needed on the machine.
- `rustix` (Unix only): clearing close-on-exec on the lock file for `jacket run`.
- `std::fs::File::lock`: the holder locks.
