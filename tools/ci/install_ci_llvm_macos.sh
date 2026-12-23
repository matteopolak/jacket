#!/usr/bin/env bash
# Installs the LLVM that .github/pins.json pins (and LLD, for wasm-ld and lld-link) on a CI macOS
# runner and exports the llvm-sys prefix variable, LLVM_PREFIX and PATH for later steps.
#
# arm64: Homebrew's llvm@<major>. Some runner images ship a Homebrew whose formula list predates the
# alias, so a failed install retries after `brew update`.
#
# x86-64: Homebrew has no bottles for Intel macOS (it is a tier 3 configuration there), so it
# would build LLVM from source, which takes longer than the job's timeout. conda-forge still
# builds LLVM for osx-64: the pinned micromamba below installs the same release into the
# runner's temp directory.
#
# --static (x86-64 only, for release.yml's macos-x64 archive): the static LLVM libraries,
# conda-forge's static zstd and libc++, and no rpath into the temp directory; and beside them a
# second environment with clang, its headers and libclang, which the bindings generator is built
# against (DEVELOPER_TOOLS_LLVM_PREFIX), and LLD, whose wasm-ld the smoke test links with. Every dylib in the first
# environment's lib is deleted, so that llvm-sys's `-lz -lzstd -lxml2 -lc++` and rustc's `-liconv`
# (searched in the environment's lib first) link the system's libz, libxml2 and libiconv and the
# zstd and libc++ archives: the binary then needs nothing outside /usr/lib and /System. llvm-config itself
# still runs, on the system's libc++ (dyld's fallback for its @rpath/libc++.1.dylib).
# Usage: tools/ci/install_ci_llvm_macos.sh [--lld | --static]
set -euo pipefail
# shellcheck source=tools/ci/llvm_env.sh
source "$(dirname "${BASH_SOURCE[0]}")/llvm_env.sh"
lld=false
static=false
[[ "${1:-}" == "--lld" ]] && lld=true
[[ "${1:-}" == "--static" ]] && static=true

if [[ "$(uname -m)" == x86_64 ]]; then
    # shellcheck disable=SC2153
    llvm_version=$LLVM_VERSION
    micromamba_package=micromamba-2.9.0-0.tar.bz2
    micromamba_sha256=0426ecdc41636d369f57b8fe6acbf4385a69eca45b56d9ee7d3a840a9965d44f
    tools="${RUNNER_TEMP:-/tmp}/micromamba"
    prefix="${RUNNER_TEMP:-/tmp}/llvm-$llvm_version"
    mkdir -p "$tools"
    curl --fail --show-error --silent --location --proto '=https' --tlsv1.2 --retry 5 --retry-all-errors --retry-delay 5 \
        "https://conda.anaconda.org/conda-forge/osx-64/$micromamba_package" -o "$tools/$micromamba_package"
    echo "$micromamba_sha256  $tools/$micromamba_package" | shasum -a 256 -c -
    tar -xjf "$tools/$micromamba_package" -C "$tools" bin/micromamba
    # llvmdev: llvm-config, headers and the shared libLLVM that llvm-sys links; llvm-tools:
    # llvm-dwarfdump and llvm-symbolizer; clang and compiler-rt: the driver and runtimes for
    # `jaic -sanitize`. clangdev supplies the public clang-c headers and matching
    # libclang development/runtime dependencies used by the production generator.
    packages=("llvmdev=$llvm_version" "libllvm$LLVM_MAJOR=$llvm_version" "llvm-tools=$llvm_version"
              "clang=$llvm_version" "clangdev=$llvm_version" "compiler-rt=$llvm_version")
    $lld && packages+=("lld=$llvm_version")
    # zstd-static: libzstd.a, which LLVM's support library needs; libcxx carries libc++.a.
    $static && packages=("llvmdev=$llvm_version" "libllvm$LLVM_MAJOR=$llvm_version" "zstd-static" "libcxx")
    MAMBA_ROOT_PREFIX="$tools/root" "$tools/bin/micromamba" create --yes --quiet \
        --prefix "$prefix" --override-channels --channel conda-forge "${packages[@]}"
    # Keep the owning package cache and its info/licenses: runtime packaging
    # resolves real per-package notices through the installed conda metadata.
    if $static; then
        generator_sdk="$prefix-generator"
        MAMBA_ROOT_PREFIX="$tools/root" "$tools/bin/micromamba" create --yes --quiet \
            --prefix "$generator_sdk" --override-channels --channel conda-forge \
            "clang=$llvm_version" "clangdev=$llvm_version" "llvm-tools=$llvm_version" "lld=$llvm_version"
        ls -l "$generator_sdk/include/clang-c/Index.h" "$generator_sdk/lib/libclang.dylib"
        echo "DEVELOPER_TOOLS_LLVM_PREFIX=$generator_sdk" >> "$GITHUB_ENV"
        # Every dylib, not only those LLVM names: rustc's own `-liconv` (std on Apple) would
        # otherwise find conda's libiconv here before the system's.
        find "$prefix/lib" -maxdepth 1 -name '*.dylib' -delete -print | wc -l | xargs echo "deleted dylibs:"
        ls -l "$prefix/lib/libzstd.a" "$prefix/lib/libc++.a"
        version="$("$prefix/bin/llvm-config" --version)"
        [[ "$version" == "$LLVM_MAJOR".* ]] || { echo "expected LLVM $LLVM_MAJOR, got $version" >&2; exit 1; }
        echo "system libraries: $("$prefix/bin/llvm-config" --link-static --system-libs)"
        { echo "$LLVM_SYS_PREFIX_VAR=$prefix"; echo "LLVM_PREFIX=$prefix"; } >> "$GITHUB_ENV"
        echo "SDKROOT=$(xcrun --show-sdk-path)" >> "$GITHUB_ENV"
        exit 0
    fi
    # conda's libraries are found through @rpath: give every binary cargo links an rpath to
    # them (jaic loads libLLVM at start). rustdoc links doctest binaries with its own flags, so
    # they get the rpath too.
    {
        echo "RUSTFLAGS=-C link-arg=-Wl,-rpath,$prefix/lib"
        echo "RUSTDOCFLAGS=-C link-arg=-Wl,-rpath,$prefix/lib"
    } >> "$GITHUB_ENV"
    # conda's clang has no default SDK; point it at the Command Line Tools' one.
    echo "SDKROOT=$(xcrun --show-sdk-path)" >> "$GITHUB_ENV"
    # The environment's bin also holds conda's own `cc`, `ld`, `ar`, `nm` and other cctools,
    # which must not shadow the system's: jaic links with `cc`, and with conda's linker the
    # dSYM of a split-codegen build held only one of its objects' debug information. Only
    # LLVM's own tools go on PATH.
    path_dir="${RUNNER_TEMP:-/tmp}/llvm-bin"
    mkdir -p "$path_dir"
    for tool in "$prefix"/bin/*; do
        case "$(basename "$tool")" in
            llvm-* | clang | clang-[0-9]* | clang++ | dsymutil | wasm-ld | lld-link | ld.lld | ld64.lld | lld | opt | llc)
                ln -sf "$tool" "$path_dir/" ;;
        esac
    done
else
    formulae=("llvm@$LLVM_MAJOR")
    $lld && formulae+=(lld)
    if ! brew install "${formulae[@]}"; then
        brew update
        brew install "${formulae[@]}"
    fi
    prefix="$(brew --prefix "llvm@$LLVM_MAJOR")"
    path_dir="$prefix/bin"
fi

version="$("$prefix/bin/llvm-config" --version)"
[[ "$version" == "$LLVM_MAJOR".* ]] || { echo "expected LLVM $LLVM_MAJOR, got $version" >&2; exit 1; }
[[ -f "$prefix/include/clang-c/Index.h" ]] || { echo "LLVM SDK lacks clang-c/Index.h: $prefix" >&2; exit 1; }
[[ -f "$prefix/lib/libclang.dylib" ]] || { echo "LLVM SDK lacks libclang.dylib: $prefix" >&2; exit 1; }
{ echo "$LLVM_SYS_PREFIX_VAR=$prefix"; echo "LLVM_PREFIX=$prefix"; } >> "$GITHUB_ENV"
echo "$path_dir" >> "$GITHUB_PATH"
