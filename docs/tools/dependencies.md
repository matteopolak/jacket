# Dependencies (`jacket dep`)

`jacket dep` looks after the modules your project uses, which live as git submodules under `modules/`, and the [C libraries jacket builds](#libraries-jacket-builds) for you. You pin each one in `jacket.toml`, with version ranges, version schemes and a release-age policy. The submodule's commit (its gitlink) is the lock, so there's no lockfile.

## Using dependencies

You add a dependency by naming its repository, and a version if you care which one:

```sh
jacket dep add someone/library          # pin the newest stable version
jacket dep add someone/library@^1.2     # pin the newest version in a range
jacket dep list                         # what is pinned, and what is newer
jacket dep update                       # move to the newest version the range allows
jacket dep sync                         # after a fresh clone: check out every pin, build imported libraries
jacket dep check                        # in CI: confirm everything agrees
```

`dep` never commits, so commit the changes to `jacket.toml`, `.gitmodules` and the submodules yourself.

## Commands

| Command | Does |
| --- | --- |
| `jacket dep add <spec> [--name N] [--module P] [--scheme S] [--tag-prefix T] [--min-release-age AGE]` | Adds a submodule and an entry, or the entry of a [library](#libraries-jacket-builds). `<spec>` is `user/repo`, a host path or a URL, with an optional `#Module` and an optional `@<version-or-range>`, `@<tag>` or `@<rev>`. See below for how the version is chosen. `#Module` takes one of several modules in a repository; see [Several modules in one repository](#several-modules-in-one-repository). |
| `jacket dep remove <name>` | Deinits the submodule and removes its folder and entry. A checkout with uncommitted changes, or a commit that no remote or tag has, is an error. |
| `jacket dep list [--all-tags] [--offline]` | Shows each dependency of the project (`jacket dep search` lists the libraries you can add): name, asked-for version, resolved tag and commit, path, and the newer version the range allows. Then it shows a line per requirement in a dependency's own `[dependencies]`; see [Shared dependencies](#shared-dependencies-dedupe) for how those read with dedupe on. |
| `jacket dep update [name] [--to <tag>] [--min-release-age AGE]` | Moves the submodule and the entry to the newest version the range and policy allow. |
| `jacket dep sync [--target T]` | Checks out every pinned commit, like `git submodule update --init` for the managed submodules, and fetches and builds the libraries the program imports. Use it on a fresh clone. |
| `jacket dep search [text]` | Lists the libraries jacket can build, with their tested versions. Needs no project. |
| `jacket dep check [--offline]` | For CI. Checks that `jacket.toml` and the gitlinks agree, that every tag still points at its pinned commit (here and on the remote), and that every submodule is initialised. |
| `jacket dep init [--reseed]` | Adopts existing submodules under the module folders into `[dependencies]`, and writes `[resolver] seed`. |

Every command prints the summary `jacket build` does: a header line, aligned rows with muted secondary text and a `✓` line (`+` in ASCII). Colour and glyphs follow the same rules as the build summary (`NO_COLOR`, `FORCE_COLOR`, `JAIC_DIAGNOSTICS`). Piped output is the same text without colour. Errors and warnings go to standard error as `error:` and `warning:` lines.

Details for each command:

- **`add` and the version.** With no version, `add` pins the newest stable one and records `version = "^X.Y.Z"`. Calendar and integer schemes record `tag` instead. A full version (`@1.2.3`) names that version's tag. A partial one (`@1.2`) or one with an operator is a range.
- **`add --min-release-age AGE`** records that `min-release-age` on the entry. `--min-release-age 0` adds an untagged repository under an active policy.
- **`list`** prints a muted header over one row per dependency: what it asks, what it resolved to, its commit and path, and the newer release its remote offers (`held back` when the policy keeps it out). It asks each remote for its tags to find the newer version. `--offline` skips that and drops the column. `--all-tags` names the remote tags that are not versions.
- **`update --to`** names a version. If the policy refuses it, you get an error with the override note, not a skipped update.
- **`update --min-release-age`** needs a name. The value is recorded on that entry, also when the dependency stays where it is, whether up to date or held back by the policy (`recorded min-release-age = 5d`).
- **`check`** asks the remote for its tags, never a forge API. `--offline` skips the remote.

A build that finds a managed submodule uninitialised fails with the note `run jacket dep sync`.

### Adopting existing submodules (`dep init`)

`dep init` scans the module folders a compile would search: `<main_dir>/modules` and `[project] import-path`.

- **Submodules** become entries. The pin is the tag that points at the checked-out commit (the highest semver one if several do), else the commit itself.
- **Vendored copies** (folders with no remote) are listed as `vendored` rows marked "not managed" and left alone. `jacket dep add <spec> --name <folder>` replaces one with a pinned submodule from a source you name.
- **The policy applies.** An adopted version that is too new, or whose age can't be checked, is listed with the override note.

## Libraries jacket builds

[C and C++ libraries](c-libraries.md) lists them and shows how to start; this section is about their entries. Jacket can fetch a library's source, write its Jai declarations and compile it on your machine. Each one is imported as `Extensions/Bindings/<Name>`:

```jai
raylib :: #import "Extensions/Bindings/Raylib";
```

```sh
jacket dep search raylib      # the libraries, their import names and tested versions
jacket dep add raylib@^5      # accept version 5
jacket dep sync               # fetch and build what the program imports
jacket build
```

An entry says which versions are accepted:

```toml
[dependencies]
raylib = { bindings = "raylib", version = "^5", resolved = "5.5", sha256 = "..." }
lz4 = { bindings = "lz4" }
```

- With a `version`, `jacket dep` records the release it chose (`resolved`) and the hash of its source (`sha256`). Every later fetch must match the hash. For a version jacket has tested the hash is the recipe's; for any other it is that of the first download, and `add` says the version is untested.
- With no `version` (`jacket dep add lz4`), the entry means the version jacket ships, and moves with jacket. A program that wants only that needs no entry at all. A release ships that version [built](recipes.md#libraries-a-release-ships-built), so using it needs no download or build.
- Versions are the upstream project's tags, chosen by the same ranges and [release-age policy](#release-age-policy) as git dependencies.
- A program holds one version of a C library. A package that needs a certain version says so in its own `[dependencies]`: a git dependency, or a workspace member, whether with its own entry or by narrowing a `{ workspace = true }` one. The ranges are solved together; a library only packages ask for is recorded as a `shared = true` entry. Ranges that no version satisfies are an error naming the packages.
- A library can need another one, in versions its recipe states. `add` writes an entry for that one too, and says so. `remove` refuses a library that another entry needs. When it removes the last one that needed a library, that library's entry stays, as the program may import it, and `remove` says that nothing needs it.

`sync` follows the `#import` and `#load` lines from the files in `[project] entry` and `tests` (every file of the project when there is no `entry`), through the modules they import, the standard library's included, and builds only the libraries they reach. It also follows a file a build script names in `add_build_file("main.jai", ...)`; when the script computes the path, it reads every file of the project. It does not see an import that `#insert` makes. A build that reaches a library that is not built fails and names `jacket dep sync`. Run `sync` again after an update of jacket.

To build for another system or CPU, sync its target first (`jacket dep sync --target <target>`); [Other targets](recipes.md#other-targets) says what each needs.

Building needs a C and C++ compiler, [libclang](recipes.md#libclang) and the bindings generator; [Library recipes](recipes.md#the-generator) has the steps. The builds are kept in the user's cache and shared between projects; `modules/.bindings` records where they are and is not committed.

## What `dep` guarantees

- **Builds never touch the network.** `dep add`, `update`, `sync` and `init` fetch, and only when you run them. `dep check` also asks each remote for its tags (to find moved ones) unless you pass `--offline`. Builds use the pinned commits and the libraries `sync` built. A missing one is an error, never a fetch.
- **Nothing is committed for you.** `dep` edits `jacket.toml` and the submodules. You commit them.
- **Nothing is accepted quietly.** A version that fails the policy, or whose age can't be checked, is an error with a note giving the override. This holds even when you named the version.
- **A dependency's `jacket.toml` is data.** `dep` reads its `[package]` and `[dependencies]` tables, and the member list of its `[workspace]`, and nothing else. A dependency can never change how the program that uses it builds. A dependency's `jacket.toml` that cannot be read or parsed, or that has an unknown key in `[package]`, is an error naming the file. A dependency with no `jacket.toml` adds nothing.
- **A relative local path is read from one place.** `jacket dep add ../lib` records the absolute path, so every command reaches the same repository.

### Git and authentication

Git does the authentication. `dep` runs the `git` on `PATH`, so SSH keys and credential helpers work as they do for any submodule. Git never prompts on the terminal.

- Before any change, `dep` checks that `git` is installed. If not, it prints the install command for the system's package manager. It also checks that the project is a git repository, and says to run `git init` if not.
- When a release-age policy applies and the command is not offline, `dep` checks for `curl` first, with the same install note.
- A remote that cannot be read is reported with its address and a next step, as unreachable or as refused.
- Git runs with the repository-locating variables (`GIT_DIR` and the like) cleared, so `dep` works from a git hook.
- Git runs with `ssh -o BatchMode=yes`, unless `GIT_SSH_COMMAND`, `GIT_SSH` or `core.sshCommand` names a command.

### Failed steps are undone

Commands that change something run one at a time in a repository: the second prints `waiting for another jacket dep in this repository` and starts when the first ends. Ctrl-C during `add`, `remove`, `update` or `init` waits while jacket undoes or finishes the change; press it again to stop at once.

Every command takes a snapshot of `jacket.toml` and the submodule commits first. When a step fails, including sharing and nested checkouts, `dep` removes copies it added, adds back ones it removed, and moves back ones it moved.

- `add` removes the submodule, its clone and its `.gitmodules` entry, and restores `jacket.toml`, when a step after the clone fails. It prints `added` only after the dependencies are shared.
- `update` asks every remote and picks every version before changing anything. If a later dependency fails, it moves the ones already changed back to their old commits and `jacket.toml` back to its old text.
- `remove` restores the entry and the checkout if the submodule cannot be removed.
- When an undo itself fails, the error says what is left and which commands clear it.
- A copy being replaced with `--name` is removed only after the remote and the release-age policy have been checked.

## jacket.toml

```toml
[dependencies]
library  = { git = "github.com/someone/library", version = "^1.2" }   # path: modules/library
sdl_ext = { git = "https://codeberg.org/x/sdl_ext", rev = "3f9c2a1" }   # no tags: pinned by commit
utf8    = { git = "github.com/x/utf8", tag = "v0.4.1", min-release-age = "0" }   # policy waived for this one

[resolver]
min-release-age = "3d"
release-age-jitter = "2d"
seed = "k3v9q2xh"        # random, written by `dep init` or the first `dep add`; commit it
dedupe = true            # default; false nests a private copy in each package. See Shared dependencies

[package]                # this project can be a dependency of others
name = "my_lib"          # the import name; default: the repo name
version = "1.2.0"        # optional; `dep add` warns when it differs from the tag
module = "src/My_Lib"    # the folder holding module.jai; default: the repo root
jacket-version = ">=0.40"
platforms = ["macos", "linux", "windows"]
```

Each entry in `[dependencies]` takes these keys:

- `git`: `user/repo` means GitHub. A host path (`codeberg.org/x/y`) means HTTPS. A full URL or `git@...` is used as written.
- `version`, `tag` or `rev`: give exactly one per entry. `version` is a range. The submodule's commit is what builds. `jacket.toml` records what was asked for.
- `path`: defaults to `modules/<name>`. That folder is already searched, so builds need no new setting.
- `scheme` and `tag-prefix`: see [Versions](#versions).
- `min-release-age`: see [Release-age policy](#release-age-policy).

Whenever `[dependencies]` has entries, `jacket` adds the folder that holds each dependency to the program's `-import_dir`s. That folder is `modules` next to `jacket.toml`, or the parent of an entry's `path`. A project whose `entry` is in a subfolder (`src/main.jai`) therefore finds them. The compiler alone searches only `modules` beside the main file.

A module that sits below its repository's root (`module = "modules/Inner"`) is imported by its folder's name, so `jacket` adds that folder's parent to the `-import_dir`s too.

## Versions

Tags come from the remote's ref listing (the `git ls-remote --tags` data). This works on every host with no API.

| Scheme | Tags | Notes |
| --- | --- | --- |
| `semver` (default) | `1.2.3`, `v1.2.3`, `1.2.3-rc.1` | Prereleases only when the range names one. Two-part tags (`0.8`, `v2.1`) read as `0.8.0`, `2.1.0`. |
| `calendar` | `2024.05.01`, `2024.5`, `24.05` | Compared field by field. |
| `integer` | `42`, `r42`, `v42` | One number. |

- `tag-prefix = "alpha-"` strips a fixed prefix first, for forms like `alpha-0.0.1` and `version-1.0`.
- Version ranges are `^1.2`, `~1.2.3`, `>=1.0, <2.0`, `=1.4.0` and `*`. Calendar and integer schemes take only the comparison forms.
- With no usable tags, `add` pins the default branch's commit by `rev`, and `update` moves to its newest commit. Most repositories in the project corpus have no usable tags.
- Tags that don't parse under the scheme are skipped. `dep list --all-tags` shows them.

## Release-age policy

The policy keeps you from picking up a release the moment it appears: a version has to have been out for a while before `dep` accepts it.

- `min-release-age`: a version must have been published at least this long ago. The default is `2w`. `0` turns the policy off.
- `release-age-jitter`: adds a per-version offset in `[0, jitter]` to the wait. The default is `3d`. It applies only while `min-release-age` is above `0`. With `0`, from the resolver or the entry, the policy is off and a written jitter is ignored.
- An entry's `min-release-age` replaces the resolver's. `"0"` on an entry waives the policy and the jitter for it. `add` and `update` write it with `--min-release-age`.

When a range's newest version is too new and an older one is taken, `add` and `update` show a `held back` row under the dependency, naming the newer release, its age and how long it waits. The second row appears when jitter applies:

```text
  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
             min-release-age 3d + up to 2d of jitter
```

The policy applies to every version, named or not:

```
$ jacket dep add someone/library@v1.3.0
error: library v1.3.0 was published 20 hours ago; min-release-age is 3d
note: to accept it, pass `--min-release-age 0`, which records this on its entry:
      library = { git = "github.com/someone/library", tag = "v1.3.0", min-release-age = "0" }
```

On a host without recorded times, the error says the age can't be checked, with the same note. `dep init` and the sharing step have no such flag, so they print the note as an edit to the entry.

A commit (`rev`) has no release, so under an active policy it needs `min-release-age = "0"` on its entry. `dep init` adopts what it finds. For each version that fails the policy, it prints the same error as a warning.

### Where publish times come from

Publish times come only from a forge's records: the releases of GitHub (`github.com`), GitLab (`gitlab.com`) and Codeberg (`codeberg.org`). A tag with no release has no recorded time. Commit and tagger dates are never used, because whoever made the commit wrote them.

- Publish times are cached permanently in jacket's user cache, keyed by host, repo, tag and commit. A moved tag misses the cache.
- Candidates are checked newest first, stopping at the first old-enough one.
- Release lists use conditional requests (`ETag`). GitHub's "not modified" answers don't count against its rate limit.
- On GitHub with `GITHUB_TOKEN` set, `update` asks for the release lists of every dependency that has no cached list in one GraphQL query. Cached lists are revalidated with their `ETag` instead, which costs no rate limit when nothing changed.
- A list is fetched at most once per run.
- `GITHUB_TOKEN` and `GITLAB_TOKEN`, when set, go only to that forge's API host. Codeberg and other Gitea or Forgejo hosts are read without a token.
- A rate-limited answer is an error that names the token to set.

### How the jitter is worked out

The offset is the first 8 bytes of SHA-256 over `seed`, package name and version tag (each followed by a zero byte), modulo the jitter in seconds plus one. The same project, package and version give the same offset on every machine. A different `seed` gives a different offset, so a compromised release reaches projects in stages.

Without a `seed`, the hash uses an empty seed, so every such project gets the same offsets. The first `add` and `jacket dep init` choose the seed before they work out any wait, and write it with their changes. The waits they print are therefore the ones later commands show.

A command that fails changes nothing, with one exception. An `add` refused for a version's age keeps the seed, because the error prints a wait worked out with it and a later command must print the same one. A random seed cannot be recomputed, so it is written. Any other failure leaves no seed.

## Moved tags

Somebody can push a tag again, to a different commit. `dep check` and `dep update` compare each pinned tag's commit on the remote with the gitlink. They fail when the two differ, naming the tag, both commits and the dependency.

## A dependency's `jacket.toml`

`dep` reads only `[package]` and `[dependencies]` from a dependency. Everything else (`[target]`, `[lint]`, `[fmt]`, `[experimental]`, runners) belongs to whoever builds the program and is never read from a dependency.

**Where the module is.**

- `[package] module` (or `--module`) says which folder holds `module.jai`. Without it, `dep add` uses the repository root, else the only `modules/<Name>/`, else fails and asks for `--module`. A module that isn't at the root is recorded as the entry's `module`.
- A module is imported by its folder's name. For a root module that is the submodule folder, so when `--name` is absent, `dep add` names the folder after `[package] name`. For a module in a subfolder, `[package] name` must equal that folder's name or `add` fails.
- `dep add` refuses to replace an existing non-submodule folder unless you give `--name`.

**Checks at `add` and `update`.**

- `version` is compared with the tag. A mismatch is a warning.
- `platforms` not listing this OS is a warning.
- `jacket-version` is checked. A failing `add` removes the checkout. A failing `update` moves back to the old commit.

**Requirements.** `[dependencies]` gives the package's requirements as ranges. Without dedupe, `dep list` prints a `<dep> needs <name> <range>: pinned at <tag>` line for each, and says when the nested pin doesn't satisfy it.

**Import paths.** `[package] import-path` applies only to that package's files. A file inside package P resolves `#import` in this order:

1. `modules/` next to the file.
2. P's own import paths.
3. The program's roots: `<main_dir>/modules`, its import paths and the stdlib.

So a dependency can't replace `Basic` or any other module for the rest of the program. Its `[package] import-path` and `module` must be folders inside it: an absolute path or one with a `..` part is an error naming its `jacket.toml`. `jacket build`, `check`, `run`, `test` and `lint` pass each dependency's folders as `-package_import_dir <dependency folder>=<folder>`. The language server applies the same ones.

## Shared dependencies (`dedupe`)

Sharing is on by default. Set `[resolver] dedupe = false` to turn it off.

**With dedupe off,** each dependency's own dependencies are fetched recursively as its own submodules. A library's files find their copy through `modules/` next to them, which the module search already tries first. Each copy is a separate module instance, so two copies have distinct types, and errors name each instance.

**With dedupe on,** after `add`, `update` and `remove`, the `[dependencies]` of every checked-out package are solved together with the project's entries. There is one copy per group of compatible versions, as Cargo does. The nested submodules these replace are never checked out, and `dep sync` skips them too.

### Groups and copies

- A group is the major version (`1`), or `0.<minor>` below 1.0.
- Each requirer joins the group of the newest version it admits. A range that spans groups joins the one other requirers need.
- Within a group, the copy is the newest version that every member admits and the release-age policy accepts.
- The project's own entry, if it has one, is the primary group and stays at its pin. Otherwise the group with the most requirers is primary.
- The primary copy is an entry with `shared = true` at `modules/<name>`. Every other group is an entry `"<name>@<group>"` with `shared = true` and `path = "modules/.versions/<name>@<group>/<name>"`.

### Which copy a file imports

- A package whose range the primary copy doesn't admit is sent to the copy that does, with `-package_import_dir <package folder>=modules/.versions/<name>@<group>`.
- A package's other files, and the project's, import the primary copy.
- Two groups are two module instances, so their types differ. A type from `foo 2.x` can't be passed to code built against `foo 1.x`.
- There is no lockfile. The routing is derived from each entry's recorded `tag` and the ranges in each package's own `[dependencies]`. `jacket`, `jailint` and `jailsp` all derive it the same way, so a file resolves an import the same way in a build and in the editor.

### Keeping and removing shared copies

- Entries you wrote keep their pin. A requirer whose only admitted versions are in the pin's group but not the pin fails, naming the package and the pin.
- A shared copy stays while it fits its requirers. Plain `dep update` moves each to the newest version its group admits.
- You can't remove or update a shared entry by name. A copy goes with the last package that needs it.
- A package that keeps a plain copy of a module in the folder where its submodule would be can't share it. `add` warns.

### Listing and conflicts

- `dep list` marks shared entries `(shared)`. It prints the copy each requirer uses, in the order routing tries them: `logger needs vec_math ^1.0: shared vec_math v1.1.0`, or for another group `app needs vec_math ^2.0: vec_math@2 v2.0.0`.
- A requirement that no copy meets is printed to stderr as `error: vec_math is at v1.1.0, but logger needs ^2.0`, as `dep check` prints it. `dep list` then exits 1, and `dep check` fails.
- Requirers whose ranges fall in one group but share no version, or that name different repositories, `scheme` or `tag-prefix`, are a conflict. The error names each requirer. A failing `dep add` removes the package and any copies only it needed.

### What the sharing tests show

`crates/jacket/tests/dep_dedupe.rs` generates packages at several versions and compiles each shape with dedupe on and off:

- **Diamond with a type in a public API.** Off: two copies of the type and a compile error (`argument of type Handle does not match parameter type Handle`). On: one copy and a clean build.
- **Packages needing `1.x` and `2.x` of one module.** On: a copy per group, and each package builds against its own.
- **A file in a package's subfolder importing a nested module.** Off: `module not found`, because there is no `modules/` next to it. On: it finds the shared copy.
- **Different `#module_parameters` per requirer.** One copy of the files, two module instances, and the same type error on and off.
- **A chain, a deep chain with a diamond, and a cycle of packages.** One copy per name, settled in a few rounds.
- **Disagreeing schemes, a pinned entry the requirer rejects, and a moved shared tag.** Each is an error naming the packages.
- **A fresh clone.** `dep sync` checks out the shared copies and leaves the nested ones empty.

## Workspaces

A workspace is several packages in one repository, with the settings they share written once at the root. It works for your own project and for a repository you depend on.

The root and one member look like this:

```toml
# jacket.toml at the root
[workspace]
members = ["modules/*", "apps/editor"]   # folders with a jacket.toml; `*` matches within one part
modules = ["stdlib"]                     # folders of modules, besides `modules`; see below

[workspace.lint]                         # applies to every member
max-nesting = 4

[workspace.package]
jacket-version = ">=0.46"

[workspace.dependencies]                 # pinned once, as one submodule under the root
json = { git = "someone/json", version = "^1.2" }
```

```toml
# modules/Parser/jacket.toml
[package]
name = "Parser"

[lint]
max-nesting = 6                          # overrides the workspace's value; other keys are inherited

[dependencies]
json = { workspace = true }              # the root's pin; may add `version = "^1.4"` to narrow it
```

### Design

- **Settings are inherited, with a member's own keys winning.** `[workspace.lint]`, `[workspace.format]`, `[workspace.test]`, `[workspace.target.<name>]`, `[workspace.profile.<name>]`, `[workspace.package]` and the other tables of [jacket.toml](jacket.md#jackettoml) apply to every member and to the root. A member's table of the same name overrides them key by key, and a list (such as `[[lint.overrides]]`) is replaced whole. Inheritance is implicit because these settings change how tools treat the code, and a monorepo wants them the same everywhere; opting in per key would put `lint = { workspace = true }` in every member. A member's `name`, `module` and `import-path` are never inherited.
- **Dependencies are opt-in.** A dependency is a submodule on disk, so a member says which ones it uses with `name = { workspace = true }`. It may add `version` to narrow the pin, which must admit the pinned tag. Setting `git`, `tag`, `rev`, `path`, `module`, `scheme`, `tag-prefix` or `min-release-age` next to it, or pinning a workspace dependency's name itself, is an error: the pin changes in `[workspace.dependencies]`.
- **The root is found by walking up.** A `jacket.toml` is a member when the nearest ancestor that has `[workspace] members` lists its folder. A folder that holds a git checkout of its own, such as a dependency under `modules/`, is never matched by `*`.
- **Members import each other by package name.** The folder holding each member is added to the module search for the workspace's own files and for every member, so `#import "Parser"` works in any of them. A dependency's workspace never reaches your program this way: the compiler gets only the modules you added.
- **A member can be internal.** `[package] publish = false` keeps a member out of reach of dependents: the workspace's own files import it as above, `jacket dep add repo#Name` refuses it by name, and the lists `dep add` prints of a repository's modules leave it out. Use it for shared support code, such as a `Shared_Helpers` module that the programs in `examples/` import.
- **`dep` works on the root.** Run in any member, `jacket dep add`, `update`, `remove`, `sync` and `check` read and write `[workspace.dependencies]` and the submodules under the root. Members write their own `{ workspace = true }` lines: `dep remove` refuses a dependency while a member has one, naming the files, and `dep check` reports a line whose dependency the root does not list.

Without a workspace the same result comes from a `modules/` folder beside the importing files: `examples/modules/Shared_Helpers/` is found by `#import` in `examples/` first, and a consumer never gets a dependency's internal `modules/` folders on its import path.

### Commands in a workspace

- `-p NAME` (or `--package NAME`) runs `build`, `check`, `run`, `test`, `bench`, `lint`, `fmt` or `doc` from that member's folder. `NAME` is the package name, or the member's path from the root.
- `jacket test`, `bench`, `lint` and `fmt` at the root, with no paths, run once per member in its folder, so each uses its own settings and dependencies. The status is the first failure.
- `jaifmt` finds the settings of each file itself: the member's own `jacket.toml`, then `[workspace.format]`, then the files above. `jacket fmt lib/a.jai` at the root, `jacket fmt` in the member and an editor therefore format a file the same way. `[workspace.format] ignore` applies to each member that sets no `ignore` of its own, relative to the member's folder.
- A member's profile can inherit only a built-in profile or one it defines itself.

### Several modules in one repository

`jacket dep add someone/repo#Foo@^1.2` takes the module `Foo` from a repository that holds several. The repository needs no `jacket.toml`. `Foo` is looked up in this order:

1. The member of the repository's `[workspace]` whose package name is `Foo`, with its `[package] module` if it sets one.
2. `<root>/Foo/module.jai` for each module root: `modules`, then the folders of `[workspace] modules`, in that order.
3. `Foo/module.jai` at the repository root.

Module roots take the place of one `jacket.toml` per module. `modules` is always a root, and `[workspace] modules = ["stdlib"]` adds the folder `stdlib`. Every folder below a root that holds a `module.jai` is a module, and its name is its path below the root, so `jacket dep add someone/repo#Extensions/Toml` takes `stdlib/Extensions/Toml` and the program imports it as `#import "Extensions/Toml"`. The root is the folder the compiler searches. A root must be a folder inside the repository: an absolute path or one with a `..` part is an error naming the repository's `jacket.toml`. In a dependency the list is data like its member list: it changes where modules are found and nothing else. The language server treats every file below a root as module code, never as a program of its own, and tests in a `tests/` folder stay tests.

The entry records where it found the module:

```toml
Foo = { git = "github.com/someone/repo", version = "^1.2.0", path = "modules/repo", module = "modules/Foo" }
```

- The module is imported as `Foo`, the name of its folder, or by its path below its module root when it is nested. A workspace member whose package name differs from its folder's name is refused. Without `#Module`, a repository with a module at its root, or only one under `modules/`, is added as before; one with several and none at its root fails and lists them.
- Modules from one repository share one submodule, under `modules/<repo>`, and so share one commit. `repo#Bar` joins the checkout only if a release of it is tagged on the checkout's commit. A repository that tags the whole repository (`v1.2.0`) satisfies this for every module. A repository that tags each module (`Foo-v1.2.0`, `Bar-v0.3.0`) is read by that prefix, which `add` sets as `tag-prefix` when it sees such tags; tag lockstep releases of several modules on the same commit.
- `update` moves every module of a repository together, and fails naming both if their newest versions are on different commits. `remove` deletes the submodule with the last module that uses it.
- [Sharing](#shared-dependencies-dedupe) treats each module as a dependency of its own, so a module needed by two packages is one copy. A module's requirements are those of the repository root's `[dependencies]` and of its own workspace member's; the member's entry wins a name both have.

## Settings and environment variables

- `[dependencies]`, `[resolver]`, `[package]` and `[workspace]` in `jacket.toml`, described above.
- `GITHUB_TOKEN`, `GITLAB_TOKEN`: sent only to their own forge's API host.
- `JACKET_FORGE_API`: replaces the forge API base URL, for tests.
- The release-time cache is `dep-release-times.json` under `jacket/` in the user cache folder (`XDG_CACHE_HOME`, `~/Library/Caches` or `LOCALAPPDATA`).

## What it needs

`git` on `PATH`. `curl` on `PATH` for the forge APIs. Related: [jacket](jacket.md), module search order, [toolchain discovery](../targets/toolchain-discovery.md).
