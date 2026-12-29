# Installation and a first program

Jacket is a toolchain for Jai. It comes with a compiler called `jaic`, a formatter, a linter and a language server for your editor, and most of the time you'll reach all of them through a single command, `jacket`.

## Installing

On macOS and Linux you can install it with Homebrew or with the install script, whichever you prefer:

```sh
brew install matteopolak/tap/jacket
# or
curl -fsSL https://jacket.matteopolak.com/install.sh | sh
```

On Windows there is a PowerShell script:

```powershell
irm https://jacket.matteopolak.com/install.ps1 | iex
```

and a [Scoop](https://scoop.sh) bucket:

```powershell
scoop bucket add jacket https://github.com/matteopolak/scoop-bucket
scoop install jacket/jacket
```

Building native programs also takes a linker and your system's libraries, which a machine that's already set up for development will usually have. On Windows, jacket uses Visual Studio's unless you [set it to use GCC](../targets/windows.md#mingw-w64-on-windows). [Prerequisites](../tools/prerequisites.md) lists what to install if yours doesn't, and [install channels](../tools/install.md) covers Nix, prebuilt archives and the editor extensions. Once that's done, `jacket --version` should tell you which version you have.

## A first program

Put this in a file called `hello.jai`, or change it and run it right here:

```jai
#import "Basic";

main :: () {
    year := 2026;
    print("Hello! % has % days.\n", year, 365);
}
```

`Basic` is the module that `print` comes from, along with most of the other things an ordinary program reaches for, and `main` is where execution starts. Each `%` in the string is replaced by the next argument, and `print` works out how to write it from the argument's type.

The two colons in `main :: ()` declare a constant. Procedures are constants whose value happens to be code, which is why `main` is declared in the same way you would name a number or a type, whereas `year :=`, with a colon and an equals sign, declares an ordinary variable.

To run the file on your own machine, hand it to `jacket`:

```sh
jacket run hello.jai
```

## Starting a project

A single file is fine for trying things out, but for anything you intend to keep it's worth letting `jacket new` set up a folder:

```console cwd=../examples/getting-started/new
$ jacket new hello
❯ hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
✓ created hello
```

Your program goes in `main.jai`:

```jai fragment program=../examples/getting-started/hello/main.jai
#import "Basic";

main :: () {
    print("Hello from hello!\n");
}
```

`jacket.toml` is the project's configuration. Besides noting which version of Jacket made the project, it says where a build starts:

```toml
[project]
entry = ["build.jai"]
```

That entry is `build.jai` and not `main.jai`. The build file is written in Jai as well, but it runs while the compiler is running, and it decides how `main.jai` gets built, including what the executable is called and which options it's compiled with. You can ignore the generated one for a long while, until the day you want your build to do something that a settings file couldn't express, which is what [Build programs](build-programs.md) is about.

Outside a git repository, `jacket new` also starts one and lists `.git` with what it created ([Projects](projects.md) has the details).

From inside the folder, `jacket run` builds the project and then starts it:

```console cwd=../examples/getting-started/hello
$ jacket run
❯ hello  aarch64-apple-darwin · jaic 0.48.0
  build.jai                 21 ms   24%  build script
    compile                 11 ms   13%
    run                     10 ms   12%
  hello                     65 ms   76%
    parse                  1.1 ms    1%
    type check              39 ms   45%
    codegen                6.2 ms    7%  direct · 10 threads
    link                    19 ms   22%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.07 s
  running    target/out/host/debug/hello
Hello from hello!
```

The rows above the program's own output show where the build spent its time, with `build.jai` counted separately from the program it builds. If all you want is the executable, `jacket build` does the same work and stops short of running anything.

What you get by default is a debug build, which compiles quickly and keeps the runtime checks on, so that an index past the end of an array stops the program on the line that did it. When you want an optimized build without those checks, add `--release`. The two go into separate folders under `target/out/`, and [Build profiles and the output folder](build-profiles.md) has the details.

## When it doesn't compile

The compiler will refuse this program, which tries to store a string in an integer:

```jai compile_fail
#import "Basic";

main :: () {
    port: int = "8080";
    print("listening on %\n", port);
}
```

The message marks both ends of the disagreement, the value that didn't fit and the declaration that says what was expected, which saves you a search when the two are far apart. Jai won't parse the text into a number on your behalf, so the fix here is to write `8080` without the quotes.

The [tools reference](../reference/tools.md) lists the rest of `jacket`'s commands. The ones you're likely to want soon are `jacket check`, which type-checks without producing anything, and `jacket fmt`, which formats your code.
