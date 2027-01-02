# Build from source

These steps build the compiler (`jaic`), the language server (`jailsp`), the linter (`jailint`) and the formatter (`jaifmt`) from a checkout, on Windows, macOS and Linux. To use jacket without changing it, [install a release](tools/install.md) instead.

## 1. Install the prerequisites

Open a new terminal after installing, so the new programs are on `PATH`.

### Windows

Windows 10 or 11, x64 or arm64, in PowerShell:

```powershell
winget install -e --id Git.Git
winget install -e --id Rustlang.Rustup
winget install -e --id Python.Python.3.13
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

On arm64, add `--add Microsoft.VisualStudio.Component.VC.Tools.ARM64` inside the quotes of the last command.

Do not install LLVM. `just setup` downloads the version the compiler needs (0.9 GB, about 4.3 GB unpacked) into `%LOCALAPPDATA%\jacket`, where every checkout shares it. Set `JACKET_CACHE_DIR` to put it on another drive.

### macOS

```sh
xcode-select --install
```

Install [Homebrew](https://brew.sh) and [rustup](https://rustup.rs), then:

```sh
brew install llvm@23 lld python
```

### Ubuntu and Debian

```sh
sudo apt update
sudo apt install git curl python3 build-essential libasound2-dev libpulse-dev libx11-dev wget lsb-release software-properties-common gnupg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

LLVM 23 comes from [apt.llvm.org](https://apt.llvm.org):

```sh
wget https://apt.llvm.org/llvm.sh
sudo bash llvm.sh 23
sudo apt install llvm-23-dev libclang-23-dev libpolly-23-dev libclang-rt-23-dev zlib1g-dev libzstd-dev
```

Python must be 3.11 or newer (`python3 --version`). Ubuntu 22.04 ships 3.10.

### Other Linux distributions

Install Git, Python 3.11 or newer, rustup, a C and C++ compiler, the ALSA, PulseAudio and Xlib development headers, and LLVM 23.1 with its development files, clang, the libclang headers and lld. If `llvm-config` of LLVM 23.1 is not on `PATH`, set `LLVM_SYS_231_PREFIX` to the LLVM folder.

## 2. Install just

[just](https://github.com/casey/just) runs the repository's commands:

```sh
cargo install --locked just
```

## 3. Clone, set up and build

The same on every system:

```sh
git clone https://github.com/matteopolak/jacket.git
cd jacket
just setup
just build
```

`just setup` lists anything still missing, with the command that installs it, and then installs the pinned Rust toolchains, the test runner and, on Windows, LLVM. It changes no system settings, and running it again does nothing.

`just build` writes `jaic`, `jailsp` and `jailint` under `target/`, builds `target/jaifmt`, and builds the C libraries the standard library binds into `target/native-libs/`. The first build downloads their sources. `just build --release true` builds optimized tools.

You set no environment variables. To use another LLVM 23.1, set `LLVM_SYS_231_PREFIX` to its folder.

## 4. Run a program

Save this as `hello.jai` in the checkout:

```jai
#import "Basic";

main :: () {
    print("Hello, world\n");
}
```

Compile and run it with the compiler you built:

```sh
just jaic hello.jai -exe hello
```

Then start the program. In PowerShell:

```powershell
.\hello.exe
```

On macOS and Linux:

```sh
./hello
```

`just run-example` lists the programs under `examples/`, and `just run-example <name>` builds and runs one.

## 5. Run the tests

One crate:

```sh
just test --crate jaic-syntax
```

Everything, which takes much longer:

```sh
just test
```

## Changing the code

- `just fmt` formats Jai and Rust. `just lint` lints both.
- `just cargo <args>` runs cargo with the variables the build needs. A plain `cargo build` works on macOS and Linux when cargo can find LLVM, and fails on Windows.
- [Development](maintainers/tools/development.md) describes the other commands and the git hooks.

## Problems

- **`just setup` or `just build` names something missing:** run the command it prints, open a new terminal and try again.
- **A Windows build says to run `just setup`:** a plain `cargo` command was used. Use `just build` or `just cargo`.
- **Anything else:** [open an issue](https://github.com/matteopolak/jacket/issues/new/choose) with the command and its output.
