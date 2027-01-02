# Output folder

Every jacket command that writes files for a project writes them into one folder, `target/` beside `jacket.toml` unless you move it. `jacket clean` empties it, and a size limit keeps it from growing without bound.

## Layout

```text
target/
├── out/
│   ├── <platform>/<profile>/   # what jacket build and run write
│   ├── doc/                    # jacket doc
│   └── coverage/               # jacket test --coverage
├── cache/
│   ├── build/<key>/        # object files of one build configuration
│   └── units/              # the module cache
├── run/                    # scratch of running commands, such as test builds
└── keep/bench-baselines/   # jacket bench --save-baseline
```

`<platform>` is the `--target` name, `<os>-<cpu>` for another machine, or `host`. `<profile>` is the [build profile](build-profiles.md). The folder ignores itself in git, and jacket never reads or removes another tool's files in it, such as Cargo's.

## Which builds use it

`jacket build` and `jacket run` point jaic's executable, object files and module cache into the folder. They leave paths alone where your arguments already set them (`-output_path`, `-intermediate_path`, or `-exe` with a folder), as does a build program that sets its own `output_path`. Without a `jacket.toml`, the folder is `target/` beside the file being built. `jaic` run on its own writes beside its output.

Two caches are shared by every project and live in your cache folder instead: jaic's (`JAIC_CACHE_DIR`) and jacket's (`jacket/`, with test inputs and release dates).

## The module cache

Under `jacket build` and `jacket run`, the compiler keeps what it learns about the standard library, and the functions it compiled, in `target/cache/units`, so the next build of your program does less work. It is on by default, and `jacket clean` deletes it.

Running the compiler yourself, turn it on with `jaic -cache DIR`, and delete the folder to clear it. `-cache_stats` prints which imported modules the cache could not serve and why.

## Choosing the folder and the limit

| Setting | `jacket.toml` | Environment | Default |
| --- | --- | --- | --- |
| folder | `[output] dir`, relative to `jacket.toml` | `JACKET_TARGET_DIR`, relative to where you are | `target` |
| size limit | `[output] max-size` | `JACKET_TARGET_MAX_SIZE` | `5 GiB` |

```toml
[output]
dir = "target"
max-size = "5 GiB"      # KB, MB, GB, TB are powers of 1000; KiB, MiB, GiB, TiB of 1024; 0 is no limit
```

The folder cannot be the project folder or one above it, since git ignores everything in it. After a command that writes to it, if the folder is over the limit, jacket removes the least recently used entries until it is at 80% of the limit and says what went. It keeps baselines and anything a running command is using. A command that needs an entry another jacket is using waits for it.

## `jacket clean`

```sh
jacket clean                  # everything but keep/
jacket clean --dry-run        # show what would go and its size
jacket clean --all            # bench baselines too
jacket clean --kind build     # one kind: out, build, run or keep (repeatable)
jacket clean --user-cache     # also the shared caches
```

On Unix, `jacket run` replaces itself with your program, which keeps its output folder from being removed until it exits.
