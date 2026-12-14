# VS Code extension

The Visual Studio Code extension (ID `matteopolak.jacket`) gives VS Code Jai support. It has a TextMate grammar, snippets, a client for [`jailsp`](../compiler/language-server.md) (which also carries [jailint](jailint.md) findings and fixes), [`jaifmt`](jaifmt.md) as the formatter, a test explorer, *Run/Build/Check File* commands, and a downloader for the compiler release named in its checksum manifest. The extension and compiler versions are independent. It ships as a `.vsix` on GitHub releases and on the Marketplace and Open VSX. Its source is in `editors/vscode/`.

## What the extension does

- **Highlighting.** The TextMate grammar is refined by `jailsp` semantic tokens.
  - A here-string whose terminator names a language (`#string WGSL ... WGSL`, also GLSL, SQL, JSON, HTML, ...) is highlighted as that language if its grammar is installed.
  - A here-string's name may sit on a later line, after comments. TextMate reads one line at a time and cannot see it, so only `#string` and its flags are scoped there, and the body shows as code. Neovim's syntax file follows the later line.
  - Code in a comment's ```` ```jai ```` block is highlighted as Jai by both the grammar (`jai-doc-comments.tmLanguage.json`) and `jailsp`, which marks those tokens with the `documentation` modifier. The extension's default settings draw those tokens in the theme's comment colour, not italic, so they do not read as live code. Your own `editor.semanticTokenColorCustomizations` replaces the defaults.
- **Schemas.** `schemas/jacket.schema.json` is contributed through `tomlValidation`. Completion and validation need Even Better TOML (`tamasfe.even-better-toml`).
- **Language client.** The extension starts `jailsp` over stdio.
  - `JAIC_STDLIB` comes from `jacket.stdlib.path` and `JAIC_PRELUDE` from `jacket.stdlib.prelude`.
  - Entry files, module folders and lint levels come from the nearest `jacket.toml`. Its edits apply on save.
  - The document selector includes `**/jacket.toml`, so the client sends it and `jailsp` answers with its [problems, completion, hover and dependency hints](jacket-toml-in-the-editor.md).
  - Changing a tool-path or prelude setting restarts the server. Other settings update it in place.
- **Formatting.** Format Document, Format Selection, format on save and format on type (`editor.formatOnType`, off by default: typing `}` or `;`) all go to `jailsp`'s formatting providers, which run `jaifmt` (see [the language server](../compiler/language-server.md)). The extension only finds `jaifmt` and sends the path as the server's `formatter.path` setting. A format that fails is logged in the *jacket Language Server* output, not shown as a popup.
- **Test explorer.** It lists tests with `jacket test --list --format json` (files, tests, `@cases` cases) and relists on save. It runs tests with `jacket test --format json --exact NAME...` and maps events as they stream. A failed check becomes a message at its file and line. It needs a trusted workspace. `jailsp` also puts *Run test* and *Debug test* lenses over each `@test`. *Debug* only shows a message, since there is no Jai debug configuration.
- **Notes' places.** `jailsp` publishes each place a diagnostic's note points to as a hint with `data.related` ([the language server](../compiler/language-server.md#diagnostics-notes)). VS Code draws hints as faint dots, so `relatedNotesUi.ts` underlines those hints with a wavy line in the `jai.relatedDiagnostic` theme colour (green by default; `workbench.colorCustomizations` changes it). `jacket.diagnostics.underlineRelated` turns it off. Hovering a note's place shows the note, then the whole diagnostic, with links to its place and its other notes; hovering the diagnostic links to each note.
- **Run and Debug above `main`.** `jailsp` puts *Run* and *Debug* above the top-level `main` of a file that is a program's entry; a `main` in a module, or in a file another file loads, has none. *Run* starts a task and *Debug* starts the `jai` debug configuration. A file nothing else builds is run with `jacket run <file>`, as *Run File* does, and debugged with `jaic -O0`. A file that is an entry in `jacket.toml` is built by `jacket`, which applies the project's settings. A file a build script adds with `add_build_file` runs through that script: `jacket run <script>`, or for *Debug* `jacket build <script>` and then CodeLLDB on the executable the build reports. `jacket.codeLens.run` turns them off. Debugging needs the CodeLLDB extension.
- **Commands.** *Run File* runs `jacket run <file> <jacket.run.arguments>`, which builds the file natively and runs it; *Build/Check File* run `jaic <file> [-check] <jacket.run.arguments>`. Each runs as a task. `source.fixAll.jailint` works with `editor.codeActionsOnSave`.

### Finding the tools

The extension looks for `jailsp` in this order: `jacket.server.path`, `PATH`, next to `jaic`, then the downloaded toolchain. `jaic` and `jaifmt` are found the same way, with `jacket.compiler.path` and `jacket.formatter.path`.

- A configured path that doesn't exist is an error that names the setting.
- With `jacket.toolchain.preferDownloaded`, the download comes before `PATH`.
- If the `jailsp` on `PATH` is older than the extension's, the extension warns once per `path@version`.

### Downloading the toolchain

When the extension finds nothing, `jacket.toolchain.autoDownload` decides what happens. The extension checks the archive (`RELEASE_ASSETS`) against `toolchain-manifest.json` ([releases](releases.md#toolchain-manifest)) and unpacks it with system `tar`. It installs it under `<globalStorage>/toolchain/<version>/` and deletes old versions after the new one lands.

### Update notices

When a newer release exists, the extension shows a notice once per release:

- For a toolchain from `PATH` or a configured path, it shows the `jacket upgrade` command, with Copy Command.
- For the downloaded toolchain, it says to update the extension ([update notice](update-notice.md#in-editors)).

This is separate from the stale-`PATH` warning above, which is about the toolchain version the extension expects.

## Settings

The settings are `jacket.*`. The older `jai.*` names still work when only they are set, and show as deprecated; *Jacket: Move Settings to jacket.** copies the values you set (user, workspace and workspace folder) to the new names and removes the old ones.

| Setting | Default | Effect |
| --- | --- | --- |
| `jacket.server.path`, `jacket.compiler.path`, `jacket.formatter.path`, `jacket.jacket.path` | `""` | tool locations (accept `~`, `${env:NAME}`) |
| `jacket.stdlib.path`, `jacket.stdlib.prelude` | `""` | `JAIC_STDLIB`, `JAIC_PRELUDE` |
| `jacket.toolchain.autoDownload` | `prompt` | `prompt`, `always`, `never` |
| `jacket.toolchain.preferDownloaded` | `false` | use the download before `PATH` |
| `jacket.completion.autoImport` | `true` | complete unimported names and add the import |
| `jacket.completion.callSnippets` | `addParentheses` | `addParentheses`, `fillArguments`, `none` |
| `jacket.diagnostics.underlineRelated` | `true` | wavy underline under each place a diagnostic's note points to |
| `jacket.indexing` | `""` | programs checked in the background: `programs` (no tests), `all`, `open`; empty asks once per project, and the status bar popover changes it |
| `jacket.inlayHints.closingBraceMinLines` | `25` | name closing braces of blocks this long (`0` off) |
| `jacket.compileTime.evaluationBudget` | `100000000` | steps one compile-time evaluation may run (`0` no limit); machine-scoped |
| `jacket.compileTime.checkTimeLimit` | `0` | seconds a check may run compile-time code before it stops with partial results (`0` no limit); machine-scoped |
| `jacket.compileTime.costLensSteps` | `1000000` | evaluations this costly show their cost |
| `jacket.run.arguments` | `[]` | extra arguments for Run/Build/Check File |
| `jacket.codeLens.run` | `true` | Run/Debug lenses over a program's `main` |
| `jacket.tests.codeLens` | `true` | Run/Debug Test lenses |
| `jacket.tests.arguments` | `[]` | extra `jacket test` arguments (`--interp`, `--`, `-O2`) |
| `jacket.trace.server` | `off` | `messages`/`verbose` log LSP traffic |

In an untrusted workspace:

- The path, download and argument settings are ignored when the workspace sets them.
- `jailsp` runs without `#run` or build metaprograms.
- Run, Build and Check refuse.
- The test explorer does nothing.

See [workspace trust](workspace-trust.md).

## Requirements

VS Code 1.91+, `vscode-languageclient` (bundled), system `tar`, and the toolchain (`jailsp`, `jaic`, `jaifmt`, `jacket`).

## Building and testing

```sh
cd editors/vscode
corepack enable && pnpm install
pnpm run build           # grammar, schemas, dist/extension.cjs
pnpm run lint            # oxlint, tsc, generated files up to date
pnpm test                # unit and grammar tests
JAILSP=../../target/debug/jailsp [JAIFMT=...] pnpm run test:e2e
pnpm run package         # jacket-vscode-<version>.vsix
```

Packaging writes `THIRD_PARTY_NPM.txt`, the license texts of the npm packages the bundle contains (`scripts/notices.ts`, from `pnpm ls --prod`), and puts it in the `.vsix` beside `LICENSE`. It fails when a bundled package has no license.

### Timing the editor

`pnpm run test:latency` opens a generated workspace in VS Code with a release `jailsp`, types in a procedure body, and prints the 50th, 95th and 99th percentile of the time from each edit to the result in VS Code: inlay hints, semantic tokens, hover, definition, highlights, symbols, completion, signature help and diagnostics. It is not part of `test:e2e`.

```sh
cargo build --release -p jai-language-server
cd editors/vscode
JAILSP=../../target/release/jailsp [VSCODE_EXECUTABLE=...] pnpm run test:latency [25000x6 150000x36]
```

The program is the one `tools/bench/lsp_editor.py` works in (`tools/bench/lsp_workspace.py` writes it), so the table compares with that script's on the same machine. It needs `python3`. `JACKET_LATENCY_KEYS` and `JACKET_LATENCY_ROUNDS` set the keystrokes (20) and repeats (6). Without arguments it runs both sizes. Do not run it beside builds.

To try a change by hand, run `just vscode-try [FOLDER]`. It builds the tools and the extension and opens VS Code in a throwaway profile that points at the built binaries and sets `JAIC_STDLIB` to this checkout. Open a new terminal after switching profiles. The setup is `vscode_settings` and `cmd_vscode_try` in `tools/dev/dev.py`. Keep its PATH, editor paths and package list in step when you add a tool. Debug builds ship source maps, and startup failures log a stack to the Jai output channel.

CI runs the `vscode-extension` job: dependency ages, lint, tests, and integration tests under `xvfb-run` with a stand-in formatter. In `release.yml` the `vscode` job packages the VSIX, attaches it to the release and publishes to both stores with `--skip-duplicate`, using `VSCE_PAT` and `OVSX_PAT`. Its steps skip without them. To publish by hand:

```sh
gh release download <tag> -p 'jacket-vscode-*.vsix'
pnpm exec vsce publish --packagePath ...
pnpm exec ovsx publish ... -p "$OVSX_PAT"
```

## Changing it

The pinned language client (11) must release an in-flight diagnostic request when `jailsp` answers a pull with `ServerCancelled` (`retriggerRequest: true`, sent when the check was stopped or did not finish), so the next pull is not blocked. Check this when updating the client dependency.

The `jailsp` protocol is `crates/jai-language-server/src/protocol.rs`. The extension sets `handlesUpdates`, and `src/updateNotice.ts` words `jai/updateAvailable`.

Source layout:

```
src/extension.ts         activation, LanguageClient, restart, jacket.toml documents
src/discovery.ts         finding jailsp, jaic, jaifmt
src/toolchain.ts         archive per platform, checksums, download, versioned install
src/toolchainManager.ts  prompts, progress, remembered answers
src/generated.ts         `jai-generated:` documents: code a build metaprogram generated, served by `jai/source`
src/commands.ts          Run/Build/Check File as tasks
src/testing.ts           test explorer and Run/Debug Test lens commands
src/testEvents.ts, testTree.ts, testProcess.ts   `jacket test --format json` handling
scripts/build-grammar.ts writes syntaxes/jai.tmLanguage.json
scripts/build.ts schemas writes the jailint, jaifmt and jacket.toml JSON schemas
```

- **Grammar:** the grammar is generated from the keyword lists at the top of `build-grammar.ts`. Edit that file, rebuild, and add assertions to `test/grammar/*.jai` (`^` under tested columns). `scripts/tokenize-corpus.ts` fails on a token left open. Run it after big changes.
- **A here-string language:** add the tags to `LANGUAGE_TAGS` in `crates/jaic-syntax/src/lexer/here.rs`, regenerate `editors/lexicon.json`, and add it to `EMBEDDED_LANGUAGES` in `build-grammar.ts`. The build fails while they differ.
- **Test explorer:** a new JSON field is read in `parseEvent` and mapped in `outcomeOf` (`testEvents.ts`). The layout is `buildTree`. VS Code calls are in `testing.ts`. The lens argument is built in `crates/jai-language-server/src/test_lenses.rs`. Keep `LensArgument` in step.
- **A jailint rule:** nothing to do. The schema regenerates, and lint fails while it is stale.
- **A `[format]` key:** run `scripts/build.ts schemas`.
- **A release platform:** add one row to `RELEASE_ASSETS`.- **Icons:** `pnpm run icons`. **Screenshots:** `pnpm run screenshots` on macOS.
- **Dependencies:** pnpm is pinned. Every npm package must be at least 14 days old ([development](development.md#dependency-policy)). `@types/vscode` must not be newer than `engines.vscode`.

Gotchas:

- Bundling is Rolldown. Scripts run as `node scripts/x.ts` (erasable TypeScript only).
- `vsce package` needs `--no-dependencies` and a `LICENSE` beside `package.json`. The package script copies it.
- A store version can't be replaced, so a checksum repin needs a new editor version (`editor_version` input of `release.yml`).
