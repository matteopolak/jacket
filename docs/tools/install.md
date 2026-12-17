# Installing Jacket

Every release contains `jaic`, `jacket`, `jailsp`, `jailint` and `jaifmt` with the standard library, for macOS (arm64, Intel), Linux (x86-64, arm64) and Windows (x86-64, arm64). Each channel below installs those same archives and checks their SHA-256 sums.

## Choose a channel

| Channel | Platforms | Command |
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

The VS Code extension and the Neovim plugin download the toolchain themselves when they find none.

## The install script

`install.sh` finds the newest release, checks `SHA256SUMS`, unpacks it to `~/.local/share/jai/<version>` and links the tools into `~/.local/bin`. It removes older versions it installed, and it never overwrites a file in `~/.local/bin` that is not a symlink. Make sure `~/.local/bin` is on your `PATH`.

Three environment variables change where it installs: `JAI_VERSION` picks a release, `JAI_INSTALL_DIR` the folder for versions and `JAI_BIN_DIR` the folder for the links.

## The PowerShell script

`install.ps1` works in Windows PowerShell 5.1 and in PowerShell 7. It installs under `%LOCALAPPDATA%\Programs\jai\<version>`, points a `current` junction at it and adds that to your user `PATH`. It needs no administrator rights.

## Nix

```sh
nix run github:matteopolak/jacket -- hello.jai -interp   # run without installing
nix develop                                              # a shell to build Jacket itself
```

The Nix package has the same layout as the archives, but without the bundled native libraries: those are built from pinned sources that need network access. Libraries a program links come from the Nix store or the system. Programs built with the Nix `jaic` use the store's glibc, so they are not portable to non-Nix systems.

## Updating

`jacket upgrade` replaces an install made from the archives with the newest release. Installs from Homebrew, Scoop, Nix and the editor extensions are updated by their own tools, and `jacket upgrade` names the command. See [upgrading](jacket.md#upgrading) and the [update notice](update-notice.md).

## Building from source

`cargo build -p jaic-cli -p jai-language-server -p jailint --release --locked` builds the compiler and tools with LLVM 23. The [development guide](../maintainers/tools/development.md) lists the rest.

## What you need besides Jacket

Native builds need a linker and the system libraries, which most development machines already have. [Prerequisites](prerequisites.md) lists what each command needs and the message it prints when something is missing.
