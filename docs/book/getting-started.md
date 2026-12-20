# Installation and a first program

Jacket is a set of tools for the Jai language: a compiler (`jaic`), a formatter, a linter, a language server for editors, and `jacket`, which runs them all for a project.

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

Or with [Scoop](https://scoop.sh):

```powershell
scoop bucket add jacket https://github.com/matteopolak/scoop-bucket
scoop install jacket/jacket
```

Building a native program also needs a linker and the system libraries, which most development machines already have. [Prerequisites](../tools/prerequisites.md) lists them per system, and [install channels](../tools/install.md) lists every other way to install, Nix and the editor extensions among them.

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

`#import "Basic"` imports the `Basic` module, which has `print` and most of what everyday programs need. `main :: () { ... }` declares the procedure `main`, which takes no arguments; the program starts there. `print` writes its text to standard output.

In Jai, `name :: value` declares a constant, and a procedure is a constant whose value is a block of code. The same `::` declares numbers, types and modules.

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
> hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
+ created hello
```

`main.jai` is the program:

```jai fragment
// hello/main.jai
#import "Basic";

main :: () {
    print("Hello from hello!\n");
}
```

`jacket.toml` sets the file to build first:

```toml
[project]
entry = ["build.jai"]
```

That file, `build.jai`, is itself a small Jai program, which the compiler runs while it compiles. It sets the name of the executable and the options `main.jai` is built with. Most projects leave it alone until they need something special; [Build programs](build-programs.md) explains how it works.

## Building and running

`jacket run` builds the project and starts the program:

```console cwd=../examples/getting-started/hello
$ jacket run
> hello  aarch64-apple-darwin . jaic 0.47.0
  toolchain              custom stdlib
  build.jai                 15 ms   19%  build script
    compile                5.7 ms    8%
    run                    9.0 ms   12%
  hello                     61 ms   81%
    parse                  0.9 ms    1%
    type check              36 ms   47%
    codegen                5.0 ms    7%  cranelift 0.134.4 . 10 threads
    link                    20 ms   26%  ld 27106.1 (Apple) via cc 21.0.0
  output                 target/out/host/debug/hello
+ built debug [unoptimized] in 0.05 s
  running    target/out/host/debug/hello
Hello from hello!
```

`jacket build` builds without running. Both write into `target/` inside the project: the executable goes to `target/out/<platform>/debug/`. `debug` is the build profile, an unoptimized build with the safety checks on, which is what you want while writing code. `jacket build --release` makes an optimized one; [Build profiles and the output folder](build-profiles.md) covers both.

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

Every command and flag is in the [tools reference](../reference/tools.md).
