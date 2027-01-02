<img src="docs/images/banner.svg" alt="Jacket" width="200">

<p>
  <a href="https://github.com/matteopolak/jacket/actions/workflows/ci.yml"><img src="https://github.com/matteopolak/jacket/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/matteopolak/jacket/releases/latest"><img src="https://img.shields.io/github/v/release/matteopolak/jacket" alt="Latest release"></a>
  <a href="https://jacket.zulipchat.com/register/"><img src="https://img.shields.io/badge/chat-on%20Zulip-blue?logo=zulip" alt="Chat on Zulip"></a>
</p>

<p>
  <a href="https://jacket.matteopolak.com"><b>API docs</b></a> ·
  <a href="docs/README.md"><b>Guides and reference</b></a> ·
  <a href="https://github.com/matteopolak/jacket/wiki/Specification"><b>Specification</b></a> ·
  <a href="https://github.com/matteopolak/jacket/wiki">Wiki</a> ·
  <a href="https://jacket.matteopolak.com/playground">Playground</a> ·
  <a href="https://jacket.zulipchat.com/register/"><b>Chat on Zulip</b></a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Jacket is a toolchain for the [Jai](https://en.wikipedia.org/wiki/Jai_(programming_language)) programming language, written from scratch: a compiler (`jaic`), a language server (`jailsp`), a formatter (`jaifmt`) and a linter (`jailint`), with a `jacket` command that runs them for a project configured by one `jacket.toml` and also handles tests, benchmarks, API docs and git dependencies. The standard library is written in Jai, with [extension modules](docs/extensions/README.md) for JSON, HTTP, Postgres, regular expressions, TOML, WebGPU and more.

> [!WARNING]
> Jacket is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project. It is built solely from public Jai code and public videos and talks about Jai ([sources](docs/sources)). It aims to be as compatible as possible, but it will almost certainly differ from Jai in small and large ways. Please [report a difference](https://github.com/matteopolak/jacket/issues/new/choose) when public code or a talk shows what the behaviour should be, and link to it. Jacket will keep being maintained and improved after Jai is released.

### Documentation

- [API reference](https://jacket.matteopolak.com) for the standard library, with runnable examples
- [Language specification](https://github.com/matteopolak/jacket/wiki/Specification): the rules of Jai by topic, with a source for each and indexes of keywords, directives and operators
- [The book and guides](docs/README.md): the language, testing, benchmarking, documenting a library, memory safety, other targets, dependencies
- [Command-line reference](docs/reference/tools.md) and [lint rules](docs/reference/lint-rules.md)
- [Features](docs/features.md): what works and what is missing
- [Wiki](https://github.com/matteopolak/jacket/wiki): the same guides and specification, updated with every change to them, plus benchmark results

### Example

This program reads JSON into a struct and writes another struct out as JSON:

```jai
#import "Basic";
#import "Extensions/Json";

User :: struct {
    name: string;
    languages: [..] string;
}

main :: () {
    text := #string JSON
{"name": "Ada", "languages": ["Jai", "C"]}
JSON;
    user, error := from_json(User, text);
    assert(error.kind == .NONE, "%", error.message);
    defer free_json(*user);

    print("% writes %\n", user.name, user.languages);
    print("%\n", to_json(User.{ name = "Grace" }));
}
```

![Output of jacket run users.jai: Ada's name and languages, then the JSON of a Grace user](docs/assets/readme/users.svg)

### Usage

Install on macOS or Linux with Homebrew or the install script:

```sh
brew install matteopolak/tap/jacket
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

`jacket upgrade` updates it later, or `scoop update jacket` if Scoop installed it, and [install channels](docs/tools/install.md) covers Nix, prebuilt archives and CI. To change jacket itself, [build it from source](docs/building.md).

`jacket new` creates a project:

![Output of jacket new hello](docs/assets/readme/new.svg)

In the new folder `jacket run` builds the program and starts it:

![Output of jacket run: Hello from hello!](docs/assets/readme/run.svg)

A test is a procedure marked `@test` in a file under `tests/`, which `jacket test` finds and runs:

```jai
// hello/tests/greeting.jai
#import "Basic";
#import "Extensions/Testing";

greets_by_name :: () {
    greeting := tprint("Hello from %!", "hello");
    expect_equal(greeting, "Hello from hello!");
} @test
```

![Output of jacket test: 1 test run, 1 passed](docs/assets/readme/test.svg)

`jacket dep` adds git repositories, and also over 50 [C and C++ libraries](docs/tools/c-libraries.md), such as SDL3, raylib, Box2D and SQLite, by name and with Jai declarations ready to import:

```sh
jacket dep search      # list the libraries
jacket dep add sdl3    # then #import "Extensions/Bindings/SDL3";
jacket dep sync        # fetch and build what the program imports
```

Every tool reads its settings from `jacket.toml`, so your editor, your build and CI behave the same way:

```toml
[project]
entry = ["build.jai"]
import-path = ["src"]          # folders `#import` searches

[format]                       # jaifmt
indent-width = 4
max-width = 100

[lint.rules]                   # jailint
unused_variable = "deny"

[test]                         # jacket test
timeout = 30

[target.pi]                    # jacket run --target pi
triple = "armv7-unknown-linux-gnueabihf"
runner = "qemu-arm -L {sysroot} {exe}"
```

VS Code has the [Jacket extension](https://marketplace.visualstudio.com/items?itemName=matteopolak.jacket), also on Open VSX, Neovim 0.11+ has [jacket.nvim](editors/nvim/README.md), and any other editor can run `jailsp` over stdio.

### Tools

| Tool | What it does |
| --- | --- |
| `jaic` | Compiles Jai to native executables and libraries, or runs it in its interpreter (`-interp`). |
| `jailsp` | Language server: errors and lints as you type, hover with types and layout, completion with auto-import, go to definition, rename, inlay hints, code actions. |
| `jailint` | Reports mistakes, [memory bugs](docs/book/memory-safety.md) and performance pitfalls; `jacket lint --fix` applies the safe fixes. |
| `jaifmt` | Formats Jai code ([rules](docs/tools/jaifmt-rules.md)). |
| `jacket` | Runs the tools above, plus [tests](docs/book/testing.md), [benchmarks](docs/book/benchmarking.md), [API docs](docs/book/documenting.md) and [dependencies](docs/book/dependencies.md). `jacket migrate` updates older Jai code. |

### Platform support

Jacket runs on macOS, Linux and Windows, on x86-64 and arm64, and builds programs for any of those as well as Android, iOS, WebAssembly, 32-bit and big-endian Linux and boards with no operating system, down to the 8-bit AVR ([other targets](docs/book/other-targets.md)). Cross targets are experimental.

### Contributing

Bug reports and feature requests are welcome as [issues](https://github.com/matteopolak/jacket/issues/new/choose); pull requests aren't accepted (see [CONTRIBUTING.md](CONTRIBUTING.md)). Jacket is built only from public sources: public Jai code, videos, talks and posts.

### License

[AGPL-3.0-or-later](LICENSE), with an [exception](LICENSE-EXCEPTION): programs you compile with Jacket and sites you make with `jacket doc` can use any license. The standard library ([`stdlib/`](stdlib/LICENSE.md)) is also available under MIT OR Apache-2.0. The editor grammars and Neovim plugin ([`editors/`](editors/LICENSE.md)), the `argdef` crates and `rust-spacing` are MIT OR Apache-2.0.
