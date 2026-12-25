#!/usr/bin/env bash
# Packages the PGO build in target/pgo/dist into jacket-$NAME (archive: .zip on Windows, .tar.gz elsewhere),
# builds the native libraries, jaifmt and jaibindgen into it, and exports ARCHIVE and PACKAGE_DIR through GITHUB_ENV.
# Needs NAME (the matrix leg, e.g. linux-x64) and PLAYGROUND_DIR (the staged playground bundle); run from the checkout.
set -eo pipefail
exe=""
if [ "$RUNNER_OS" = "Windows" ]; then exe=".exe"; fi
# Code generation is a library beside jaic, opened on the first build that writes native code
# (crates/jaic-backend/src/lib.rs).
case "$RUNNER_OS" in
  macOS) backend="libjaic_backend.dylib" ;;
  Windows) backend="jaic_backend.dll" ;;
  *) backend="libjaic_backend.so" ;;
esac
dir="jacket-$NAME"
mkdir -p "$dir"
out="target/pgo/dist"
# Symbol tables are about a tenth of the macOS binary (docs/maintainers/tools/releases.md,
# "Binary size"). Stripped after PGO and BOLT, which need them. macOS: local symbols
# only, then the ad-hoc signature arm64 requires is made again. Windows: the
# symbols are in the .pdb, which the archive does not ship.
case "$RUNNER_OS" in
  macOS) for t in jaic jailsp jailint jacket "$backend"; do strip -x "$out/$t"; codesign --force -s - "$out/$t"; done ;;
  Linux) for t in jaic jailsp jailint jacket "$backend"; do strip --strip-unneeded "$out/$t"; done ;;
esac
ls -l "$out"
test -f "$out/$backend" || { echo "the build has no $backend" >&2; exit 1; }
cp "$out/jaic$exe" "$out/jailsp$exe" "$out/jailint$exe" "$out/jacket$exe" "$out/$backend" "$dir/"
# Bootstrap definitions are packaged with the standard library.
cp -R stdlib "$dir/stdlib"
# The declarations its modules import of the libraries jacket builds, for every platform.
mkdir "$dir/bindings"
cp -R bindings/any "$dir/bindings/any"
cp README.md CHANGELOG.md "$dir/"
# The license, its runtime exception and the credits for third-party material (docs/third-party.md).
cp LICENSE LICENSE-EXCEPTION "$dir/"
python3 tools/ci/third_party_page.py --output "$dir/THIRD_PARTY.md"
# The Rust crates linked into the tools, with their license texts (tools/ci/rust_notices.py).
python3 tools/ci/rust_notices.py --output "$dir/THIRD_PARTY_RUST.txt"
# LLVM and zstd, which libjaic_backend links and native-libs holds.
python3 tools/ci/toolchain_notices.py --out "$dir/licenses"
# The browser compiler `jacket doc` puts in every site (built once by playground-asset.yml); `jacket doc`
# finds it in `playground/` beside the executable, as `jaic` finds `stdlib/`.
test -f "$PLAYGROUND_DIR/jai_wasm.wasm" || { echo "PLAYGROUND_DIR must hold the playground bundle" >&2; exit 1; }
cp -R "$PLAYGROUND_DIR" "$dir/playground"
test -f "$dir/playground/THIRD_PARTY_RUST.txt" || { echo "PLAYGROUND_DIR lacks the browser compiler's THIRD_PARTY_RUST.txt" >&2; exit 1; }
# The debugger visualizers; `jacket debugger` prints how to load them (docs/targets/debugger-visualizers.md).
cp -R editors/debugger "$dir/debugger"
rm -rf "$dir/debugger/__pycache__"
# The native libraries the packaged stdlib binds, as tools/bindings/sources.json declares them
# (tools/native_libs/build_native_libs.py), in the archive's native-libs/<platform>, where jaic looks:
# the Windows crash runtime built into stdlib/ (the DLL is what `jaic -interp` and a metaprogram
# load, the static archive what built programs link), wgpu-native (pinned and checksum-verified),
# the C libraries built from pinned sources (static and shared, each with its licence under
# licenses/), and what Bindings_Generator's generate_bindings needs at run time (docs/maintainers/tools/releases.md,
# "Bindings_Generator"). It ends by checking that every library the packaged stdlib binds is in the
# archive, built into jaic, or the system's on purpose. macOS: the libraries are built for the
# oldest macOS the jaic binary runs on, not the runner's, and so is everything built below.
if [ "$RUNNER_OS" = "macOS" ]; then
  MACOSX_DEPLOYMENT_TARGET=11.0
  if [ "$NAME" = macos-x64 ]; then MACOSX_DEPLOYMENT_TARGET=10.12; fi
  export MACOSX_DEPLOYMENT_TARGET
fi
python3 tools/native_libs/package_native_libs.py --platform "$NAME" --package "$dir" \
  --llvm-prefix "${LLVM_PREFIX:-$RUNNER_TEMP/llvm}"
ls -l "$dir/native-libs/$NAME"
# jaibindgen, the generator jacket runs for any other version or target, beside jacket. It is a Jai
# program like jaifmt, and uses the libclang of the machine it runs on. It is built against an
# SDK with clang-c headers and libclang: the compiler's own, but on macOS x64, whose static LLVM
# has neither, the one install_ci_llvm_macos.sh names.
sdk="${DEVELOPER_TOOLS_LLVM_PREFIX:-${LLVM_PREFIX:-$RUNNER_TEMP/llvm}}"
# Runs a command with that SDK as its LLVM. jacket reads LLVM_SYS_<major>_PREFIX before LLVM_PREFIX, and on macOS
# x64 that names the static LLVM, which has no libclang.
with_sdk=(env)
for variable in $(compgen -e LLVM_SYS_); do with_sdk+=(-u "$variable"); done
with_sdk+=("LLVM_PREFIX=$sdk")
# FreeType and HarfBuzz for WebAssembly, in native-libs/wasm-wasm32 and wasm-wasm64 with their licences, so that a
# wasm program that imports them links with no C compiler. The SDK's clang builds them.
for width in 32 64; do
  "${with_sdk[@]}" python3 tools/native_libs/build_native_libs.py --platform "wasm-wasm$width" \
    --out "$dir/native-libs/wasm-wasm$width"
done
"${with_sdk[@]}" \
  python3 tools/bindings/build_generator.py --jaic "$dir/jaic$exe" --out "$dir" --release
# The libraries jacket builds, at each recipe's default version, in bindings/<os>-<cpu> beside
# stdlib/, where jaic looks: a program that imports one needs no generator, libclang, C compiler or
# download. The PGO training filled them already (tools/dev/build_pgo.py); a build without a
# training did not, so there the packaged generator writes them.
if [ -d "$out/bindings" ]; then
  cp -R "$out/bindings/." "$dir/bindings/"
else
  "${with_sdk[@]}" JACKET_BINDGEN="$PWD/$dir/jaibindgen$exe" \
    python3 tools/ci/recipe_licences.py --fill "$dir/bindings" --jacket "$dir/jacket$exe"
fi
ls "$dir/bindings"/*/Extensions/Bindings
# Metal's declarations are the same for every system that has it; the tar archive holds them once.
python3 tools/ci/link_identical.py "$dir/bindings"
# jaifmt is a Jai program: built by the packaged jaic against the packaged stdlib, -O2
# with the default checks (not jaifmt/build.jai's unchecked build), no debug files.
# On Windows the C runtime goes inside it, as in the Rust tools.
# shellcheck disable=SC2046
"$dir/jaic$exe" jaifmt/main.jai -O2 -no_debug_info $(python3 tools/toolkit/static_runtime.py) -exe "$dir/jaifmt"
ls "$dir"
if [ "$RUNNER_OS" = "Windows" ]; then
  7z a -tzip "$dir.zip" "$dir" > /dev/null
  echo "ARCHIVE=$dir.zip" >> "$GITHUB_ENV"
else
  tar -czf "$dir.tar.gz" "$dir"
  echo "ARCHIVE=$dir.tar.gz" >> "$GITHUB_ENV"
fi
echo "PACKAGE_DIR=$dir" >> "$GITHUB_ENV"
