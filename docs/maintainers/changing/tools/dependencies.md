# Changing Dependencies (`jacket dep`)

Notes for changing the code behind [Dependencies (`jacket dep`)](../../../tools/dependencies.md).

## Making a change

- **Workspaces:** `jacket_config::workspace` (member lookup, root discovery, inheritance, run by `load_at`), `jacket/src/workspace.rs` (`-p`, per-member runs) and `Project::open` in `dep/mod.rs`, which points `dep` at `[workspace.dependencies]`. Tests: `crates/jacket/tests/dep_workspace.rs`, `workspace_cli.rs`.
- **A command:** `crates/jacket/src/dep/commands.rs` (`dispatch` is the table). The clap definitions are `Action` in `dep/mod.rs`. Git and forge access go through the `Git` and `Forge` traits (`dep/git.rs`, `dep/forge.rs`). Tests replace them with local bare repositories and a fake forge server (`crates/jacket/tests/dep_support/`).
- **`jacket.toml` fields:** `Dependency`, `Resolver` and `Package` in `crates/jacket-config/src/schema.rs`, then `editors/vscode/scripts/build.ts` and `node scripts/build.ts schemas`. `dep/manifest.rs` writes entries as text. It touches only `[dependencies]` lines and `[resolver] seed`, so comments and layout survive. Add a new field to `manifest::inline` too.
- **Versions and ranges:** `dep/version.rs` (schemes, `parse_tag`, `parse_range`) and `dep/resolve.rs` (`classify`, `matching`).
- **The policy:** `dep/policy.rs` (ages, jitter) and `dep/forge.rs` (release lists, the cache, GraphQL batching).
- **A dependency's `[package]`:** `dep/package.rs` reads it. `dep/inspect.rs` applies it at `add` and reports requirements for `list`.
- **Module search:** `jacket_config::packages::dependency_roots` decides what each dependency adds (`Roots::modules`, including the folder holding each dependency). `jacket` turns it into `-import_dir` and `-package_import_dir` (`compile.rs`). `jailint` turns it into `ProgramInputs::packages`, and `jailsp` into the compile's `package_imports` (`jai-language-server/src/dependencies.rs`). The compiler side is `search_roots` in `crates/jaic/src/sema/modules/filesystem.rs`; see [module search order](../../compiler/project.md#module-search-order). Version parsing lives in `jacket_config::version` so these share it. These fail the build and the language server's import lookup, naming the file and the value: a dependency's `jacket.toml` that can't be read or parsed, a package's `scheme` or range that doesn't read, and a recorded tag that isn't a version under its scheme.
- **Sharing:** `dep/dedupe.rs` (`partition` makes the groups, `round` applies them). Routing is `dependency_roots` in `jacket-config/src/packages.rs`. To add a test shape, use `observe` in `crates/jacket/tests/dep_dedupe.rs`. It builds the shape with dedupe off and on and compiles both.
- **Gotchas:** `add` and `sync` check out only the dependency itself. `Git::nested` checks out what is inside it, skipping what the project shares. Git blocks local-path submodule URLs by default. `add` allows the one you typed, and tests allow them through `GIT_CONFIG_*`.
- **Running git:** `git` runs only from `crates/jacket/src/git.rs` and, to build the offline repositories of `jacket doc` console blocks, `doc/world.rs`. `Repo` has one method per operation and owns the environment and the error text. `jacket migrate` uses it too. `dep/git.rs` holds the `Git` trait and the parsers of its output. `curl` runs only from `forge.rs`. The `semver` crate and `jacket-config` are the other dependencies.
- **Types:** values are parsed once where they enter `dep`, and functions take the types, so none checks its input again.
  - `types.rs` holds `CommitId` (a full hash from git), `Rev` (a user's abbreviated `rev`), `Target` (either, for a pin), `Revision` (a commit, abbreviation or tag to look up in a clone), `RefName` (a tag name), `SubPath` (a folder inside the project: relative, no `.` or `..` part) and `Age` (a release-age duration). The `[resolver]` policy is held as `Age` values in `Policy`.
  - `spec.rs` holds `Source` (a repository as written: path, URL or `owner/repo`), `RepoUrl` (an address git can fetch) and `At` (what follows `@` or `--to`).
  - `version.rs` holds `Requirement` (a version range read under its scheme) and `Scheme`.
  - `resolve.rs` holds `Asked`, what an entry of `jacket.toml` asks for: a range, a tag, a commit or nothing.
  - The clap arguments parse into `Spec`, `At` and `Scheme` before a command runs.
  - `Dependency` in `jacket-config` still holds strings read from `jacket.toml`. `Project::open` and `save` check each entry once (the repository, the folder and a single choice of `version`, `tag` or `rev`) and refuse one that fails, so a command that reads an entry into these types is not surprised.

## Survey of existing projects

Of the 190 projects in the corpus, 37 have tags. Of those, 27 use semver, 7 use two-part versions, 6 use a prefix and 7 use other names. None use calendar versions. None use submodules, and 31 vendor copies of other modules.
