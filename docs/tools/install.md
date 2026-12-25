# Installing Jacket

A release is `jaic`, `jacket`, `jailsp`, `jailint` and `jaifmt` with the standard library, built for macOS (arm64 and Intel), Linux (x86-64 with glibc 2.39 or newer, arm64 with glibc 2.35 or newer; no musl, so not Alpine) and Windows (x86-64 and arm64). Every way of installing below except Nix, which builds from source, installs those same archives, so pick whichever suits how you manage your machine.

| Channel | Platforms | How |
| --- | --- | --- |
| Homebrew | macOS, Linux | `brew install matteopolak/tap/jacket` |
| Install script | macOS, Linux | `curl -fsSL https://jacket.matteopolak.com/install.sh \| sh` |
| PowerShell script | Windows x64, arm64 | `irm https://jacket.matteopolak.com/install.ps1 \| iex` |
| Scoop | Windows x64, arm64 | `scoop bucket add jacket https://github.com/matteopolak/scoop-bucket`, then `scoop install jacket/jacket` |
| VS Code or Open VSX | any | the `matteopolak.jacket` extension ([VS Code](../editors/vscode-extension.md)) |
| Neovim | any | the `matteopolak/jacket.nvim` plugin ([Neovim](../editors/neovim-plugin.md)) |
| Nix | Linux, macOS | `nix profile install github:matteopolak/jacket` |
| GitHub Actions | CI runners | `uses: matteopolak/setup-jacket@v1` |
| Archive | all | unpack a release archive and put `jaic` on `PATH` |

The VS Code and Neovim plugins download the toolchain themselves if they don't find one.

## The install script

`install.sh` takes the newest release, checks it against `SHA256SUMS`, unpacks it into `~/.local/share/jai/<version>` and links the tools into `~/.local/bin`, which needs to be on your `PATH`. It removes older versions that it installed, and leaves alone anything in `~/.local/bin` that isn't a symlink. `JAI_VERSION` picks a particular release, `JAI_INSTALL_DIR` moves the version folders and `JAI_BIN_DIR` the links.

On Windows, `install.ps1` runs in Windows PowerShell 5.1 or PowerShell 7 and needs no administrator rights. It installs under `%LOCALAPPDATA%\Programs\jai\<version>`, points a `current` junction at that and puts the junction on your user `PATH`.

## Nix

```sh
nix run github:matteopolak/jacket -- hello.jai -interp   # run without installing
nix develop                                              # a shell to build Jacket itself
```

The Nix package is laid out like the archives but lacks the bundled native libraries, which are built from pinned sources that need the network. It also has no `jaifmt` beside `jacket`, so `jacket fmt` does not work with it; the formatter is the flake's `jaifmt` package (`nix run github:matteopolak/jacket#jaifmt`). Libraries your program links come from the Nix store or the system. A program built by the Nix `jaic` uses the store's glibc, so it won't run on a system without Nix.

On Linux the package holds no libclang: to generate bindings, [install the flake's](recipes.md#libclang). On macOS it uses its own.

## libclang

No install holds libclang. Building a library at a version or for a target the release does not ship built, and calling `generate_bindings`, load the machine's own, LLVM 21 or newer; [library recipes](recipes.md#libclang) has where each system keeps it and how to install it. The Nix package depends on one on macOS only. Everything else runs without it.

## Updating

For an install made from the archives, `jacket upgrade` replaces it with the newest release. Homebrew, Scoop, Nix and the editor plugins update what they installed, and `jacket upgrade` tells you which command to use ([upgrading](jacket.md#upgrading), [update notice](update-notice.md)).

## Building from source

With LLVM 23 installed, `cargo build -p jaic-cli -p jacket -p jai-language-server -p jailint --release --locked` builds the compiler and tools, without the formatter `jaifmt`, which `jaic` builds with `jaic jaifmt/main.jai -O2 -exe jaifmt`. The [development guide](../maintainers/tools/development.md) covers the rest.

Native builds of your own programs also need a linker and the system's libraries, which a development machine usually has. [Prerequisites](prerequisites.md) says what each command needs.
