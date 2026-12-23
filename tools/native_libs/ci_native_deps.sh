#!/usr/bin/env bash
# Native helper libraries the CI jobs build before running Jai programs. Usage:
#   ci_native_deps.sh developer   the Debug, Check, bindings and generator helpers
#   ci_native_deps.sh clipboard   Linux: the stdlib's native libraries plus the clipboard provider
#   ci_native_deps.sh full        everything the stdlib runtime and sanitizer jobs link
#   ci_native_deps.sh wasm        the libraries wasm programs link
# Under GitHub Actions it appends JAIC_NATIVE_LIBS (and JAIC_CLIPBOARD_GUARD) to $GITHUB_ENV.
set -euo pipefail

env_file=${GITHUB_ENV:-/dev/null}
os=${RUNNER_OS:-$(uname -s)}

native_dir() {
  python3 -c 'import sys;sys.path.insert(0,"tools/native_libs");import build_native_libs;print(build_native_libs.output_dir())'
}

# stamped NAME OUTPUT_DIR INPUT_PATH... -- COMMAND...: run COMMAND unless an earlier run (restored from
# the CI cache) already built OUTPUT_DIR from identical inputs. The stamp is a hash of the tracked
# files under the INPUT_PATHs (their blob ids), the OS, the C compiler and LLVM; a changed or missing
# stamp or output rebuilds into an emptied OUTPUT_DIR, so a stale cache can only cost time.
stamped() {
  local name=$1 output=$2 inputs=() stamp fingerprint
  shift 2
  while [[ $1 != -- ]]; do
    inputs+=("$1")
    shift
  done
  shift
  stamp="target/native-stamps/$name"
  fingerprint=$({
    git ls-files -s -- "${inputs[@]}"
    echo "$os $(uname -m) llvm=${LLVM_VERSION:-}"
    cc --version 2> /dev/null | head -n 1
  } | shasum -a 256 | cut -d' ' -f1) || fingerprint=
  if [[ -n "$fingerprint" && -d "$output" && -f "$stamp" && "$(cat "$stamp")" == "$fingerprint" ]]; then
    echo "$name: unchanged inputs, reusing $output"
    return 0
  fi
  rm -rf "$stamp" "$output"
  "$@"
  if [[ -n "$fingerprint" ]]; then
    mkdir -p target/native-stamps
    echo "$fingerprint" > "$stamp"
  fi
}

developer() {
  TMPDIR="${RUNNER_TEMP:-${TMPDIR:-/tmp}}" PYTHONDONTWRITEBYTECODE=1 python3 tools/run_tests.py -p test_conda_sdk_notices.py -v
  python3 tools/developer_checks/build_developer_bindings.py
  python3 tools/developer_checks/build_developer_debug.py
  python3 tools/developer_checks/build_developer_check.py
  python3 tools/developer_checks/build_generator_platform.py --output-dir stdlib/internal/developer-tools
}

# The libraries wasm programs link (FreeType), for both memory widths, with the pinned LLVM.
wasm() {
  python3 tools/native_libs/build_native_libs.py --platform wasm-wasm32 --missing
  python3 tools/native_libs/build_native_libs.py --platform wasm-wasm64 --missing
}

# $1: the JAIC_NATIVE_LIBS value to extend; empty builds the stdlib's native libraries first.
clipboard() {
  local libs=${1:-}
  if [ -z "$libs" ]; then
    python3 tools/native_libs/build_native_libs.py --missing
    libs=$(native_dir)
  fi
  stamped clipboard-provider target/clipboard-native tools/portable tools/native_libs tools/toolkit stdlib/Clipboard stdlib/internal \
    -- python3 tools/portable/build_portable.py clipboard --output target/clipboard-native
  echo "JAIC_NATIVE_LIBS=$libs:$PWD/target/clipboard-native" >> "$env_file"
}

full() {
  stamped window-native target/window-native tools/window_render tools/native_libs tools/toolkit \
    stdlib/Clipboard/tests/native stdlib/GL/tests/native stdlib/Unmapping_Allocator/tests/native stdlib/Thread/tests/sdk-identity.c \
    -- python3 tools/window_render/window_render_native.py
  python3 tools/native_libs/build_native_libs.py --missing
  wasm
  developer
  local audio=(--test-runtime)
  [[ "$os" == Linux ]] && audio+=(--require-device)
  python3 tools/native_libs/audio_build_native.py "${audio[@]}"
  stamped production-bindings target/production-bindings/native tools/native_libs tools/binding_providers tools/toolkit \
    stdlib/Bindings_Generator/tests/driven/sdk stdlib/internal/bindings \
    -- python3 tools/native_libs/build_ci_native_bindings.py --output target/production-bindings/native
  local libs native
  native=$(native_dir)
  libs="$PWD/target/audio-native:$PWD/target/production-bindings/native:$PWD/target/window-native:$native"
  echo "JAIC_NATIVE_LIBS=$libs" >> "$env_file"
  if [[ "$os" == macOS || "$os" == Darwin ]]; then
    clang -Wall -Wextra -Werror stdlib/Clipboard/tests/native/guard.m -framework AppKit -o target/clipboard-guard
    echo "JAIC_CLIPBOARD_GUARD=$PWD/target/clipboard-guard" >> "$env_file"
  fi
  if [[ "$os" == Linux ]]; then
    clipboard "$libs"
  fi
}

case ${1:-} in
  developer) developer ;;
  clipboard) clipboard ;;
  full) full ;;
  wasm) wasm ;;
  *) echo "usage: ci_native_deps.sh developer|clipboard|full|wasm" >&2; exit 2 ;;
esac
