# jacket

`jacket` is the front door to the toolchain. It runs `jaic`, `jailint`, `jaifmt` and `jailsp`, and it reads `jacket.toml`, the one configuration file they share.

`jacket build <args>` runs `jaic <args>`, passing them on unchanged, single-dash Jai flags included, so you can use it anywhere you would use the tool itself.

```sh
jacket new app                  # create a project (--lib for a library)
jacket build main.jai -o        # jaic main.jai -o
jacket build --release          # the release build profile
jacket check                    # type-check only
jacket run -- --port 8080       # build, then run with these arguments
jacket watch                    # build again when a .jai file changes
jacket test                     # run the tests
jacket lint --fix src           # jailint --fix src
jacket fmt --check              # check the project's formatting
jacket doc                      # build the API reference site
jacket explain type-mismatch    # what a diagnostic code means
jacket upgrade                  # install the latest release
```

## What the project fills in

The project is the nearest folder at or above where you are with a `jacket.toml`. In it:

- With no `.jai` file named, `build`, `check` and `run` take `[project] entry`, or else the first of `build.jai`, `first.jai`, `main.jai`, `src/main.jai` and `module.jai`. A `module.jai` entry is a library, and its `#module_parameters` take their defaults.
- `[project] import-path` becomes `-import_dir`, and `[experimental]` settings become their jaic flags unless you pass them yourself.
- The [build profile](build-profiles.md) becomes jaic flags: `debug` unless you pass `--release` or `--profile NAME`. Your own flags win, and `--print-profile` shows the result without building.
- Output goes to the [output folder](output-folder.md), the executable to `target/out/<platform>/<profile>/`.

Command-line flags win over `jacket.toml`, which wins over the defaults. `jacket config show` prints what is in effect and where each setting came from.

## Commands

| Command | Page |
| --- | --- |
| `build`, `check`, `run` | [the compiler](cli.md) |
| `test`, `bench` | [tests](jacket-test.md), [benchmarks](jacket-bench.md) |
| `doc` | [API sites](jacket-doc.md) |
| `lint`, `fmt`, `lsp` | [jailint](jailint.md), [jaifmt](jaifmt.md), [editors](../editors/language-server.md) |
| `dep` | [dependencies](dependencies.md) |
| `migrate` | [updating old code](jacket-migrate.md) |
| `debugger` | [debugger visualizers](../targets/debugger-visualizers.md) |
| `clean` | [the output folder](output-folder.md#jacket-clean) |
| `new`, `init`, `explain`, `config`, `version`, `upgrade` | this page and the [reference](../reference/tools.md) |
| `completions bash\|zsh\|fish` | prints a completion script (`--tool jaic` for jaic's flags) |

`jacket jaic|jailint|jailsp|jaifmt <args>` runs that tool exactly as given, and any other command runs `jacket-<command>` from `PATH`. jacket finds its own tools only beside itself, not on `PATH`.

`jacket run` runs the executable the compiler reports, even if a build program renamed it. When a build program writes several programs, `run` lists them and runs none, and `--bin NAME` picks one by file name. With `-interp`, jaic runs the program itself.

`--debug-meta` starts a [debugger session for compile-time code](debugging-compile-time-code.md), and `jacket watch --debug-meta` keeps one session across builds.

## Targets

`jacket build --target android` builds an APK ([Android](../targets/android.md)), `--target web` or `web64` builds a WebAssembly page ([web builds](../targets/wasm-target.md#web-builds)), and `ios` builds an [iOS app](../targets/ios.md). An LLVM triple goes to jaic unchanged. A name can also be a built-in board or a table in `jacket.toml`:

```toml
[target.nucleo]
triple = "thumbv7em-none-eabihf"
runner = "flash {exe}"          # `jacket run` starts this; {exe} is the program

[target.dev]
board = "Qemu_Virt_Aarch64"     # an Extensions/Embedded/Boards module
```

A board sets the OS, CPU, triple and linker script, and may bring its runner, which a table of the same name replaces. In a runner, `{args}` stands for test arguments as one word, for emulators that take them through an option (`-append {args}`). A target table can also set `stack-size`, `entry` and `gc-sections` ([toolchain discovery](../targets/toolchain-discovery.md)). [Other targets](../book/other-targets.md) teaches all of this.

`jacket toolchain` lists every target with what this machine has for it, and `jacket toolchain check TARGET` fails and says how to get what is missing. `jacket toolchain add TRIPLE` downloads a Linux target's sysroot or builds a freestanding target's compiler builtins into jacket's cache; `list` and `remove` manage what it fetched.

## `jacket.toml`

Every key is optional, and an unknown key is an error naming the nearest known one. VS Code completes the file through Even Better TOML.

```toml
[project]
entry = ["src/main.jai"]        # string or array
import-path = ["vendor"]        # more module folders

[toolchain]
version = "0.47.0"              # other releases refuse to build, check, test or document

[output]                        # see output-folder.md
max-size = "5 GiB"

[profile.release]               # see build-profiles.md; unset keys keep their defaults
debug-info = false

[target.nucleo]                 # see Targets above
triple = "thumbv7em-none-eabihf"

[format]                        # see jaifmt.md
indent-width = 4
ignore = ["gen/**"]

[lint]                          # see jailint.md
exclude = ["tests/negative/**"]
[lint.rules]
unused_variable = "deny"        # allow | warn | deny
[lint.lifetimes]                 # see jailint.md#lifetime-rules
[[lint.overrides]]              # levels for some paths; a later entry wins
paths = ["tests/**"]
rules = { unused_variable = "allow" }

[test]                          # see jacket-test.md
timeout = 120
[test.profile.ci]
retries = 2
[[test.setup]]
run = "scripts/generate.py"
outputs = ["tests/data.jai"]

[doc]                           # see jacket-doc.md
repo = "https://github.com/me/my_lib"
[doc.format]

[dependencies]                  # see dependencies.md
library = { git = "someone/library", version = "^1.2" }
[resolver]
min-release-age = "3d"
[package]                       # what dependents see
name = "my_lib"

[workspace]                     # see workspaces.md
members = ["modules/*"]

[postgres]                      # read by Extensions/Postgres
managed = true

[experimental]                  # may change between releases
parse-threads = 4
serial-parse = false
codegen-units = 4
```

A `jacket.toml` also inherits the `[format]`, `[doc.format]` and `[lint]` keys it does not set from files above it, in every tool, so a folder of programs can share settings at the top. Keys that name paths stay with the file that wrote them.

## Output style

Status goes to standard error in one shape: a header (`❯ name` and what matters about it), indented rows, on a terminal a live line with a spinner, and a verdict.

```text
❯ hello  test · 4 tests · 8 threads
  ✓ hello::greeting            12 ms
  ○ Io::net                    skipped, no network
  × Basic::parse               31 ms
  ✓ Basic::sort                48 ms
× 2 passed · 1 failed · 1 skipped in 0.31 s
```

`JAIC_DIAGNOSTICS=ascii|unicode` picks the glyphs, and `NO_COLOR` or a pipe turns colour off. Through a pipe, `test` and `bench` keep their rows, while a build prints nothing unless you set [`JAIC_PROGRESS=plain`](cli.md#output).

## Upgrading

`jacket upgrade` replaces the installation you run with the latest release, checked against its published checksums, and leaves it as it was if anything fails. `--check` only reports, `--version X` picks a release and `--yes` skips the prompt. Installs that Homebrew, Nix or an editor manages are refused with the command to use instead. It needs `curl` and `tar`.

Other commands mention a newer release when there is one ([update notice](update-notice.md)). Environment variables are in the [reference](../reference/tools.md#environment-variables).
