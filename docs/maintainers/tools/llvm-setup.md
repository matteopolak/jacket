# LLVM setup

Building `jaic-cli` needs an LLVM 23.1 install on the machine, and `jaic` links with the host's Clang. `jaic -check` and `-interp` don't use LLVM at run time. `jai-wasm` doesn't depend on it. `crates/jaic-llvm` reaches LLVM through Inkwell ([dependency policy](development.md#dependency-policy)).

```sh
brew install llvm@23 lld   # lld: wasm-ld, only for `jaic -os wasm`
export LLVM_PREFIX="$(brew --prefix llvm@23)"
export LLVM_SYS_231_PREFIX="$LLVM_PREFIX"   # the name follows the LLVM version
export PATH="$LLVM_PREFIX/bin:$PATH"
cargo build -p jaic-cli --locked
```

Any LLVM 23.1 install with `llvm-config` and shared `libLLVM` works. The official macOS tarballs ship only static LTO-bitcode libraries. Only the release workflow's lld-based link can use them ([releases](../../maintainers/tools/releases.md)).

## How LLVM is found and installed

`llvm-sys` finds LLVM through `LLVM_SYS_<major><minor>_PREFIX`. CI sets it per platform through `.github/actions/setup-llvm` (`setup-windows` on Windows). That action also exports `LLVM_VERSION`, `LLVM_MAJOR`, `LLVM_SYS_PREFIX_VAR` and `LLVM_PREFIX`. The version is `llvm` in `.github/pins.json` and nowhere else. `tools/ci/pins.py check` fails when the full version is spelled out in `.github/`, `tools/` or `docs/`.

### Where jaic finds LLVM

`jaic` uses some programs at run time: the sanitizer link driver, `wasm-ld`, `llvm-dwarfdump` and `llvm-symbolizer`. It finds them with one search order, in `jacket_config::llvm` (Rust) and `tools/toolkit/llvm.py` (Python):

1. the `llvm-sys` variable, then `LLVM_PREFIX`;
2. the prefix the build saw (`crates/jaic-native/build.rs`; Rust only);
3. `llvm-config --prefix` (`llvm-config-<major>` first);
4. Homebrew's `llvm@<major>` and Debian's `/usr/lib/llvm-<major>`;
5. `<tool>-<major>` or `<tool>` on `PATH`.

A variable of step 1 that is set to a folder with no `bin/` is an error in `jaic` before any tool is looked up (`jacket_config::llvm::check_configured`). A wrong prefix never leaves the search to find another LLVM.

A Python script that needs one tool calls `toolkit.llvm.require(name)`. It exits naming the tool and `LLVM_PREFIX` when none of these places has the tool. Scripts do not fall back to a look-alike such as `ar` for `llvm-ar`.

The Rust side takes the version from `crates/jacket-config/src/llvm/version.rs`. A test fails when it disagrees with the pin.

### CI installs

- **macOS arm64:** Homebrew, through `tools/ci/install_ci_llvm_macos.sh`.
- **macOS Intel:** Homebrew has no bottles, so the same script installs conda-forge's LLVM with a pinned micromamba and puts only LLVM's tools on `PATH`.
- **Linux (Ubuntu 24.04):** `tools/ci/install_ci_llvm_linux.sh` adds the signed apt.llvm.org archive after checking its key fingerprint. It is for fresh CI runners only and needs `sudo`.
- **Windows MSVC:** llvm-sys can't link the official archives as shipped. `llvm-config --system-libs` prints absolute build-machine paths, and some `.lib` files are missing. `tools/ci/windows-llvm/prepare.sh <llvm dir>` adds the missing libraries, builds zlib and zstd, and compiles an `llvm-config-<major>.exe` shim that rewrites the paths.
  - Locally, run the script from Git Bash, set the `llvm-sys` variable with forward slashes and build with `+crt-static` ([Windows](../../targets/windows.md#flags-environment-and-toolchains)).
  - If the flag comes from `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS`, also pass `--target x86_64-pc-windows-msvc`. Otherwise the CRT isn't linked statically.

`jaic -os wasm` also needs LLD's `wasm-ld` (`lld`, `lld-<major>`; [wasm target](../../targets/wasm-target.md)). On Homebrew, `lld@<major>` is a keg of its own; the lookups search it without any variable.

### Backends

`jaic` registers only the backends its targets use (`target_machine` in `crates/jaic-llvm/src/machine.rs`). Registering all of LLVM's would make the binary huge. The asm parser stays registered because the backend assembles inline asm.

| Backend | Registered by | Needs |
| --- | --- | --- |
| x86, AArch64, WebAssembly, ARM | inkwell's `target-*` features in the root `Cargo.toml` | nothing: every LLVM release has them |
| SystemZ, PowerPC, AVR | `initialize_optional_backends` | an LLVM built with the backend |

`crates/jaic-llvm/build.rs` runs the linked LLVM's `llvm-config --targets-built` and sets `llvm_backend = "systemz"`, `"powerpc"` or `"avr"` for each one present.

The official Windows releases have none of the three, so a Windows `jaic` can't build for s390x, PowerPC64 or AVR. Asking for one fails with "the LLVM this jaic was built with has no backend for '<target>'". `-interp -target <triple>` still works, since it needs no backend.

The release workflow strips packaged binaries, so their backtraces have no function names; build from source for symbolised ones.

## Changing it

- **New target architecture:** add an `Arch` variant in `crates/jaic/src/abi.rs`. Then choose by whether every LLVM release has the backend. If it does, add the `target-<name>` inkwell feature and `Target::initialize_<name>` in `target_machine`. If not, add an `OPTIONAL` entry in `crates/jaic-llvm/build.rs` and a `register_backend!` call in `initialize_optional_backends`. Expect the binary to grow.
- **New LLVM version:** change `llvm` in `.github/pins.json`. For a patch release that's the only edit. A new major or minor also changes the inkwell feature (`llvm23-1`; then `cargo update -p inkwell` and `check_dependency_age.py`), `crates/jacket-config/src/llvm/version.rs`, the apt key fingerprint in `install_ci_llvm_linux.sh`, the Homebrew formula in `release.yml`, `llvmPackages_NN` in `flake.nix` and `nix/jaic.nix`, and the Windows shim in `prepare.sh`. Recheck the workarounds in [LLVM backend](../native/llvm-backend.md). Search for `LLVM_SYS_`, `llvm@` and `llvm-[0-9]+` to find the rest.
