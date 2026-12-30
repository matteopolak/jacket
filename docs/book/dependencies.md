# Dependencies

[Projects](projects.md) got a second program to use the calculator by pointing it at a folder next door, which works as long as you wrote both. For somebody else's code there's `jacket dep`. It brings a repository into your project as a git submodule under `modules/`, a folder the compiler already searches, and writes down in `jacket.toml` which version you asked for.

> [!WARNING]
> `jacket dep` is new and may change in any release.

## Adding one

Your project needs to be a git repository. Name the library and jacket takes the newest release it's willing to:

```console cwd=../examples/dependencies/app world=../examples/dependencies/world
$ jacket dep add someone/library
❯ library  someone/library
  version    v1.2.1  ^1.2.1
  commit     233e2c4
  path       modules/library
  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
             min-release-age 3d + up to 2d of jitter
✓ added library
$ cat jacket.toml
[project]
entry = ["main.jai"]

[resolver]
min-release-age = "3d"
release-age-jitter = "2d"
seed = "k3v9q2xh"

[dependencies]
library = { git = "someone/library", version = "^1.2.1" }
```

This project's `jacket.toml` already shortens the wait, described below, to three days.

`someone/library` is short for a repository on GitHub, and other hosts work when you write out the address, as in `codeberg.org/user/repo` or a full git URL. After that the module is imported like any other, under the name in the listing:

```jai fragment
#import "library";
```

Nothing is committed for you. The edit to `jacket.toml`, the new `.gitmodules` entry and the submodule are yours to review and commit together. Git records the exact commit of a submodule, so there's no separate lockfile to keep in step.

To ask for something other than the newest release, add `@` and a version, a range such as `^1.2`, a tag or a commit:

```console cwd=../examples/dependencies/app world=../examples/dependencies/world
$ jacket dep add someone/library@1.2.0
❯ library  someone/library
  version    v1.2.0
  commit     7d10978
  path       modules/library
✓ added library
```

## New releases have to wait

The first listing mentions a newer version that was held back. A release has to have been public for a while before jacket takes it, two weeks or a little more by default, on the theory that a compromised or badly broken release is likelier to be noticed by someone else in that window than by you on the day it appears. Asking for the young version by name doesn't get around this:

```console cwd=../examples/dependencies/app world=../examples/dependencies/world fails
$ jacket dep add someone/library@v1.3.0
error: library v1.3.0 was published 20 hours ago; min-release-age is 3d, plus up to 2d of jitter (this version waits 4d 2h 11m)
note: to accept it, pass `--min-release-age 0`, which records this on its entry:
      library = { git = "someone/library", tag = "v1.3.0", min-release-age = "0" }
```

The error says how to accept it anyway, and doing so records the exception in `jacket.toml`, where whoever reviews the change will see it. The waiting period is set under `[resolver]`:

```toml
[resolver]
min-release-age = "3d"         # 0 turns the policy off
release-age-jitter = "2d"
seed = "k3v9q2xh"
```

The jitter adds a different extra wait to each version, so that projects don't all start accepting a release at the same moment. The `seed` makes your project's waits come out the same on every machine, and jacket writes one if you haven't.

Publish dates come from the releases on GitHub, GitLab and Codeberg. A library hosted elsewhere, or one without releases, has no date to check and needs the exception written on its entry.

## Day to day

```console cwd=../examples/dependencies/app world=../examples/dependencies/world
$ jacket dep add someone/library
❯ library  someone/library
  version    v1.2.1  ^1.2.1
  commit     233e2c4
  path       modules/library
  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
             min-release-age 3d + up to 2d of jitter
✓ added library
$ jacket dep list
❯ dependencies  1 dependency
  name     asked   resolved  commit   path             newer
  library  ^1.2.1  v1.2.1    233e2c4  modules/library  v1.3.0 held back
✓ 1 dependency checked out
$ jacket dep update library
❯ update  library
  library    up to date
  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
             min-release-age 3d + up to 2d of jitter
✓ nothing to update
$ jacket dep remove library
❯ library  modules/library
✓ removed library
```

`dep list` shows what's pinned and whether something newer exists, and `dep update` moves to the newest version that both your range and the waiting period allow. As with `add`, the changes are left for you to commit. `jacket dep` refuses to remove or share a clone that holds uncommitted changes, or commits on a branch or stash that no remote has.

## On another machine

A fresh clone has the entries but empty submodule folders, and a build stops with a note saying so. This fills them in:

```sh
jacket dep sync
```

Building never goes to the network on its own. In CI, follow `dep sync` with `dep check`, which confirms that `jacket.toml` and the submodules agree and that no tag has been moved to another commit since you pinned it:

```console cwd=../examples/dependencies/app world=../examples/dependencies/world
$ jacket dep add someone/library
❯ library  someone/library
  version    v1.2.1  ^1.2.1
  commit     233e2c4
  path       modules/library
  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
             min-release-age 3d + up to 2d of jitter
✓ added library
$ jacket dep check
❯ check  1 dependency
✓ 1 dependency agrees with its pin
```

If your project already has submodules under `modules/` that you added by hand, `jacket dep init` writes entries for them.

## C and C++ libraries

For well-known C and C++ libraries there's nothing to find or bind. Jacket knows how to fetch over 50 of them, compile them and write their Jai declarations, SDL3, raylib, Box2D, Dear ImGui and SQLite among them. `jacket dep search` lists them all, and you add one by its name alone, with no repository:

```sh
jacket dep add sdl3
```

That adds a line to `jacket.toml` and no submodule. The libraries are all imported from the same place:

```jai fragment
#import "Extensions/Bindings/SDL3";
```

Once your program has the import, `jacket dep sync` gets the library ready. There's nothing to do for the version Jacket comes with, because that one is already built.

A version after `@` works as it does for a repository, so `jacket dep add sdl3@~3.2` stays on SDL 3.2. Jacket then compiles that version on your machine. [C and C++ libraries](../tools/c-libraries.md) has the full list, what a build needs and which of them work in a web page.

## Publishing a library

A library needs no registry, only a git repository with tags for its releases. A `[package]` table in its `jacket.toml` says the rest, such as the name people import it by:

```toml
[package]
name = "calc"
version = "0.1.0"
platforms = ["macos", "linux", "windows"]

[dependencies]
utf8 = { git = "github.com/x/utf8", version = "^0.4" }
```

A library's own `[dependencies]` come along with it, and where several packages need compatible versions of one module they share a single copy, so their types match. Nothing else in a dependency's `jacket.toml` has any effect on your build.

[Dependencies](../tools/dependencies.md) covers the version schemes, how shared copies are chosen, repositories that hold several modules, and workspaces.
