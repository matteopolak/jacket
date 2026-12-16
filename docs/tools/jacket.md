# jacket

`jacket` is the front door to the toolchain. It runs `jaic`, `jailint`, `jaifmt` and `jailsp`, and it reads `jacket.toml`, the one project config file they share.

## A drop-in for the tools

`jacket build <args>` runs `jaic <args>`. Arguments are forwarded byte for byte, single-dash Jai flags included.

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

Inside a project, `jacket` adds the project's settings to the command:

- With no `.jai` file named, it passes the entry file first. The entry is `[project] entry`, else the first of `build.jai`, `first.jai`, `main.jai`, `src/main.jai`, `module.jai`.
- `[project] import_path` becomes `-import_dir`, before your own flags.
- `[experimental]` settings become the matching jaic flags, unless you passed them yourself.
- The [build profile](build-profiles.md) becomes jaic flags. Choose it with `--profile NAME` or `--release`; the default is `debug`. Each setting applies unless you passed a flag that chooses it. `--print-profile` prints the profile instead of building.
- `jacket fmt` with no path formats the whole project.
- `build` and `run` write into the [output folder](output-folder.md). The executable goes to `target/out/<platform>/<profile>/` and object files go to `target/cache/build/<key>/`. Arguments that place the output (`-output_path`, `-exe dir/name`) keep it where they say.

`run` is `jaic <args>` followed by starting the executable. Arguments after `--` go to the program. With `-interp`, `jaic` runs the program itself.

Tools are found next to the `jacket` executable (symlinks followed), else on `PATH`.

## Commands

- `build`, `check`, `run`, `lint`, `fmt` and `lsp` run the tool of the same name.
- `test`, `bench`, `doc` and `migrate` are [jacket test](jacket-test.md), [jacket bench](jacket-bench.md), [jacket doc](jacket-doc.md) and [jacket migrate](jacket-migrate.md).
- `dep` manages [git dependencies](dependencies.md).
- `new`, `init`, `config`, `toolchain`, `clean` ([output folder](output-folder.md#jacket-clean)), `explain`, `version` and `upgrade` belong to `jacket` and use `--long` flags.
- `jacket jaic|jailint|jailsp|jaifmt <args>` runs that tool verbatim.
- Any other command runs `jacket-<command>` from `PATH`.

Every flag is in the [tools reference](../reference/tools.md).

`jacket explain` prints what a diagnostic code means; see [diagnostics](../compiler/diagnostics.md). `build`, `check` and `run` show jaic's [build status](cli.md#output). `jacket run` adds a `running` row after the build.

`jacket run` and `jacket test` start the executable that jaic reports writing through `JAIC_REPORT_EXE`. A metaprogram can rename that executable. A build that reports none fails with `jaic did not report the executable it wrote`.

### Targets

`jacket build --target android` builds an APK; see [Android](android.md).

`jacket build|check|run --target NAME` (also `-target NAME`) builds for a named target. `NAME` is a `[target.NAME]` table of `jacket.toml` or a built-in board. An LLVM triple still goes to jaic unchanged.

```toml
[target.pico]
triple = "thumbv6m-none-eabi"
runner = "flash {exe}"          # `{exe}` is the built program; `jacket run` starts this instead

[target.dev]
board = "Qemu_Virt_Aarch64"     # builds with Extensions/Embedded/Boards/<board> as a plugin
```

To see what is available, run `jacket toolchain`. It lists every name with its triple, its board, and the linker, libraries and runner this machine has for it. `jacket toolchain check [--tool NAME]... [TARGET]...` exits non-zero and says how to get what is missing. An unknown name fails and suggests the nearest one (`unknown target `pic`; did you mean `pico`?`).

A board adds `+Extensions/Embedded/Boards/<board>` to jaic's command line, so the board's `configure` sets the OS, CPU, triple and linker script. Each board module states its triple and runner as the string constants `triple` and `runner`.

Built-in boards carry a runner (QEMU for `Qemu_Virt_Aarch64`). A table of the same name replaces it.

- `jacket run --target NAME` builds, then starts the runner. It refuses program arguments.
- `jacket test --target NAME` builds the tests for the target and runs each through the runner. On a board it adds the plugin option `tests`, which exports the reset function that runs the tests ([tests on a board](jacket-test.md#tests-on-a-board)).

In a runner, two placeholders are available:

- `{exe}` is the program. When it is absent, the program is put after the runner's words.
- `{args}` is the test arguments as one word, for an emulator that takes them through an option (`-append {args}`). Without `{args}`, the arguments follow the program.

## Output style

Status goes to standard error. Every command that reports progress follows one grammar: a header, info rows, a live line and a verdict. `error:` is bold red, `warning:` is bold yellow, and `help:` and `note:` are green and cyan.

- **Header:** bold `❯ name`, then dim meta: the target and jaic version for a build, `test · 4 tests · 8 threads` for `jacket test`, `bench · baseline main` for `jacket bench`, `new program` for `jacket new`.
- **Rows:** indented two spaces, a dim label (`created`, `next`, `output`, `running`) and a plain value. A build shows a row per phase as it finishes ([jaic's output](cli.md#output)).
- **Live line:** the last line on a terminal, redrawn in place: a spinner, what is running and the seconds so far.
- **Verdict:** replaces the live line: `✓ built debug [unoptimized] in 0.76 s`, or `× failed in front end after 0.11 s  1 error · 1 warning`. Diagnostics print after it.

```text
❯ hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
✓ created hello
```

`jacket run` prints jaic's build output, its verdict, a `running <path>` row, then the program's own output. `jacket test` prints one row per test as it finishes, then the verdict `× 2 passed · 1 failed · 1 skipped in 0.31 s`, then the failures with a `rerun:` line each:

```text
❯ hello  test · 4 tests · 8 threads
  ✓ hello::greeting            12 ms
  ○ Io::net                    skipped, no network
  × Basic::parse               31 ms
  ✓ Basic::sort                48 ms
× 2 passed · 1 failed · 1 skipped in 0.31 s
```

`jacket bench` prints a row per benchmark (time ± spread, throughput, change `▼ 3.1%` in green, `▲` in red, `≈` in gray) and `✓ 2 benchmarks in 4.2 s`.

The glyphs follow the diagnostics renderer's choice: `❯ ✓ × ○ · ▼ ▲ ≈` in a UTF-8 terminal or Windows Terminal, `> + x o . v ^ ~` elsewhere (`JAIC_DIAGNOSTICS=ascii|unicode` overrides). Colour is off with `NO_COLOR` or a pipe, and a pipe gets no live line. When the `jaic` jacket starts is not its own version, jaic adds a `toolchain` row under the header.

## Upgrading

`jacket upgrade` installs the latest GitHub release over the installation that holds the running `jacket`. That is the whole folder, `stdlib/` and `native-libs/` included.

```sh
jacket upgrade                  # latest release; asks first on a terminal
jacket upgrade --check          # only report whether an update exists
jacket upgrade --version 0.20.0 # a specific release, newer or older
jacket upgrade --yes            # no prompt
```

- The install must hold `jaic` and `stdlib/`, so a `cargo build` binary is refused. Homebrew, Nix and the VS Code extension's download folder are refused too, with the command that does own the update.
- The archive is downloaded with `curl` and unpacked with `tar`, so `HTTPS_PROXY` and system certificates work. It is checked against `SHA256SUMS` and staged in `<install>.jacket-new/`. Any failure leaves the install untouched and exits with code 2.
- The swap renames folders on Unix. On Windows it moves entries, because a running `.exe` can't be renamed. The next upgrade removes leftovers. The install folder keeps its name, so `~/.local/bin` symlinks stay valid.
- `GITHUB_TOKEN`, if set, is sent to the API only, to lift the rate limit.
- Other commands tell you when a newer release exists. They read a cache that a background lookup keeps ([update notice](update-notice.md)). `JACKET_NO_UPDATE_CHECK=1` turns the notice off.

## jacket.toml

The project is the nearest directory above the working directory that holds a `jacket.toml`. For `jailsp` it is the nearest one above the open file. Every key is optional. Editors apply config changes on save ([saved configuration](../compiler/saved-configuration.md)).

In VS Code, Even Better TOML gives completion and validation through the schema the extension ships. `node editors/vscode/scripts/build.ts schemas` writes `jacket.schema.json` into the `schemas` folder of the extension, and other editors can point Taplo at that file.

```toml
[project]
entry = ["src/main.jai"]        # string or array; relative to this file
import-path = ["vendor"]       # more module folders (-import_dir)

[toolchain]
version = "0.19.1"              # another jacket release refuses to build this project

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

[target.pico]                   # jacket build --target pico; see Targets above
triple = "thumbv6m-none-eabi"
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

In a [workspace](dependencies.md#workspaces) the member's file is read with its root's `[workspace.*]` tables under it, and `-p NAME` runs a command from one member.

Settings apply in this order: command-line flags, then `jacket.toml`, then defaults. `jacket config show` prints the effective settings and where each came from.

An unknown key is an error in every tool, as an unknown `jailint` rule is. The error names the file, the line and the nearest known key:

```text
unknown setting `lint.max-nestng` in jacket.toml (line 2)
help: did you mean `lint.max-nesting`?
```

A file that is not valid TOML, or has a wrongly typed value, is an error naming the file and line.

## Requirements

`upgrade` needs `curl` and `tar` on `PATH`. The tools `jacket` fronts are separate programs. Environment variables are in the [reference](../reference/tools.md#environment-variables).

## Changing it

- **Source:** `crates/jacket` is the dispatcher. `crates/jacket-config` holds the schema, lookup and entry inference.
- **Targets:** `jacket` embeds the board modules listed in `BOARD_SOURCES` (`crates/jacket/src/target.rs`) and reads their constants. A test keeps the list in step with `stdlib/Extensions/Embedded/Boards`.
- **Diagnostics:** `jacket explain` reads the catalog in `crates/jaic-syntax/src/diagnostics/catalog.rs`.
- **Status lines:** every line is built by `jaic::progress::view::Look` (`crates/jaic/src/progress/view.rs`), so jaic's and jacket's match. jacket's commands open a `status::Run` (`crates/jacket/src/status.rs`): `Run::begin` prints the header, `row` and `line` print rows, `live` draws the live line, and `ok` or `failed` prints the verdict. `status::error` and `status::warning` print `error:` and `warning:` lines; do not print those by hand. `jacket dep` still prints plain text.
- **Toolchain row:** `crates/jacket/src/toolchain/line.rs` passes `JACKET_TOOLCHAIN` to jaic when its version differs from jacket's; jaic prints the row.
- **Colour:** the rule is `jaic::render::color_with`.
- **Upgrade:** `asset_name` in `upgrade/mod.rs` maps platform to archive. A test reads `tests/installers/vectors.json`, so add a platform there first. `managed.rs` detects package managers, `swap.rs` does the swap, and `net.rs` is the `Source` trait the tests fake.
- **A jaic-flag-backed setting:** add the field to `Experimental` in `crates/jacket-config/src/schema.rs`, forward it in `defaults` in `crates/jacket/src/compile.rs`, add a test case there, and rerun `editors/vscode/scripts/build.ts` for the schema.
- **A new section:** add a typed struct in `schema.rs`, with no catch-all map. `parse` rejects unknown keys and `known_keys` feeds the did-you-mean, which a test keeps in step. Read the section from `Loaded`. A tool that validates its own values passes a `Check` to `load_checked`.
- **Entry inference:** `jacket_config::first_entry` and `INFERRED_ENTRIES`. `jaic-cli` and `jailsp` share them, so keep one order.
- **`[format]`:** `FORMAT_SETTINGS` in `schema.rs` is the authority. `jacket fmt` only starts `jaifmt`, which reads the settings itself. `jaifmt` and the browser use the Jai TOML reader in `stdlib/Extensions/Jai_Format`, and `jai_format_sync.rs` fails when the two drift. To add a key, edit the table, `Format` in `schema.rs`, then `Format_Config`, `apply_key` and `FORMAT_KEYS` in `Jai_Format`.
- `crates/jaic` never reads `jacket.toml`. It takes settings as flags from `jacket`, including `-package_import_dir` for each dependency's own `import-path`.
- **Dependencies:** `crates/jacket/src/dep/` holds the commands (see [dependencies](dependencies.md)). `jacket_config::packages` reads what dependencies add to the module search. `jacket`, `jailint` and the compiler tests share it.
- **Crates:** `jacket` depends on `serde`, `toml`, `toml_edit`, `clap` and `serde_json`.
