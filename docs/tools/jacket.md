# jacket

`jacket` is the front door to the toolchain. It runs `jaic`, `jailint`, `jaifmt` and `jailsp`, and it reads `jacket.toml`, the one config file they all share.

## A drop-in for the tools

`jacket build <args>` runs `jaic <args>`, passing them on byte for byte, single-dash Jai flags included, so you can use it anywhere you'd use the tool itself.

```sh
jacket new app                  # create a project
jacket build main.jai -o        # jaic main.jai -o
jacket build --release          # jaic <entry> -O2 -no_runtime_checks (the release profile)
jacket check                    # jaic -check <entry>
jacket run -- --port 8080       # build <entry>, then run it with --port 8080
jacket test                     # jacket test (see jacket-test.md)
jacket lint --fix src           # jailint --fix src
jacket fmt --check              # jaifmt --check on the project's files
jacket doc                      # API reference site (see jacket-doc.md)
jacket explain type-mismatch    # what a diagnostic code means
jacket clean --dry-run          # what the output folder holds (see output-folder.md)
jacket migrate                  # rewrite old Jai code (prints the diff; --apply writes)
jacket debugger                 # how to load the debugger visualizers (see debugger-visualizers.md)
jacket upgrade                  # install the latest release
```

Inside a project it also fills in what `jacket.toml` says. With no `.jai` file named, the entry goes first: `[project] entry`, or the first of `build.jai`, `first.jai`, `main.jai`, `src/main.jai` and `module.jai`. A `module.jai` entry is a library, so `jaic` gets `-module_entry` and its `#module_parameters` take their defaults. `[project] import-path` becomes `-import_dir` ahead of your own flags, `[experimental]` settings become their jaic flags unless you passed them yourself, and `jacket fmt` with no path formats the whole project.

The [build profile](build-profiles.md) is turned into jaic flags too. It's `debug` unless you pick another with `--release` or `--profile NAME`, a flag of yours beats the profile's setting, and `--print-profile` shows the result without building. `build` and `run` write into the [output folder](output-folder.md), the executable to `target/out/<platform>/<profile>/` and object files to `target/cache/build/<key>/`, with `target/` beside `jacket.toml` (or beside the entry file when there isn't one). If your arguments place the output, with `-output_path` or `-exe dir/name`, it stays where you put it.

`run` builds with `jaic` and then starts the executable, giving it whatever follows `--`. With `-interp`, `jaic` runs the program itself, which for a build file is the first executable it builds. The tools are looked for only beside the `jacket` executable, symlinks followed, and never on `PATH`.

## Commands

`build`, `check`, `run`, `lint`, `fmt` and `lsp` run the tool for the job. `watch` builds, then builds again whenever a `.jai` file in the project or an `-import_dir` folder changes. [`test`](jacket-test.md), [`bench`](jacket-bench.md), [`doc`](jacket-doc.md) and [`migrate`](jacket-migrate.md) have pages of their own, and `dep` manages [git dependencies](dependencies.md). `new`, `init`, `config`, `toolchain`, [`clean`](output-folder.md#jacket-clean), `explain`, `version` and `upgrade` belong to `jacket` itself and take `--long` flags. `jacket jaic|jailint|jailsp|jaifmt <args>` runs that tool exactly as given, and any other command runs `jacket-<command>` from `PATH`. Every flag is in the [tools reference](../reference/tools.md).

`build`, `check` and `run` show jaic's [build status](cli.md#output), and `run` adds a `running` row. `run` and `test` start the executable that jaic reports through `JAIC_REPORT_EXE`, since a metaprogram may have renamed it. A build that reports none fails with `jaic did not report the executable it wrote`.

### Targets

`jacket build --target android` builds an APK ([Android](../targets/android.md)), and `--target web` builds a WebAssembly module and the page that runs it, 32-bit, or with `web64` for Memory64 ([web builds](../targets/wasm-target.md#web-builds)).

`jacket build`, `check` and `run` also take `--target NAME` (or `-target NAME`), where the name is a built-in board or a `[target.NAME]` table in `jacket.toml`. An LLVM triple still goes to jaic unchanged.

```toml
[target.nucleo]
triple = "thumbv7em-none-eabihf"
runner = "flash {exe}"          # `{exe}` is the built program; `jacket run` starts this instead

[target.dev]
board = "Qemu_Virt_Aarch64"     # builds with Extensions/Embedded/Boards/<board> as a plugin
```

`jacket toolchain` lists every name with its triple and board and what this machine has for it in the way of linker, libraries and runner. `jacket toolchain check [--tool NAME]... [TARGET]...` exits non-zero and says how to get what's missing, and a name it doesn't know gets the nearest one suggested.

A board adds `+Extensions/Embedded/Boards/<board>` to jaic's command line, so the board's `configure` sets the OS, CPU, triple and linker script, and each board module states its `triple` and `runner` as string constants. Built-in boards bring a runner (QEMU for `Qemu_Virt_Aarch64`), which a table of the same name replaces.

`jacket run --target NAME` builds and starts the runner, which takes no program arguments. `jacket test --target NAME` builds the tests for the target and runs each through the runner, and on a board it adds the plugin option `tests`, which exports the reset function that runs them ([tests on a board](jacket-test.md#tests-on-a-board)). In a runner, `{exe}` stands for the program, which otherwise goes after the runner's words. `{args}` stands for the test arguments as one word, for an emulator that takes them through an option (`-append {args}`), and without it they follow the program.

## Output style

Status goes to standard error, and every command that reports progress uses the same shape: a header, rows of information, a live line and a verdict.

The header is `❯ name` with what matters after it, such as the target and jaic version for a build, `test · 4 tests · 8 threads` or `new program`. Under it come indented rows, a label and a value each, and a build adds a row for each phase as it finishes ([jaic's output](cli.md#output)). On a terminal the last line is redrawn in place with a spinner, what's running and the seconds so far, and at the end the verdict replaces it: `✓ built debug [unoptimized] in 0.76 s`, or `× failed in front end after 0.11 s  1 error · 1 warning`, with the diagnostics after it. It says `built optimized` whenever what was written is optimized, even if a build file was what asked.

```text
❯ hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
✓ created hello
```

A build program can write several programs. `jacket run` then runs none of them and lists the command for each. `jacket run --bin NAME` picks one by its file name, without `.exe` or `.wasm`; two programs with one name are named by their paths. `-interp` asks the same, and interprets the one picked.

`jacket run` prints the build, a `running <path>` row and then your program's output. `jacket test` prints a row as each test finishes, then a verdict and the failures, each with a line saying how to rerun it:

```text
❯ hello  test · 4 tests · 8 threads
  ✓ hello::greeting            12 ms
  ○ Io::net                    skipped, no network
  × Basic::parse               31 ms
  ✓ Basic::sort                48 ms
× 2 passed · 1 failed · 1 skipped in 0.31 s
```

`jacket bench` prints a row per benchmark with time and spread, throughput and the change from the baseline (`▼ 3.1%` in green, `▲` in red, `≈` in grey).

The glyphs are `❯ ✓ × ○ · ▼ ▲ ≈` in a UTF-8 terminal or Windows Terminal and `> + x o . v ^ ~` elsewhere, and `JAIC_DIAGNOSTICS=ascii|unicode` overrides the choice. `NO_COLOR` or a pipe turns colour off. Through a pipe, `jacket test` and `jacket bench` keep their rows and drop the live line, and the build's header, rows and `running` line are not printed; [`JAIC_PROGRESS=plain`](cli.md#output) prints them. If the `jaic` that jacket starts isn't its own version, a `toolchain` row under the header says so.

## Upgrading

`jacket upgrade` replaces the installation the running `jacket` is in, `stdlib/` and `native-libs/` included, with the latest GitHub release.

```sh
jacket upgrade                  # latest release; asks first on a terminal
jacket upgrade --check          # only report whether an update exists
jacket upgrade --version 0.20.0 # a specific release, newer or older
jacket upgrade --yes            # no prompt
```

It refuses an install without `jaic` and `stdlib/`, such as a `cargo build` binary, and ones that something else updates (Homebrew, Nix, the VS Code extension's download), naming the command that does. The archive is fetched with `curl` and unpacked with `tar`, so `HTTPS_PROXY` and your system's certificates apply, and `GITHUB_TOKEN`, if set, goes to the API only, to lift the rate limit. It's checked against `SHA256SUMS` and staged in `<install>.jacket-new/`, and a failure at any point leaves the install as it was and exits with 2. On Unix the folders are swapped by renaming, while Windows moves the entries one by one, because a running `.exe` can't be renamed, and the next upgrade clears up what's left. One upgrade works on an install at a time, holding the empty file `<install>.jacket-lock` beside it, and `--check` writes nothing. If moving the old files back fails too, the error says where they are, and they stay there. The folder keeps its name, so your links in `~/.local/bin` still work.

Other commands mention a newer release from a cache that a background lookup maintains ([update notice](update-notice.md)), and `JACKET_NO_UPDATE_CHECK=1` stops that.

## jacket.toml

The project is the nearest folder at or above the working directory with a `jacket.toml` (for `jailsp`, at or above the open file). Every key is optional, and editors pick up changes when you save. VS Code completes and validates the file through Even Better TOML using the extension's schema, and other editors can point Taplo at the `jacket.schema.json` that `node editors/vscode/scripts/build.ts schemas` writes into the extension's `schemas` folder.

```toml
[project]
entry = ["src/main.jai"]        # string or array; relative to this file
import-path = ["vendor"]       # more module folders (-import_dir)

[toolchain]
version = "0.19.1"              # another jacket release refuses to build, check, test or document this project

[lint]
exclude = ["tests/negative/**"]
max-nesting = 5

[lint.rules]
unused_variable = "deny"        # allow | warn | deny

[[lint.overrides]]              # levels for some paths; a later entry wins
paths = ["tests/**"]
rules = { unused_variable = "warn", cast-shift-precedence = "allow" }   # compiler warnings too: a code or `compiler`

[format]                        # every jaifmt key, see jaifmt.md
indent-width = 4
ignore = ["gen/**"]

[test]                          # see jacket-test.md
paths = ["libs/parser"]         # folders with a tests/ directory
timeout = 120                   # seconds per test

[test.profile.ci]               # jacket test --profile ci
retries = 2

[profile.release]               # jacket build --release; see build-profiles.md
debug-info = false              # unset keys keep the built-in release values

[target.nucleo]                 # jacket build --target nucleo; see Targets above
triple = "thumbv7em-none-eabihf"
runner = "flash {exe}"

[doc]                           # jacket doc's site, see jacket-doc.md
path = "src/my_lib"
repo = "https://github.com/me/my_lib"

[dependencies]                  # jacket dep add/update/sync; see dependencies.md
library = { git = "someone/library", version = "^1.2" }

[resolver]                      # how jacket dep picks versions
min-release-age = "3d"
seed = "k3v9q2xh"

[package]                       # what this repository says when others depend on it
name = "my_lib"
jacket-version = ">=0.40"

[workspace]                     # several packages in one repository; see dependencies.md#workspaces
members = ["modules/*"]         # each folder holds a jacket.toml
[workspace.lint]                # tables here apply to every member; a member's own keys win
max-nesting = 4

[postgres]                      # read by Extensions/Postgres
managed = true

[experimental]                  # may change between releases; each is a jaic flag
parse-threads = 4
codegen-units = 4
```

In a [workspace](dependencies.md#workspaces), a member's file is read on top of its root's `[workspace.*]` tables, and `-p NAME` runs a command in one member. A `jacket.toml` also inherits any `[format]`, `[doc.format]` and `[lint]` keys it doesn't set from the files above it, nearest first, in every tool, so a folder of programs can keep shared settings at the top and a small `jacket.toml` per program. `[format] ignore`, `[lint] exclude` and `[[lint.overrides]]` name paths and so stay with the file that wrote them.

Command-line flags win over `jacket.toml`, which wins over the defaults, and `jacket config show` prints what's in effect and where each setting came from. An unknown key is an error in every tool, naming the file, line and nearest known key:

```text
unknown setting `lint.max-nestng` in jacket.toml (line 2)
help: did you mean `lint.max-nesting`?
```

A file that isn't valid TOML, or gives a value the wrong type, is an error at its line too.

`upgrade` needs `curl` and `tar` on `PATH`. Environment variables are listed in the [reference](../reference/tools.md#environment-variables).
