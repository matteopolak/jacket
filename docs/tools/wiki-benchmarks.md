# Compiler benchmarks on the wiki

The wiki's [Benchmarks](https://github.com/matteopolak/jacket/wiki/Benchmarks) page shows how fast `jaic` compiles on each platform a maintainer has recorded. Results are never committed to the repository; `tools/bench/wiki.py` records a result on a machine and publishes it to the wiki.

```sh
PYTHONPATH=tools python3 tools/bench/wiki.py record                  # a few minutes, writes target/bench/wiki-<platform>.json
PYTHONPATH=tools python3 tools/bench/wiki.py publish target/bench/wiki-macos-arm64.json
PYTHONPATH=tools python3 tools/bench/wiki.py render WIKI_CHECKOUT    # the page alone
```

## Recording

`record` runs the compile harness ([benchmarks](benchmarks.md)) on a fixed set, listed by `record --list` and defined in `tools/bench/wiki_set.py`:

| Workload | Modes |
|---|---|
| `hello` (start-up) | check, build |
| `gen-2k`, `gen-60k` (generated programs) | check, build |
| `gen-10k` (generated program) | check, build, optimized |
| `run-loops`, `insert-meta`, `polymorph-explosion`, `constant-tables`, `stdlib-imports` (`benchmarks/compile/`) | check, build |

It times the `jaic` of a published release, never a local build: release archives are built with profile-guided optimization and are the same bytes on every machine. `--release v0.45.0` picks the release (default: the latest). The archive for the platform is downloaded from the release, checked against its `SHA256SUMS`, and kept in the download cache; its `jaic` uses the standard library shipped beside it. `publish` refuses a file that names no release. It also needs the harness requirements from [benchmarks](benchmarks.md); no corpus download. Each result is five timed runs after one warm-up run (`--repeat`, `--warmup`). The run takes a few minutes, most of it the `gen-60k` builds. Close other programs first, plug in a laptop, and do not run builds alongside. `--only gen-2k` records a subset for a quick check.

The file holds, per workload and mode, the median, minimum and maximum of wall time, CPU time and peak memory, the median of each `jaic -timings` stage (front end, compile-time execution, codegen, link, other), source lines per second through the front end, code generation and the whole compile, the program's size (lines, procedures, types), its executable size and the IR instructions handed to code generation. A workload that failed is recorded as failed with a short reason, and `record` exits 1.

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

`render DIR` writes `DIR/Benchmarks.md` from `DIR/benchmarks/*.json` and prints its path. The page has an introduction, a hardware table with a column per platform, a table of the workloads, an overview table of wall time and peak memory per platform, and one section per platform with wall (and range), CPU, memory, executable size, the stage times and lines per second. The same files always give the same page.

## Other wiki pages

The wiki is written by three tools that must not touch each other's pages: `wiki.py` owns `Benchmarks.md` and `benchmarks/`, `tools/ci/scheduled_report.py` owns `Scheduled-checks.md`, and `tools/wiki/sync.py`, which copies the documentation pages ([wiki](wiki.md)), leaves those two alone.
