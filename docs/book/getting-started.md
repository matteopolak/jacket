# Installation and a first program

Jacket is a toolchain for the Jai language. At its center is the compiler, `jaic`, and around that are a formatter, a linter and a language server for your editor. The command you will type most is `jacket`, which runs the others on a project.

## Installing

On macOS or Linux, use Homebrew or the install script:

```sh
brew install matteopolak/tap/jacket
# or
curl -fsSL https://jacket.matteopolak.com/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://jacket.matteopolak.com/install.ps1 | iex
```

Or with [Scoop](https://scoop.sh):

```powershell
scoop bucket add jacket https://github.com/matteopolak/scoop-bucket
scoop install jacket/jacket
```

To build native programs you also need a linker and your system's libraries. A machine that is already used for development usually has them. If yours doesn't, [Prerequisites](../tools/prerequisites.md) says what to install on each system. For other ways to install Jacket, such as Nix, and for the editor extensions, see [install channels](../tools/install.md).

To check that the install worked, ask for the version:

```sh
jacket --version
```

## Hello, world

A complete program is only a few lines long. Press Run to compile and run it here in your browser, then change the text and run it again.

```jai
#import "Basic";

main :: () {
    print("Hello, world!\n");
}
```

The first line imports the `Basic` module. That is where `print` comes from, along with most of what an everyday program needs. The program starts at `main`, a procedure that takes no arguments, and `print` writes to standard output.

Jai declares a constant with `name :: value`. A procedure is a constant too, one whose value is a block of code, so `main` is declared the same way as a number, a type or a module.

`print` can also put values into the text. It replaces each `%` with the next argument, of any type:

```jai
#import "Basic";

main :: () {
    year := 2026;
    print("% has % days, and pi is about %.\n", year, 365, 3.14159);
}
```

## A project

One file is enough for trying something out. For a program you mean to keep, make a project: a folder with a `jacket.toml` that records how to build it. `jacket new` sets one up:

```console cwd=../examples/getting-started/new
$ jacket new hello
❯ hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
✓ created hello
```

The program itself is in `main.jai`:

```jai fragment program=../examples/getting-started/hello/main.jai
#import "Basic";

main :: () {
    print("Hello from hello!\n");
}
```

`jacket.toml` names the file to build first:

```toml
[project]
entry = ["build.jai"]
```

`build.jai` is a small Jai program too, but it runs during compilation, and its job is to say how `main.jai` gets built: what the executable is called and which compiler options to use. You can leave it alone until you need something unusual. [Build programs](build-programs.md) explains how it works.

## Building and running

Inside the project folder, `jacket run` builds the program and starts it:

```console cwd=../examples/getting-started/hello
$ jacket run
❯ hello  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 21 ms   24%  build script
    compile                 11 ms   13%
    run                     10 ms   12%
  hello                     65 ms   76%
    parse                  1.1 ms    1%
    type check              39 ms   45%
    codegen                6.2 ms    7%  cranelift 0.134.4 · 10 threads
    link                    19 ms   22%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.07 s
  running    target/out/host/debug/hello
Hello from hello!
```

If you only want the executable, run `jacket build`. Either way, it ends up in `target/out/<platform>/debug/` inside the project. `debug` is the build profile: not optimized, with the safety checks on, which is what you want while you are writing code. `jacket build --release` makes an optimized build instead. [Build profiles and the output folder](build-profiles.md) covers both.

## When it doesn't compile

The compiler tells you where a mistake is and why it is one. This program tries to put text in a number:

```jai compile_fail
#import "Basic";

main :: () {
    count: int = "three";
    print("%\n", count);
}
```

`count: int` declares a variable of type `int`, but `"three"` is a `string`. The error points at two places: first the value that doesn't fit, then the `int` that it was expected to match. Change `"three"` to `3` and run it again.

## Commands so far

| Command | Does |
| --- | --- |
| `jacket new NAME` | makes a project folder |
| `jacket build` | builds the project into `target/out/` |
| `jacket run` | builds, then runs the program |
| `jacket run -- ARGS` | passes `ARGS` to the program |

The [tools reference](../reference/tools.md) lists every command and flag.
