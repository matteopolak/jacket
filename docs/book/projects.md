# Projects

The calculator has grown to the point where another program could want it, and most of what surrounds the code from here on, such as tests, benchmarks and documentation, is easier once it's a project of its own.

## What makes a folder a project

A project is a folder with a `jacket.toml` in it. When you run `jacket` anywhere inside, it looks upward for that file and takes its settings from there, so `jacket check` does the same thing in the root as it does three folders down. `jacket new` creates a folder with the file already in it, and `jacket init` adds one to the folder you're in.

Outside a git repository, both also start one (`git init`), because [dependencies](dependencies.md) are git submodules. Nothing is committed, and `--no-git` leaves it out. Without `git` installed they stop before writing anything and say how to install it.

The settings that matter first are under `[project]`. `entry` names the file that a command starts from when you don't give one.

## A library

The calculator has been a module under its program's `modules` folder. To give it a life of its own, ask for a library instead of a program:

```console cwd=../examples/projects/new
$ jacket new calc --lib
❯ calc  new library
  created    jacket.toml
  created    module.jai
  next       cd calc && jacket check
✓ created calc
```

Here the entry is `module.jai`, the file an `#import` reads, and there's no `build.jai`, since a library is compiled by whoever imports it. The generated `jacket.toml` also has a `[package]` table with a name and a version, which matters once [somebody depends on it](dependencies.md):

```toml
[project]
entry = ["module.jai"]

[package]
name = "calc"
version = "0.1.0"
```

Moving the calculator in is a matter of putting its four files in this folder. `module.jai` keeps what it had, the public types, `calculate` and the `#assert` checks, and loads the other three. Checking a library type checks it without producing anything:

```console cwd=../examples/calc-library/calc
$ jacket check
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 18 ms  100%
✓ checked in 0.02 s
```

This copy leaves out the token listing and its `#module_parameters` to keep the library small. If yours has module parameters, `jacket check` uses their default values.

## Using it from another program

The compiler searches the standard library and a `modules` folder beside your program. Anywhere else has to be listed in `import-path`, relative to the `jacket.toml` that names it. With the program in a folder next to the library, that's the parent folder:

```toml
[project]
entry = ["main.jai"]
import-path = [".."]
```

`#import "calc";` then finds `../calc/module.jai`:

```jai fragment program=../examples/calc-library/app/main.jai
main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    area, error := calculate("width * height", variables, .[]);
```

```console cwd=../examples/calc-library/app
$ jacket run
❯ app  aarch64-apple-darwin · jaic 0.47.0
  front end                 20 ms   25%
  prepare output           2.0 ms    2%
  codegen                   18 ms   22%  cranelift 0.134.4 · 10 threads
  link                      18 ms   22%  ld 27106.1 (Apple)
  unaccounted               22 ms   28%
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.08 s
  running    target/out/host/debug/main
area = 60
```

A path on your own disk is fine while you're working on both at once. When the library lives in somebody else's repository, a [dependency](dependencies.md) is the better tool.

## Formatting

`jacket fmt` rewrites every Jai file in the project in the standard style. In CI you usually want to be told without anything being changed, which is what `--check` does. Take a small addition somebody has made in a hurry:

```jai fragment program=../examples/projects/lint/calc/module.jai
// Adds up a history of results.
total :: (history: [] float64) -> float64 {
    sum: float64;
    count := 0;
    for history sum+=it;
    return sum;
}
```

```console cwd=../examples/projects/lint/calc fails
$ jacket fmt --check .
./module.jai:5
help: run again without --check to format them; each rule is described at https://jacket.matteopolak.com/format-rules
```

It names the first line in each file that it would change. Options such as the indent width go under `[format]`.

## Linting

The linter looks for code that compiles but probably isn't what you meant:

```console cwd=../examples/projects/lint/calc warns
$ jacket lint
warning[unused_variable]: unused variable `count`
   ╭─[module.jai:4:5]
 3 │     sum: float64;
 4 │     count := 0;
   ·     ━━━━━
 5 │     for history sum+=it;
   ╰─
help: remove it
   │
 4 -     count := 0;
   │
   = note: `unused_variable` is `warn` by default
   = note: see https://jacket.matteopolak.com/lint-rules/unused_variable

✓ linted 1 file (1 program checked)  1 warning
```

Every finding names its rule, and `jacket lint --fix` applies the changes that are safe to make by machine. You can decide how much each rule matters for your project in `jacket.toml`, with `allow`, `warn` or `deny`, where `deny` makes the command fail:

```toml
[lint.rules]
unused_variable = "deny"
```

A misspelled key in `jacket.toml` is an error that suggests the right one, and `jacket config show` prints the settings in effect along with where each came from.

## In your editor

`jacket lsp` is a language server, and there are extensions for [VS Code](../editors/vscode-extension.md), [Neovim](../editors/neovim-plugin.md) and [Zed](../editors/zed-extension.md), with notes for [other editors](../editors/other-editors.md). It runs the same compiler and linter you do, reading the same `jacket.toml`, so what's underlined as you type is what `jacket check` and `jacket lint` would say.

[jacket](../tools/jacket.md) describes every key of `jacket.toml`, [jaifmt](../tools/jaifmt.md) the formatting options and [jailint](../tools/jailint.md) the rules.
