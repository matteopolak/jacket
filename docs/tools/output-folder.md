# Output folder

Every jacket command that writes files for a project writes them into one folder, `target/` beside `jacket.toml` by default. A SQLite index in the folder records what is in it, how big each part is and which running jacket uses which part. `jacket clean` empties the folder, and a size limit keeps it from growing without bound. Source: `crates/jacket-output` (layout, index, limit, cleaning) and `crates/jacket/src/output.rs` (how the commands use it).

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

- `<platform>` is the `--target` name, `<os>-<cpu>` when `-os` or `-cpu` names another machine, else `host`.
- `<profile>` is the [build profile](build-profiles.md)'s name: `debug` by default, `release` with `--release`, or any `[profile.<name>]`.
- `<key>` is 16 hex digits hashing the `jaic` executable (path, size, modification time), the platform, the profile and the full command line. Changing a flag gives the build its own `cache/build` entry, so switching back reuses the old one instead of overwriting it.
- `out/` holds only what a command hands the user, under names that never change. Intermediates are in `cache/`.
- jacket owns only the names above. Anything else in the folder (Cargo's `debug/` in a mixed repository) is never read, evicted or cleaned.
- Each directory under `out/`, `cache/build/`, `run/` and `keep/` is an *entry*: the unit the index sizes, claims, evicts and cleans. Its kind is `out`, `build`, `run` or `keep`.

Not in the folder: the jaic cache (`JAIC_CACHE_DIR`, the crash runtime), jacket's user cache (`<user cache>/jacket`: test inputs for `--changed`, the doc theme binary, release dates). They are shared by every project and keyed by toolchain, so they stay global; `jacket clean --user-cache` removes them.

## Which builds use it

`jacket build` and `jacket run` in a project add `-output_path target/out/<platform>/<profile>` and `-intermediate_path target/cache/build/<key>` to jaic's command line. They add neither when:

- there is no `jacket.toml` (the build is plain `jaic`, output beside the source);
- the command writes nothing (`-check`, `-interp`, `-deps`, `-help`);
- the arguments place the executable (`-output_path DIR`, or `-exe` with a folder).

`-intermediate_path DIR` given by the user replaces only the intermediates' folder. Workspaces a metaprogram creates write where their own build options say. Raw `jaic` without jacket keeps writing beside the output (and, for an unoptimized macOS build, its objects into `.build/`), unless given `-intermediate_path`.

`jacket test` and `jacket bench` build in `run/<id>/test`. It is removed when the run ends, unless a failed test kept its temporary folder; then the scratch folder stays as an entry, evictable like the others. `jacket doc` writes `out/doc` unless given `--out`.

## The index

`jacket.sqlite`, in WAL mode. Tables:

| Table | Row |
|---|---|
| `meta` | `layout` (the layout version), `reaper` (the holder deleting removed files) |
| `entry` | path in the folder, kind, bytes, created, last used |
| `holder` | one running jacket: its id, pid, start time |
| `lease` | an entry and the holder using it |
| `trash` | an entry removed whose files are not yet deleted |

**Sizes.** When a command finishes with an entry it sums the sizes of that entry's files, once, and stores the total. Every size query after that (`jacket clean --dry-run`, the limit) is a `SUM` over `entry`; no command walks the folder. A file written into the folder by something other than jacket is not counted until its entry is claimed again.

**Holders and leases.** Opening the index creates `run/<id>.lock` and takes an exclusive OS lock on it (`flock` on Unix, `LockFileEx` on Windows). The OS releases the lock when the process ends, however it ends, so a holder is alive exactly when its lock file cannot be locked by someone else. No pids, timeouts or heartbeats are involved. A command claims each entry it uses (a lease) before touching it. A second claim of the same entry waits, printing `jacket: waiting for another jacket that is using ...`, until the first is released or its holder dies. Claims of different entries never wait for each other; there is no lock over the folder. A holder found dead has its leases dropped, and the entries it held are measured once.

**Transactions.** Every change is one short `BEGIN IMMEDIATE` transaction, so concurrent jackets serialise only for the length of a transaction. A claim costs about 0.1 ms.

**Layout version.** The index records the layout it was made with. A jacket that finds another version refuses the folder and names it, rather than reading it as its own; `jacket clean` or the jacket that made it fixes that. A future layout change (incremental builds, shared compiled modules) bumps the version.

## Removing entries

Removing an entry takes two steps, so a command never waits for file deletion and nothing deletes files that are still in use:

1. **Remove** (eviction or `jacket clean`): in one transaction, an entry with no live lease moves from `entry` to `trash`. Its size stops counting at once; its files stay where they are.
2. **Delete**: a deleter takes a batch of `trash` rows and, in the same transaction, renames each entry's directory to `trash/<deleter id>-<n>`, a name no one else uses. After the transaction it deletes those directories.

This keeps every state safe:

- An entry is removed only while no live holder leases it, checked in the same transaction that removes it. Claims take their lease in the same kind of transaction, so a removal and a claim never interleave.
- A claim of a path that is still in `trash` deletes the `trash` row in its own transaction and then deletes the old files itself, before it writes. No deleter touches the path after that.
- A deleter only ever deletes directories it renamed to its own name, so a new entry created at the same path after the rename is never touched.
- A rename within one file system is a metadata change on every common file system (APFS, ext4, XFS, Btrfs, NTFS, ReFS, exFAT, NFS, SMB): no data is copied, whatever the directory holds. A file system mounted inside the folder makes the rename fail with a cross-device error, and jacket stops with that error instead of copying.
- On Windows a directory with an open file cannot be renamed. Its row stays in `trash`, and a later pass retries it.
- A deleter that crashes leaves either the `trash` row (the next deleter finds the path gone and drops the row) or its renamed directory (any jacket deletes `trash/<id>-*` once holder `<id>` is dead).

**The detached deleter.** After a command evicts, it starts `jacket internal-empty-trash <folder>`. It runs without standard streams, in its own process group (Ctrl-C in the terminal does not reach it) and is not waited for. It takes the `reaper` role in `meta`; a second one that finds a live deleter exits at once. It gives the role up only in a transaction that finds `trash` empty, so rows added at the last moment are never left without a deleter. A command that finds rows in `trash` and no live deleter starts one. `jacket clean` deletes in its own process, since the folder should be gone when it returns.

## Size limit

```toml
[output]
dir = "target"          # relative to jacket.toml
max-size = "5 GiB"      # B, KB, MB, GB, TB (powers of 1000), KiB, MiB, GiB, TiB (powers of 1024); 0: no limit
```

`JACKET_TARGET_MAX_SIZE` overrides `max-size`; the default is 5 GiB. A value that is not a size is an error naming where it came from, before anything is built.

`build`, `run`, `test`, `bench` and `doc` check the limit when they finish. When the recorded total is over it, the least recently used entries are removed until the total is at most 80% of the limit, so the next command does not evict again at once (ccache's `max_size` works the same way). `keep/` entries, entries another jacket holds and the entries the current command used stay, even when that leaves the folder over the limit; jacket then prints a note. Eviction prints how many entries went and their size.

**Why not a watcher process.** The folder grows only when jacket writes to it, and jacket checks the limit right then, with one `SUM`. A watcher would be a process to start, supervise and stop, idle between builds, and it can't run in CI, containers or sandboxes that forbid background processes. The detached deleter is not a watcher: it starts only when there are files to delete and exits when they are gone. `jacket test --watch` already exists, and each of its runs checks the limit.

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

Entries another running jacket holds stay and are listed. A full clean with no other jacket running also removes anything left in the owned folders, then the index, and then `target/` itself when nothing of another tool's is in it.

## `jacket run`

On Unix `jacket run` replaces itself with the program (`exec`), so signals, the process id and the exit status are the program's. Before the `exec` it clears close-on-exec on its lock file. The program then holds the lock, and with it the claim on `out/<platform>/<profile>`, until it exits, so no other jacket evicts or cleans the folder it runs from. On Windows jacket starts the program and waits, holding the claim itself.

## Configuration

| Setting | `jacket.toml` | Environment | Default |
|---|---|---|---|
| Folder | `[output] dir` (from `jacket.toml`) | `JACKET_TARGET_DIR` (from the working directory) | `target` |
| Limit | `[output] max-size` | `JACKET_TARGET_MAX_SIZE` | `5 GiB` |

`JACKET_OUTPUT_DIR` is unrelated: it is this repository's own build tree (native libraries, test prerequisites), below the toolchain checkout.

## Benchmarks

`crates/jacket-output/benches/contention.rs` measures opening the index, claims from 1 and N holders on separate entries and on one shared entry, size queries over 20 000 entries, eviction and deletion. Threads stand in for processes: each opens its own index, with its own connection and lock file. `--dir` puts the folder on another file system.

```sh
tools/dev/cargo-slot bench -p jacket-output --bench contention
tools/dev/cargo-slot bench -p jacket-output --bench contention -- --dir "$OTHER_FS" --workers 32
```

On an M-series Mac (APFS, internal SSD): a claim is 0.1–0.3 ms; the total over 20 000 entries is 0.5 ms; evicting all 20 000 is 61 ms; deleting their files, which the detached deleter does, is 6 s. Renames and deletions dominate, at about 0.25 ms each on APFS and 2–3 ms on exFAT.

## How to change it

- **A new kind of output**: pick its folder under `out/`, `cache/` or `keep/`, and claim it (`Session::claim`, or `Session::hold` for the whole command) before writing. Add a `Kind` only for a new eviction rule.
- **A layout change**: bump `LAYOUT` in `crates/jacket-output/src/lib.rs`. Old folders are then refused with a message to clean them.
- **Incremental builds**: `cache/build/<key>` already survives between runs of the same configuration. Shared pieces (a module compiled once for several builds) would be entries of their own, `cache/unit/<hash>`, with a table of which builds use which unit; eviction would remove a unit once nothing uses it. That is a layout bump.
- **Tests**: `crates/jacket-output/src/index/tests.rs` (claims, crashes, eviction, deletion, cleaning), `crates/jacket/src/output.rs` (folder, limit, profile, platform, key) and `crates/jacket/tests/output_folder.rs` (the commands end to end).

## Dependencies

- `rusqlite` with `bundled`: SQLite compiled into jacket, so nothing is needed on the machine.
- `rustix` (Unix only): clearing close-on-exec on the lock file for `jacket run`.
- `std::fs::File::lock`: the holder locks.
