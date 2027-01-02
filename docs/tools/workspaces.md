# Workspaces

A workspace is several packages in one repository, with the settings and dependencies they share written once at the root. It works for your own project and for a repository you depend on.

```toml
# jacket.toml at the root
[workspace]
members = ["modules/*", "apps/editor"]   # folders with a jacket.toml; `*` matches within one part
modules = ["stdlib"]                     # module folders besides `modules`

[workspace.lint]                         # applies to every member
max-nesting = 4

[workspace.package]
jacket-version = ">=0.46"

[workspace.dependencies]                 # one submodule under the root
json = { git = "someone/json", version = "^1.2" }
```

```toml
# modules/Parser/jacket.toml
[package]
name = "Parser"

[lint]
max-nesting = 6                          # overrides this key; the others are inherited

[dependencies]
json = { workspace = true }              # the root's pin
```

## Members

A `jacket.toml` is a member when the nearest folder above it with `[workspace] members` lists it. A folder with its own git checkout, such as a dependency under `modules/`, is never matched by `*`.

Members import each other by package name: `#import "Parser"` works in any of them. A dependency's workspace never reaches your program this way. Set `[package] publish = false` on a member that is shared support code, so that people who depend on the repository cannot add it.

## Shared settings

Every table of [`jacket.toml`](jacket.md#jackettoml) under `[workspace]` applies to the root and every member: `[workspace.lint]`, `[workspace.format]`, `[workspace.test]`, `[workspace.target.<name>]`, `[workspace.profile.<name>]`, `[workspace.package]` and so on. A member's table of the same name overrides it key by key, and a list such as `[[lint.overrides]]` is replaced whole. A member's `name`, `module` and `import-path` are never inherited. A member's build profile can inherit only a built-in profile or one it defines itself.

## Shared dependencies

A member names each dependency it uses with `name = { workspace = true }`. It may add `version = "^1.4"` to narrow the range, which must admit the root's pin. Any other key beside it is an error: the pin changes in `[workspace.dependencies]`.

`jacket dep add`, `update`, `remove`, `sync` and `check`, run in any member, work on the root's entries and submodules. Members write their own `{ workspace = true }` lines. `dep remove` refuses a dependency while a member still names it.

## Running commands

- `-p NAME` runs `build`, `check`, `run`, `test`, `bench`, `lint`, `fmt` or `doc` in one member, named by package name or path.
- `jacket test`, `bench`, `lint` and `fmt` at the root with no paths run once in each member, with its settings, and exit with the first failure.
- A file is formatted with the same settings whether you run `jacket fmt` at the root, in the member or from an editor.

## Several modules in one repository

`jacket dep add someone/repo#Foo@^1.2` takes one module from a repository that holds several. The repository needs no `jacket.toml`. `Foo` is the first of:

1. the workspace member whose package name is `Foo`;
2. `<root>/Foo/module.jai` for each module root, which are `modules` and then the folders of `[workspace] modules`;
3. `Foo/module.jai` at the repository root.

A nested module is named by its path below a module root, so `jacket dep add someone/repo#Extensions/Toml` takes `stdlib/Extensions/Toml` when `stdlib` is a root, and you import `"Extensions/Toml"`. Without `#Module`, a repository with no module at its root and several below it fails and lists them.

```toml
Foo = { git = "someone/repo", version = "^1.2.0", path = "modules/repo", module = "modules/Foo" }
```

Modules from one repository share one submodule and so one commit. `update` moves them together, and `remove` deletes the submodule with the last of them. Tag releases of the whole repository (`v1.2.0`), or per module (`Foo-v1.2.0`), which `add` records as `tag-prefix`; with per-module tags, put the releases that must be used together on one commit.

## Without a workspace

A `modules/` folder beside the files that import from it also shares code within a repository. `#import` looks there first, and a dependency's internal `modules/` folders never reach your program.
