# Dependencies (`jacket dep`)

`jacket dep` looks after the modules your project uses, which live as git submodules under `modules/`, and the [C libraries jacket builds](#libraries-jacket-builds) for you. You pin each one in `jacket.toml`, and the submodule's commit is the lock, so there is no lockfile. The [dependencies chapter](../book/dependencies.md) walks through a first dependency.

```sh
jacket dep add someone/library          # pin the newest stable version
jacket dep add someone/library@^1.2     # pin the newest version in a range
jacket dep list                         # what is pinned, and what is newer
jacket dep update                       # move to the newest version the range allows
jacket dep sync                         # after a fresh clone: check out every pin, build imported libraries
jacket dep check                        # in CI: confirm everything agrees
```

```jai fragment
#import "library";
```

## Commands

| Command | Does |
| --- | --- |
| `add <spec> [--name N] [--module P] [--scheme S] [--tag-prefix T] [--min-release-age AGE]` | adds a submodule and its entry, or the entry of a library |
| `update [name] [--to TAG] [--min-release-age AGE]` | moves dependencies to the newest version their ranges and the policy allow |
| `list [--all-tags] [--offline]` | shows what is pinned and the newer version each range allows |
| `sync [FILE] [--target T]` | checks out every pin, and fetches and builds the libraries the program imports |
| `check [--offline]` | checks that `jacket.toml` and the submodules agree and that no tag has moved |
| `remove <name>` | removes the submodule, its folder and its entry |
| `init [--reseed]` | adopts submodules you added by hand |
| `search [text]` | lists the libraries jacket can build; needs no project |

`dep` edits `jacket.toml`, `.gitmodules` and the submodules and never commits, so review and commit those yourself. Building never uses the network: `add`, `update`, `sync` and `init` fetch when you run them, `check` and `list` ask remotes for their tags unless `--offline`, and a build that finds a submodule or library missing fails and names `jacket dep sync`.

Commands that change something run one at a time in a repository, and when a step fails, `dep` puts the submodules and `jacket.toml` back as they were. Ctrl+C during a change waits for that to finish, and a second Ctrl+C stops at once.

### Adding

`<spec>` is `user/repo` for GitHub, a host path (`codeberg.org/x/y`) or a git URL, with an optional `#Module` ([several modules in one repository](workspaces.md#several-modules-in-one-repository)) and an optional `@` followed by a version, range, tag or commit. With nothing after `@`, you get the newest stable version, recorded as `version = "^X.Y.Z"`. A full version names that tag, and a partial one (`@1.2`) or one with an operator is a range. A relative local path is recorded as an absolute one, and `add` refuses to replace an existing folder that is not a submodule unless you give `--name`.

The module must be at the repository's root, or be the only folder under its `modules/`. Otherwise name it with `--module`, or with the library's own [`[package] module`](#publishing-a-package).

### Updating and removing

`update` picks every version before it changes anything, and if one dependency then fails, the others move back. `update --to TAG` fails when the policy refuses that tag. `remove` refuses a checkout with uncommitted changes or commits that no remote or tag has.

### Fresh clones and CI

`sync` checks out every pinned commit. It also follows the `#import` and `#load` lines from the files in `[project] entry` and `tests` (every file when there is no `entry`), and builds the [libraries](#libraries-jacket-builds) they reach. In CI, run `jacket dep sync` and then `jacket dep check`.

### Adopting existing submodules

`jacket dep init` scans the module folders a compile would search. Each submodule becomes an entry, pinned to the tag on its checked-out commit or else to the commit. A folder with no remote is listed as `vendored` and left alone; `jacket dep add <spec> --name <folder>` replaces one with a submodule.

## Entries in `jacket.toml`

```toml
[dependencies]
library = { git = "someone/library", version = "^1.2" }   # in modules/library
sdl_ext = { git = "https://codeberg.org/x/sdl_ext", rev = "3f9c2a1" }   # no tags: pinned by commit
utf8    = { git = "x/utf8", tag = "v0.4.1", min-release-age = "0" }     # no waiting period for this one

[resolver]
min-release-age = "3d"
release-age-jitter = "2d"
seed = "k3v9q2xh"        # written by the first `add` or `init`; commit it
dedupe = true            # the default; false gives each package its own copy
```

| Key | Meaning |
| --- | --- |
| `git` | the repository, written as in `add` |
| `version`, `tag`, `rev` | a range, a tag or a commit; exactly one |
| `path` | the folder, `modules/<name>` by default |
| `module` | the module's folder when it is not the repository's root |
| `scheme`, `tag-prefix` | how tags read as [versions](#versions) |
| `min-release-age` | replaces the [release-age policy](#release-age-policy) for this entry |

`jacket` adds the folder holding each dependency to the program's import folders, so a program whose `entry` is in `src/` finds them too. Running the compiler alone searches only the `modules` folder beside the main file.

## Versions

Versions are the repository's tags, on any git host.

| `scheme` | Tags | Notes |
| --- | --- | --- |
| `semver` (default) | `1.2.3`, `v1.2.3`, `1.2.3-rc.1` | pre-releases only when the range names one; `0.8` reads as `0.8.0` |
| `calendar` | `2024.05.01`, `2024.5`, `24.05` | compared field by field |
| `integer` | `42`, `r42`, `v42` | one number |

`tag-prefix = "alpha-"` strips a fixed prefix first. Ranges are `^1.2`, `~1.2.3`, `>=1.0, <2.0`, `=1.4.0` and `*`; calendar and integer schemes take only the comparison forms. Tags that do not parse are skipped, and `list --all-tags` shows them. A repository with no usable tags is pinned by commit (`rev`) to its default branch, which `update` then follows.

A pinned tag that someone has pushed again to another commit makes `check` and `update` fail, naming the tag and both commits.

## Release-age policy

A version has to have been public for a while before `dep` accepts it. This applies to every version, including one you name.

| Key | Meaning |
| --- | --- |
| `min-release-age` | how long a version must have been published (default `2w`; `0` turns the policy off) |
| `release-age-jitter` | an extra wait between 0 and this, different for each version (default `3d`) |

The extra wait comes from `seed`, the package and the version, so it is the same on every machine that has the project's `seed`. When the newest version is too new and an older one is taken, the output shows a `held back` row with the newer release and how long it still waits. Naming a version that is too new is an error:

```text
error: library v1.3.0 was published 20 hours ago; min-release-age is 3d
note: to accept it, pass `--min-release-age 0`, which records this on its entry:
      library = { git = "someone/library", tag = "v1.3.0", min-release-age = "0" }
```

Publish dates come from releases on GitHub, GitLab and Codeberg. Commit and tag dates are ignored, because whoever made them chose them. So a tag without a release, a library on another host or a commit (`rev`) cannot be checked, and needs `min-release-age = "0"` on its entry while a policy is on. Set `GITHUB_TOKEN` or `GITLAB_TOKEN` if a forge rate-limits you; each is sent only to its own forge.

## Libraries jacket builds

Jacket can fetch the source of well-known C and C++ libraries, write their Jai declarations and compile them on your machine. [C and C++ libraries](c-libraries.md) lists them. Each is imported as `Extensions/Bindings/<Name>`:

```jai fragment
raylib :: #import "Extensions/Bindings/Raylib";
```

```sh
jacket dep search raylib      # import names and tested versions
jacket dep add raylib@^5      # accept version 5
jacket dep sync               # fetch and build what the program imports
```

```toml
[dependencies]
raylib = { bindings = "raylib", version = "^5", resolved = "5.5", sha256 = "..." }
lz4 = { bindings = "lz4" }
```

- With a `version`, `dep` records the release it chose and the hash of its source, and every later fetch must match. `add` says when a version is untested.
- With no `version`, the entry means the version jacket ships, which moves with jacket. A program that wants only that needs no entry, and a release ships it [already built](recipes.md#libraries-a-release-ships-built).
- Versions are the upstream project's tags, under the same ranges and release-age policy as git dependencies.
- A program holds one version of a C library. The ranges of your project and its packages are solved together, and ranges no version satisfies are an error naming the packages.
- A library can need another one, and `add` writes an entry for that too.

`sync` builds the libraries your program's imports reach. It does not see an import that `#insert` makes, so add that library by name and import it in a file, and run `sync` again after updating jacket. For another system or CPU, run `jacket dep sync --target <target>` ([other targets](recipes.md#other-targets)).

Building needs a C and C++ compiler, [libclang](recipes.md#libclang) and the bindings generator ([recipes](recipes.md#the-generator)). Builds are kept in your cache folder and shared between projects; `modules/.bindings` records where they are and is not committed.

## Publishing a package

A library needs only a git repository with tags. A `[package]` table says the rest:

```toml
[package]
name = "my_lib"          # the import name; default: the repository's name
version = "1.2.0"        # optional; `add` warns when it differs from the tag
module = "src/My_Lib"    # the folder with module.jai; default: the repository root
jacket-version = ">=0.40"
platforms = ["macos", "linux", "windows"]
```

From a dependency's `jacket.toml`, `dep` reads only `[package]`, `[dependencies]` and the `[workspace]` member list, so a dependency can never change how your program builds. A `jacket-version` that yours does not meet fails `add` and `update`, and `platforms` without your system is a warning. A package's `import-path` applies only to its own files, and it and `module` must stay inside the package.

A module is imported by its folder's name. For a root module that is the submodule folder, which `add` names after `[package] name`; for a module in a subfolder, `name` must equal the folder's name.

## Shared dependencies

A dependency's own `[dependencies]` come with it. By default, packages that need compatible versions of a module share one copy, so the types match, as in Cargo. Versions are compatible within a major version (or `0.<minor>` below 1.0).

- The copy is the newest version that every requirer admits and the policy accepts. Your project's own entry keeps its pin.
- A second, incompatible group gets its own copy under `modules/.versions/`, and each package imports the copy its range allows. The two are separate modules, so a type from `foo 2.x` cannot be passed to code built against `foo 1.x`.
- `add`, `update` and `remove` write these as entries with `shared = true`. Do not edit them; a copy goes with the last package that needs it.
- Requirers that share no version within a group, or disagree about the repository, `scheme` or `tag-prefix`, are a conflict, and the error names them. `list` shows which copy each requirer uses.

Set `[resolver] dedupe = false` to give every package its own copy as its own submodule.

## Workspaces

A workspace is several packages in one repository with settings and dependencies written once at the root. See [workspaces](workspaces.md).

## Git and errors

`dep` runs the `git` on your `PATH`, so your SSH keys and credential helpers work as for any submodule, and it never prompts on the terminal. It needs the project to be a git repository (`git init`), and `curl` when a release-age policy applies. A remote that cannot be read is reported with its address.
