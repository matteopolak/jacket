# Compiler benchmarks on the wiki

The wiki's [Benchmarks](https://github.com/matteopolak/jacket/wiki/Benchmarks) page shows how fast `jaic` compiles real Jai projects and how fast the programs it builds run, on each platform a maintainer has recorded. Results are never committed to the repository; `tools/bench/wiki.py` records a result on a machine and publishes it to the wiki.

```sh
PYTHONPATH=tools python3 tools/bench/wiki.py record                  # writes target/bench/wiki-<platform>.json
PYTHONPATH=tools python3 tools/bench/wiki.py publish target/bench/wiki-macos-arm64.json
PYTHONPATH=tools python3 tools/bench/wiki.py render WIKI_CHECKOUT    # the page alone
```

## The programs

`record --list` prints the set, defined in `tools/bench/wiki_set.py`. Every program but `hello` comes from a public Jai project in the [upstream corpus](upstream-corpus.md).

| Program | Kind | What it is | Source |
|---|---|---|---|
| `hello` | start-up | one print statement: the fixed cost of a build | this repository |
| `focus` | compile | a code editor with its own UI and renderer (96k lines) | focus-editor/focus |
| `forbear` | compile | a UI library and its playground app (12k lines) | gabrielmfern/forbear |
| `jails` | compile | a language server for Jai (10k lines) | SogoCZE/Jails |
| `jaison-tests` | compile | the test suite of a JSON library | rluba/jaison |
| `ray-tracer` | run | a ray tracer that prints a 1080-pixel-wide image as text | 4iwen/raytracing |
| `hashlife-tests` | run | the self-checks of a Game of Life engine | danieltan1517/game_of_life_hashlife |
| `hashlife-acorn` | run | the same engine stepping the Acorn pattern for 600 frames | danieltan1517/game_of_life_hashlife |
| `jai-crypto-run` | run | SHA-2 and MD5 over a generated buffer | smari/jai-crypto |
| `jai-xml-run` | run | parsing and writing a generated XML document | smari/jai-xml |
| `jaison-run` | run | parsing and writing a generated JSON document | rluba/jaison |

Compile programs are timed in `check`, `build` and `optimized` modes where the project builds in them. A run program is built once, then its executable runs `--repeat` times after `--warmup` runs, from the `build` and the `optimized` build. A run program needs no input, no window and no network, finishes by itself and prints the same output every time; the harness checks that the builds of different code generators print the same. The three `*-run` programs are drivers in `benchmarks/runtime-projects/` that call a corpus library over generated data; the others are the projects' own programs, run on the data in their folders.

The synthetic generated programs and the small compile-time programs are not in the set: they say little about real code. `hello` stays as the fixed cost every build pays.

## Code generators

A `build` or `optimized` row, and every run row, is recorded once per code generator the build supports, and the result says which one built it. `record` asks the `jaic` for its code generators instead of assuming a list: the names come from the usage error of `jaic -backend`, and a name counts for a mode only when a one-line program builds with that code generator in that mode, as `-verbose` reports. So a build without TPDE has no TPDE rows, and Cranelift has no `optimized` rows because LLVM writes optimized builds. A `check` generates no code and has the backend `none`.

If a build still comes from another code generator than the one asked for (a program Cranelift cannot write is written by LLVM), the row is not recorded for the one asked for and the page lists it under "Not recorded" with the reason jaic gave. `--backends llvm` records only the named code generators.

## Recording

`record` times one `jaic` and names it in the result:

- `--jaic target/release/jaic` times the build of this checkout, at its commit. Build it in the release profile first (`just build`). It uses the checkout's `stdlib/` and the native libraries built for the checkout, and `record` refuses when tracked files have uncommitted changes, because the commit would not describe the build. The page shows it as `main@<commit>`, linked to the commit.
- `--release v0.45.0` times a published release (default when neither option is given: the latest). Release archives are built with profile-guided optimization and are the same bytes on every machine. The archive for the platform is downloaded from the release, checked against its `SHA256SUMS`, and kept in the download cache; its `jaic` uses the standard library shipped beside it.

The two options exclude each other. Record every platform on the page at the same commit or release, so the columns compare like with like. `publish` refuses a file that names neither a release nor a commit. It also needs the harness requirements from [benchmarks](benchmarks.md) and the corpus ([upstream corpus](upstream-corpus.md)).

The corpus is untrusted, so every compile and every run is inside the [benchmark sandbox](benchmarks.md) (`sandbox-exec` on macOS, `bwrap` on Linux, an AppContainer on Windows). `record` refuses `--no-sandbox` when a selected row comes from the corpus, and on a machine that cannot sandbox it stops and says what to install. `--only hello --no-sandbox` is the one way to run without it.

Each result is five timed runs after one warm-up run (`--repeat`, `--warmup`), and the file records both. A full record on an Apple M5 takes under 5 minutes: the check, build and optimized rows of the four projects, and the runs of the six run programs, each in both builds and every code generator. `focus` optimized is the longest compile at about 5 s. Close other programs first, plug in a laptop, and do not run builds alongside. `--only ray-tracer/build` records a subset for a quick check, with `--repeat 1 --warmup 0`.

The file holds, per program, mode and code generator, the median, minimum and maximum of wall time, CPU time and peak memory, the median of each `jaic -timings_raw` stage (front end, compile-time execution, codegen, link, other), source lines per second through the front end and the whole compile, the program's size (lines, procedures, types) and its executable size. A row that failed is recorded as failed with a short reason, and `record` exits 1.

The `host` block has the OS and version, architecture, CPU model, physical cores and threads, RAM, and the disk kind of the temp folder (where the builds run). A value the machine will not tell is `null`:

| OS | Probes |
|---|---|
| macOS | `sw_vers`, `sysctl` (`machdep.cpu.brand_string`, `hw.physicalcpu`, `hw.logicalcpu`, `hw.memsize`), `df` and `diskutil info -plist` |
| Linux | `/etc/os-release`, `/proc/cpuinfo`, `/proc/meminfo`, `nproc`, `findmnt` and `lsblk` for the disk, `/sys/block/<disk>/queue/rotational` |
| Windows | one PowerShell script: the CPU and OS from the registry, cores and installed memory from kernel32, the disk's bus and seek penalty from a storage query on the volume |

The probes are in `tools/bench/wiki_host.py`. Nothing else about the machine is recorded: no paths, user or host names, addresses or serial numbers. Text taken from the compiler is scrubbed of paths, and `record` refuses to write a file that still names the home folder, the checkout, the temp folder, the user or the host.

## Publishing

`publish` clones `https://github.com/matteopolak/jacket.wiki.git`, stores the file as `benchmarks/<platform>.json` (`macos-arm64`, `linux-x64`, `windows-x64`, ...), regenerates `Benchmarks.md` from every file in `benchmarks/`, commits `Benchmarks: <platform>` when something changed, and pushes. If another platform pushes first, it starts again from a fresh clone, up to three times.

- It needs write access to the wiki: a token in `GH_TOKEN` or `GITHUB_TOKEN` (sent as an HTTP header through git's environment, never on a command line or in output), or your own git credentials when no token is set. `--wiki-url` publishes to another repository.
- If the clone says the repository is not found, the wiki has no pages yet. Create the first page in the web UI (Wiki tab) and publish again.
- Windows: `$env:PYTHONPATH = "tools"; python tools\bench\wiki.py record`, then `publish` the file from the same shell.

## The page

`render DIR` writes `DIR/Benchmarks.md` from `DIR/benchmarks/*.json` and prints its path. The page has an introduction, a hardware table with a column per platform (with the `jaic` build, the date and the number of runs), a table of the programs with their sizes, and one table per statistic:

- Compiling: wall time, CPU time, peak memory, the time of each stage (front end, compile-time execution, code generation, link), source lines per second through the whole compile and through the front end, and executable size.
- Running: run time, CPU time, peak memory and executable size.

Each table has a row per program, mode and code generator and a column per platform. The best value of a row is bold when two or more platforms have one: the lowest time, memory or size, the highest throughput. Rows that failed are listed at the end. The same files always give the same page.

## Other wiki pages

The wiki is written by three tools that must not touch each other's pages: `wiki.py` owns `Benchmarks.md` and `benchmarks/`, `tools/ci/scheduled_report.py` owns `Scheduled-checks.md`, and `tools/wiki/sync.py`, which copies the documentation pages ([wiki](wiki.md)), leaves those two alone.
