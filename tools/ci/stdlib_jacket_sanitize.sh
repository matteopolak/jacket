#!/usr/bin/env bash
# Every stdlib module's tests (`[test] paths` in jacket.toml finds them), built with AddressSanitizer and UBSan.
#
#   tools/ci/stdlib_jacket_sanitize.sh O0 K/N     every module's tests, the K-th of N shares
#   tools/ci/stdlib_jacket_sanitize.sh O2 K/N     only the modules in tests/compiler/optimized-modules.txt
#
# -O0 keeps every value in memory, so the sanitizers see each access; -O2 is where LLVM acts on
# undefined behaviour. Tests that open a window or use the clipboard run: Linux gets a virtual
# display (xvfb-run); with JAIC_TEST_FONT_PATH set, the tests that draw text run too. The data files some
# tests read are written first. The exit status is non-zero if any test failed.
set -e
ulimit -c 0
# The sweep's options (SANITIZER_ENV in tools/differential/jaic_sweep.py): leaks are not reported,
# every other report stops the program.
# allocator_may_return_null: a request malloc cannot meet returns null, as without ASan.
export ASAN_OPTIONS=allocator_may_return_null=1:detect_leaks=0:halt_on_error=1:abort_on_error=0:detect_stack_use_after_return=1:strict_string_checks=1:check_initialization_order=1
export UBSAN_OPTIONS=print_stacktrace=1:halt_on_error=1
# shellcheck source=test_needs.sh
source "$(dirname "${BASH_SOURCE[0]}")/test_needs.sh"
level=${1:?usage: stdlib_jacket_sanitize.sh O0|O2 [K/N]}
share=${2:-1/1}
jacket=${JACKET:-target/debug/jacket}
display=(env)
if [[ "$(uname -s)" == Linux ]] && command -v xvfb-run > /dev/null; then
  display=(xvfb-run -a -s "-screen 0 1280x1024x24 -noreset")
fi
paths=()
if [[ "$(uname -s)" == Darwin ]]; then
  # CoreGraphics' PDF font lexer over-reads in an ASan-intercepted libc call.
  # Suppress that external stack frame only; instrumented Jai accesses still fail.
  suppressions="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/asan-macos.supp"
  export ASAN_OPTIONS="$ASAN_OPTIONS:suppressions=$suppressions"
  # Homebrew SDL2 is SDL2-compat: under ASan its pre-main SDL3 loader can fail,
  # opening a blocking NSAlert in dllinit -> error_dialog -> runModal. A C-only
  # SDL-linked program reproduces it. Even an early return in a Jai test is too late.
  # GL's nsgl test links it too, and with it every GL test built into the same program.
  # Keep these covered by normal runs, and SDL and Gamepad by Linux ASan.
  paths+=(-E 'not module(SDL) and not module(Gamepad) and not file(**/GL/tests/nsgl.jai)')
fi
if [[ "$level" == O2 ]]; then
  while read -r module; do
    [[ -z "$module" || "$module" == \#* ]] && continue
    paths+=(--path "stdlib/$module")
  done < tests/compiler/optimized-modules.txt
fi
python3 -B tools/portable/build_portable.py data
"${display[@]}" "$jacket" test -q --needs "$(ci_test_needs)" --partition "time:$share" --partition-times tools/ci/test-times.json -j 4 "${paths[@]}" -- "-$level" -sanitize address,undefined
