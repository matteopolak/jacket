# Changing VS Code extension

Notes for changing the code behind [VS Code extension](../../../editors/vscode-extension.md).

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
scripts/build-grammar.ts writes syntaxes/jai.tmLanguage.json (not committed)
scripts/build.ts schemas writes the jailint, jaifmt and jacket.toml JSON schemas (not committed)
```

- **Grammar:** the grammar is generated from the keyword lists at the top of `build-grammar.ts`. Edit that file, rebuild, and add assertions to `test/grammar/*.jai` (`^` under tested columns). `scripts/tokenize-corpus.ts` fails on a token left open. Run it after big changes.
- **A here-string language:** add the tags to `LANGUAGE_TAGS` in `crates/jaic-syntax/src/lexer/here.rs`, regenerate `editors/lexicon.json`, and add it to `EMBEDDED_LANGUAGES` in `build-grammar.ts`. The build fails while they differ.
- **Test explorer:** a new JSON field is read in `parseEvent` and mapped in `outcomeOf` (`testEvents.ts`). The layout is `buildTree`. VS Code calls are in `testing.ts`. The lens argument is built in `crates/jai-language-server/src/test_lenses.rs`. Keep `LensArgument` in step.
- **A jailint rule:** nothing to do. The schema regenerates, and lint fails while it is stale.
- **A `[format]` key:** run `scripts/build.ts schemas`.
- **A release platform:** add one row to `RELEASE_ASSETS`.- **Icons:** `pnpm run icons`. **Screenshots:** `pnpm run screenshots` on macOS.
- **Dependencies:** pnpm is pinned. Every npm package must be at least 14 days old ([development](../../tools/development.md#dependency-policy)). `@types/vscode` must not be newer than `engines.vscode`.

Gotchas:

- Bundling is Rolldown. Scripts run as `node scripts/x.ts` (erasable TypeScript only).
- `vsce package` needs `--no-dependencies` and a `LICENSE` beside `package.json`. The package script copies it.
- A store version can't be replaced, so a checksum repin needs a new editor version (`editor_version` input of `release.yml`).
