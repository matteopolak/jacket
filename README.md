<img src="docs/images/banner.svg" alt="Jacket" width="200">

<p>
  <a href="https://github.com/matteopolak/jacket/actions/workflows/ci.yml"><img src="https://github.com/matteopolak/jacket/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/matteopolak/jacket/releases/latest"><img src="https://img.shields.io/github/v/release/matteopolak/jacket" alt="Latest release"></a>
  <a href="https://jacket.zulipchat.com/register/"><img src="https://img.shields.io/badge/chat-on%20Zulip-blue?logo=zulip" alt="Chat on Zulip"></a>
</p>

<p>
  <a href="https://jacket.matteopolak.com"><b>API docs</b></a> ·
  <a href="docs/README.md"><b>Guides and reference</b></a> ·
  <a href="https://jacket.matteopolak.com/playground">Playground</a> ·
  <a href="https://jacket.zulipchat.com/register/"><b>Chat on Zulip</b></a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Jacket is a toolchain for the [Jai](https://en.wikipedia.org/wiki/Jai_(programming_language)) programming language, written from scratch. It has a compiler (`jaic`), a language server (`jailsp`), a formatter (`jaifmt`), a linter (`jailint`), and `jacket`, which runs all of them from one `jacket.toml` and adds tests, benchmarks, API docs and git dependencies. Its standard library is written in Jai and adds [extension modules](docs/extensions/README.md) such as JSON, HTTP, Postgres, Regex, TOML and WebGPU.

> [!WARNING]
> Jacket is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project. It is built solely from public Jai code and public videos and talks about Jai ([sources](docs/sources)). It aims to be as compatible as possible, but it will almost certainly differ from Jai in small and large ways. Please [report a difference](https://github.com/matteopolak/jacket/issues/new/choose) when public code or a talk shows what the behaviour should be, and link to it. Jacket will keep being maintained and improved after Jai is released.

### Documentation

- [API reference](https://jacket.matteopolak.com) for the standard library, with runnable examples
- [Guides](docs/README.md#tools-and-editors): testing, benchmarking, documenting a library, memory safety, other targets, dependencies
- [Command-line reference](docs/reference/tools.md) and [lint rules](docs/reference/lint-rules.md)
- [Features](docs/features.md): what works and what is missing
- [Playground](https://jacket.matteopolak.com/playground), [chat on Zulip](https://jacket.zulipchat.com/register/) and [changelog](CHANGELOG.md)

### Example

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
    defer free(*user, Json_Decoded);

    print("% writes %\n", user.name, user.languages);
    print("%\n", to_json(User.{ name = "Grace" }));
}
```

![Output of jacket run users.jai: Ada writes Jai and C, then the JSON of a Grace user](docs/assets/readme/users.svg)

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

`jacket upgrade` updates an installation, or `scoop update jacket` one from Scoop. Nix, prebuilt archives and CI setup are in [install channels](docs/tools/releases.md#install-channels).

Start a project and run it:

![Output of jacket new hello](docs/assets/readme/new.svg)

Then build and run it from the new folder:

![Output of jacket run: Hello from hello!](docs/assets/readme/run.svg)

Tests are procedures with a `@test` note, in files under `tests/`:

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

`jacket.toml` holds the settings of every tool, so the editor, the build and CI agree:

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

For editors, install the [VS Code extension](https://marketplace.visualstudio.com/items?itemName=matteopolak.jacket) (also on Open VSX) or [jacket.nvim](editors/nvim/README.md) for Neovim 0.11+. Any other editor can run `jailsp` over stdio.

### Tools

| Tool | What it does |
| --- | --- |
| `jaic` | Compiles Jai to native executables and libraries through LLVM, or runs it in its interpreter (`-interp`). |
| `jailsp` | Language server: errors and lints as you type, hover with types and layout, completion with auto-import, go to definition, rename, inlay hints, code actions. |
| `jailint` | Reports mistakes, [memory bugs](docs/book/memory-safety.md) and performance pitfalls; `jacket lint --fix` applies the safe fixes. |
| `jaifmt` | Formats Jai code ([rules](docs/tools/jaifmt-rules.md)). |
| `jacket` | Runs the tools, [tests](docs/book/testing.md), [benchmarks](docs/book/benchmarking.md), [API docs](docs/book/documenting.md), [dependencies](docs/book/dependencies.md) and `migrate` for older Jai code. |

### Platform support

Jacket runs on macOS (arm64, x86-64), Linux (x86-64, arm64) and Windows (x86-64, arm64). Programs build for those, for WebAssembly, for 32-bit and big-endian Linux, and for boards with no operating system down to the 8-bit AVR ([other targets](docs/book/other-targets.md)). Cross targets are experimental.

### Contributing

Bug reports and feature requests are welcome as [issues](https://github.com/matteopolak/jacket/issues/new/choose). Pull requests are not accepted; see [CONTRIBUTING.md](CONTRIBUTING.md). Jacket is built only from public sources: public Jai code, public videos and talks, and public posts.

### License

[AGPL-3.0-or-later](LICENSE), with a [runtime library exception](LICENSE-EXCEPTION): programs you compile with Jacket can use any license. The standard library ([`stdlib/`](stdlib/LICENSE.md)) is also available under MIT OR Apache-2.0. The editor grammars and Neovim plugin ([`editors/`](editors/LICENSE.md)), the `argdef` crates and `rust-spacing` are MIT OR Apache-2.0.
