# Installation and a first program

Jacket is a set of tools for the Jai language: a compiler (`jaic`), a formatter, a linter, a language server for editors, and `jacket`, which runs them all for a project. This chapter installs them, then writes, builds and runs a program twice: once in this page and once on your machine.

## Installing

On macOS and Linux, install with Homebrew or the install script:

```sh
brew install matteopolak/tap/jacket
# or
curl -fsSL https://jacket.matteopolak.com/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://jacket.matteopolak.com/install.ps1 | iex
```

Building a native program also needs a linker and the system libraries, which most machines that build C already have. [Prerequisites](../tools/prerequisites.md) lists them per system, and [install channels](../tools/releases.md#install-channels) lists every other way to install, Nix and the editor extensions among them.

Check that the tools are on your `PATH`:

```sh
jacket --version
```

## Hello, world

Here is a whole Jai program. Press Run to compile and run it in your browser, then change the text and run it again.

```jai
#import "Basic";

main :: () {
    print("Hello, world!\n");
}
```

Three things are going on. `#import "Basic"` brings in the `Basic` module, which holds `print` and most of what everyday programs use. `main :: () { ... }` declares a procedure named `main` that takes nothing; the program starts there. And `print` writes its text to standard output.

The `::` is worth a second look. In Jai, `name :: value` declares a constant, and a procedure is a constant whose value is a block of code. You will see the same `::` for numbers, types and modules in the next chapters.

`print` also fills in values. Each `%` in the text is replaced by the next argument, whatever its type:

```jai
#import "Basic";

main :: () {
    year := 2026;
    print("% has % days, and pi is about %.\n", year, 365, 3.14159);
}
```

## A project

A single file is enough to try something. A program you keep grows into a project: a folder with a `jacket.toml` that says how to build it. `jacket new` makes one:

```console cwd=../examples/getting-started/new
$ jacket new hello
created program hello in hello: jacket.toml, build.jai, main.jai
```

`main.jai` is the program:

```jai fragment
// hello/main.jai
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

That file, `build.jai`, is itself a small Jai program, which the compiler runs while it compiles. It sets up the build of `main.jai`: the name of the executable, and the options it is built with. Most projects never touch it until they need something special; [Build programs](build-programs.md) explains how it works.

## Building and running

`jacket run` builds the project and starts the program:

```console cwd=../examples/getting-started/hello
$ jacket run
   Compiling hello (build.jai)
    Finished debug [unoptimized] in 0.14s
     Running `hello`
Hello from hello!
```

`jacket build` does the first half, building without running. Both write into `target/` inside the project: the executable goes to `target/out/<platform>/debug/`. `debug` is the build profile, an unoptimized build with the safety checks on, which is what you want while writing code. `jacket build --release` makes an optimized one; [Build profiles and the output folder](build-profiles.md) covers both.

When the compiler finds a mistake, it says where and why. Run this one:

```jai compile_fail
#import "Basic";

main :: () {
    count: int = "three";
    print("%\n", count);
}
```

`count: int` declares a variable of type `int`, and `"three"` is a `string`. The message points at the value it could not use, then at the type that made it wrong. Change `"three"` to `3` and Run again.

## Commands so far

| Command | Does |
| --- | --- |
| `jacket new NAME` | makes a project folder |
| `jacket build` | builds the project into `target/out/` |
| `jacket run` | builds, then runs the program |
| `jacket run -- ARGS` | passes `ARGS` to the program |

Every command and flag is in the [tools reference](../reference/tools.md). The next chapter starts on the language itself: values, types and how a program names them.
