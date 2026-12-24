# VS Code extension

The Visual Studio Code extension, `matteopolak.jacket`, is the fullest of the editor plugins. It has a TextMate grammar and snippets, runs [`jailsp`](language-server.md) (which also carries [jailint](../tools/jailint.md)'s findings and fixes), formats with [`jaifmt`](../tools/jaifmt.md), shows your tests in the test explorer, builds and runs files, and downloads the toolchain if you don't have one. It's published on the Marketplace and Open VSX and as a `.vsix` on GitHub releases, and its source is in `editors/vscode/`. The extension's version and the compiler's are independent.

## Writing code

The grammar colours the file at once, and the server's semantic tokens refine it once it has compiled. A few details come from that split. `@test` and `@bench` notes carry the `test` modifier, so a theme can style them as `decorator.test`, and hovering one says which command runs it. A here-string whose terminator names a language (`#string WGSL ... WGSL`, and likewise GLSL, SQL, JSON, HTML and others) is highlighted as that language if you have its grammar. The exception is a terminator written on a later line, after comments, which TextMate can't see because it reads a line at a time, so that body shows as code. Jai in a comment's ```` ```jai ```` block is highlighted too, but dimmed so that it doesn't read as live code; turn that off with `jacket.comments.dimCode`.

Format Document, Format Selection, format on save and format on type (`editor.formatOnType`, off by default, triggered by `}` or `;`) all go to the server, which runs `jaifmt`. A format that fails is logged in the *jacket Language Server* output rather than popping up. Files of the installed standard library open read-only, so a stray save can't change every program that uses it (`jacket.stdlib.readOnly`).

Where a diagnostic points to further places, such as the call that instantiated a failing procedure, each gets a wavy underline in the `jai.relatedDiagnostic` theme colour, and hovering one shows its note, the whole diagnostic and links to the other places. Turn that off with `jacket.diagnostics.underlineRelated`.

Above each `#insert` are *Show generated code (N lines)* and *Open to the side*, which show the text the last compile produced, either as a peek under the line or in a tab beside the editor. The text is read-only and your file isn't changed. Breakpoints set in it apply when you [debug compile-time code](../tools/debugging-compile-time-code.md#in-vs-code). For `jacket.toml` the server offers [checks, completion and dependency hints](jacket-toml-in-the-editor.md), and with Even Better TOML installed (`tamasfe.even-better-toml`) the file is also validated against the extension's schema.

## Running and testing

*Run File* runs `jacket run` on the open file, and *Build File* and *Check File* run `jaic` on it, each as a task with `jacket.run.arguments` appended. `source.fixAll.jailint` works with `editor.codeActionsOnSave`. The Run button at the top of a `.jai` editor does *Run File*, and its menu has *Debug File* and *Debug Compile-Time Code*. F5 on Linux or macOS runs [`jacket debug`](../tools/debugging-programs.md), which needs [`lldb-dap`](../tools/debugging-programs.md#lldb-dap) and no other extension. In a jacket project it debugs the project, or the open file if it has a `main` of its own, such as an example. On Windows, debugging uses the CodeLLDB extension. Compile-time debugging (`jai-compile-time`) stops at breakpoints in `#run`, metaprograms and build scripts with nothing else installed. Both work without a `launch.json`, on the open file. A file called `build.jai` is treated as a build script, and a file next to one is built through `jacket build`.

*Run* and *Debug* also appear above the `main` of a file that is a program's entry (not in modules or loaded files, and `jacket.codeLens.run` turns them off). An entry named in `jacket.toml` is built by `jacket`, so the project's settings apply, and a file that a build script adds runs through that script. A file that nothing else builds is run with `jacket run` and debugged with `jacket debug` (with `jaic -O0` and CodeLLDB on Windows).

The test explorer lists what `jacket test --list` finds, relisting when you save, and runs tests with `jacket test`, putting each failed check at its file and line. It needs a trusted workspace. The server also puts *Run test* and *Debug test* above each `@test`, though *Debug test* only shows a message, as there's no debug configuration for a single test.

The status bar's *jacket* item shows the memory `jailsp` holds, and in brackets how much of it is in RAM when the two differ by more than about 10%, since the system compresses or swaps what's idle. Its tooltip also says the memory limit, when there is one.

## Debugging settings

F5 needs no `launch.json`. To keep settings, add a `jai` configuration to `.vscode/launch.json`; typing in it completes the settings and the *Jai:* snippets.

```json
{
  "type": "jai",
  "request": "launch",
  "name": "Debug the game",
  "file": "${workspaceFolder}/main.jai",
  "args": ["--level", "2"],
  "env": { "GAME_LOG": "1" },
  "cwd": "${workspaceFolder}/data"
}
```

| Setting | What it sets |
| --- | --- |
| `file` | the file to debug, the one in the editor when left out |
| `args`, `env`, `cwd` | the program's arguments, environment variables and working folder |
| `bin` | which program to debug when a build writes several |
| `stopOnEntry` | stop before `main` |
| `preRunCommands` | lldb commands to run before the program starts |

The rest of this section is about `jacket debug`. On Windows, and in a configuration that names `program`, CodeLLDB takes only `program`, `args` and `cwd`, and shows values and reads expressions its own way.

A breakpoint's condition is an lldb expression, such as `total == 3`, and its hit count stops at that hit. A log point prints its message and lets the program run on; `{total}` in it prints the value.

A failed bounds, null or cast check stops at its line with the check's message. Hover, *Watch* and the debug console read variables, indexes, arithmetic and casts. *Step Into* walks through the body of a macro of the same file.

If `jacket.run.arguments` optimizes the build (`-O2`, `-release`), F5 warns that variables and breakpoints may be missing: remove the argument to debug.

## The toolchain

Each tool is looked for in its setting (`jacket.server.path`, `jacket.compiler.path`, `jacket.formatter.path`, `jacket.jacket.path`), then on `PATH`, then next to `jaic`, and finally in the extension's own download. A configured path that doesn't exist is an error naming the setting. `jacket.toolchain.preferDownloaded` puts the download ahead of `PATH`, and if the `jailsp` on `PATH` is older than the one the extension expects, you're warned once.

When nothing is found, `jacket.toolchain.autoDownload` decides whether to ask, download or do neither. The archive is checked against the extension's [checksum manifest](../maintainers/tools/releases.md#toolchain-manifest), unpacked with the system `tar` and kept in the extension's storage, and older downloads are removed once the new one is in place. A newer release shows a notice once, with the `jacket upgrade` command if your toolchain is your own, or advice to update the extension if it was downloaded ([update notice](../tools/update-notice.md#in-editors)).

## Settings

| Setting | Default | What it sets |
| --- | --- | --- |
| `jacket.server.path`, `jacket.compiler.path`, `jacket.formatter.path`, `jacket.jacket.path` | `""` | where the tools are (`~` and `${env:NAME}` work) |
| `jacket.stdlib.path`, `jacket.stdlib.prelude` | `""` | `JAIC_STDLIB` and `JAIC_PRELUDE` |
| `jacket.stdlib.readOnly` | `auto` | when standard library files open read-only: `auto`, `always`, `never`. `auto` leaves them writable when a folder you have open contains the library |
| `jacket.toolchain.autoDownload` | `prompt` | what happens with no toolchain: `prompt`, `always`, `never` |
| `jacket.toolchain.preferDownloaded` | `false` | whether the download comes before `PATH` |
| `jacket.completion.autoImport` | `true` | whether completing an unimported name adds its `#import` |
| `jacket.completion.callSnippets` | `addParentheses` | what accepting a procedure inserts: `addParentheses`, `fillArguments`, `none` |
| `jacket.diagnostics.underlineRelated` | `true` | whether places a note points to are underlined |
| `jacket.comments.dimCode` | `true` | whether Jai code in comments is dimmed |
| `jacket.indexing` | `""` | what is checked in the background: `programs` (no tests), `all`, `open`; empty asks once per project, and the status bar popover changes it |
| `jacket.inlayHints.closingBraceMinLines` | `25` | how long a block must be to have its closing brace named (`0` for never) |
| `jacket.compileTime.runInEditor` | `true` | whether compile-time code sees the real environment and may start programs |
| `jacket.compileTime.evaluationBudget` | `100000000` | steps one compile-time evaluation may run (`0` for no limit); machine-scoped |
| `jacket.compileTime.checkTimeLimit` | `0` | seconds of compile-time code before a check stops with partial results (`0` for no limit); machine-scoped |
| `jacket.compileTime.costLensSteps` | `1000000` | the cost from which an evaluation is annotated |
| `jacket.run.arguments` | `[]` | extra arguments for Run, Build, Check File and both debuggers |
| `jacket.codeLens.run` | `true` | whether `main` gets Run and Debug |
| `jacket.tests.codeLens` | `true` | whether tests do |
| `jacket.tests.arguments` | `[]` | extra `jacket test` arguments (`--interp`, `--`, `-O2`) |
| `jacket.trace.server` | `off` | LSP traffic logging: `messages` or `verbose` |

Changing `jacket.server.path`, `jacket.compiler.path`, `jacket.stdlib.path`, `jacket.stdlib.prelude` or `jacket.toolchain.preferDownloaded` restarts the server, while other settings apply in place.

The older `jai.*` names still work where only they are set and show as deprecated; *Jacket: Move Settings to jacket.\** moves your values to the new names.

In an untrusted workspace the server runs no compile-time code, Run, Build, Check and the test explorer are off, and the path, download and argument settings are ignored if the workspace is what sets them ([workspace trust](workspace-trust.md)).

## Working on the extension

It needs VS Code 1.91 or newer. From `editors/vscode/`:

```sh
corepack enable && pnpm install
pnpm run build           # grammar, schemas, dist/extension.cjs
pnpm run lint            # oxlint, tsc, generated files up to date
pnpm test                # unit and grammar tests
JAILSP=../../target/debug/jailsp JAIFMT=... JAIC=../../target/debug/jaic JACKET=../../target/debug/jacket pnpm run test:e2e
pnpm run package         # jacket-vscode-<version>.vsix
```

The schema, like the grammar, is generated by `pnpm run generate` and isn't committed. Packaging also writes `THIRD_PARTY_NPM.txt`, the licence texts of the bundled npm packages, into the `.vsix`, and fails if one has none. To try a change by hand, `just vscode-try [FOLDER]` builds the tools and the extension and opens VS Code with a throwaway profile that points at them and at this checkout's standard library; open a new terminal after switching profiles. That setup is `vscode_settings` and `cmd_vscode_try` in `tools/dev/dev.py`, whose PATH, editor paths and package list need a line when you add a tool. Debug builds ship source maps, and a failure at startup logs a stack to the Jai output channel.

`pnpm run test:latency` measures what typing feels like. It opens a generated project in VS Code with a release `jailsp`, types in a procedure body and reports percentiles of the time from each edit to the updated hints, tokens, hover, completion, diagnostics and the rest. It's separate from `test:e2e`, and shouldn't share the machine with a build:

```sh
cargo build --release -p jai-language-server
cd editors/vscode
JAILSP=../../target/release/jailsp pnpm run test:latency [25000x6 150000x36]
```

The project is the one `tools/bench/lsp_editor.py` uses (written by `tools/bench/lsp_workspace.py`, so it needs `python3`), which makes the two tables comparable on one machine. `VSCODE_EXECUTABLE` picks the editor, `JACKET_LATENCY_KEYS` and `JACKET_LATENCY_ROUNDS` set the keystrokes (20) and repeats (6), and with no arguments both sizes run.

CI's `vscode-extension` job checks dependency ages, lints and runs the tests, the integration ones under `xvfb-run` with a stand-in formatter. The `vscode` job in `release.yml` packages the VSIX, attaches it to the release and publishes it to both stores with `--skip-duplicate`, using `VSCE_PAT` and `OVSX_PAT`, and skips publishing without them. To publish by hand:

```sh
gh release download <tag> -p 'jacket-vscode-*.vsix'
pnpm exec vsce publish --packagePath ...
pnpm exec ovsx publish ... -p "$OVSX_PAT"
```
