#!/usr/bin/env bash
# Every stdlib module's tests (`[test] paths` in jacket.toml finds them), once per platform: native, interpreted, native -O2
# unless JACKET_TEST_O2=false (CI's fast tier: -O2 builds every program again and takes as long as the other modes
# together), and with WASM=true, wasm interpreted and built. JACKET_TEST_PARTITION, when it is `hash:K/N` or `time:K/N` (jacket test
# --partition), runs only that share of the tests, so the platform's legs can split them; `all` or unset runs them all.
# Tests that open a window or use the clipboard (`needs(.DISPLAY)`) run: the platform has a display, which on Linux
# is a virtual one (xvfb-run). The data files some tests read (ZIP, archive, MPEG and Meow fixtures) are written first.
# JACKET_TEST_CHANGED, a JSON list of changed files (ci_changes.py sets it only for a change that cannot
# reach beyond the stdlib's own modules), narrows every run to the tests those files can affect, before the
# partition: tools/ci/select_tests.py asks jacket which. If it cannot, every test runs.
# JACKET_TEST_PARTITION may also be `time:K/N`: parts of about equal time by the seconds in tools/ci/test-times.json (CI restores it from its cache).
# JACKET_TEST_TIMES_DIR, when set, receives each mode's JUnit file, which tools/ci/test_times.py turns into that table.
# With JAIC_TEST_FONT_PATH set (CI sets the pinned DejaVu Sans), the tests that draw text (`needs(.TEST_FONT)`) run too.
# JACKET_TEST_PLATFORM_ONLY=true limits every run to the modules written for the host's OS (tools/ci/platform_modules.py).
# Every run happens; the exit status is non-zero if any failed.
set -eo pipefail
ulimit -c 0
jacket=target/release/jacket
status=0
display=(env)
if [[ "$(uname -s)" == Linux ]] && command -v xvfb-run > /dev/null; then
  display=(xvfb-run -a -s "-screen 0 1280x1024x24 -noreset")
fi
# Example: with_display "$jacket" test -q
with_display() {
  "${display[@]}" "$@"
}
python3 -B tools/portable/build_portable.py data
[[ -n "${JACKET_TEST_TIMES_DIR:-}" ]] && mkdir -p "$JACKET_TEST_TIMES_DIR"
partition=()
case "${JACKET_TEST_PARTITION:-all}" in
  all) ;;
  time:*) partition=(--partition "$JACKET_TEST_PARTITION" --partition-times tools/ci/test-times.json) ;;
  *) partition=(--partition "$JACKET_TEST_PARTITION") ;;
esac
# shellcheck source=test_needs.sh
source "$(dirname "${BASH_SOURCE[0]}")/test_needs.sh"
needs="$(ci_test_needs)"
roots=()
if [[ "${JACKET_TEST_PLATFORM_ONLY:-}" == true ]]; then
  while IFS= read -r module; do roots+=(--path "$module"); done < <(python3 -B tools/ci/platform_modules.py)
fi
run() {
  local mode="$1"
  shift
  local only=()
  if [[ -n "${JACKET_TEST_CHANGED:-}" ]]; then
    local names selection
    names="$(mktemp "${TMPDIR:-/tmp}/stdlib-test-names.XXXXXX")"
    selection=0
    python3 -B tools/ci/select_tests.py --jacket "$jacket" --out "$names" -- "$@" || selection=$?
    if [[ $selection == 0 ]]; then
      if [[ ! -s "$names" ]]; then
        rm -f "$names"
        echo "stdlib_jacket_test: no stdlib test is affected in $mode"
        return 0
      fi
      while IFS= read -r name; do only+=("$name"); done < "$names"
      only+=(--exact)
    fi
    rm -f "$names"
  fi
  local record=()
  [[ -n "${JACKET_TEST_TIMES_DIR:-}" ]] && record=(--junit "$JACKET_TEST_TIMES_DIR/$mode.xml")
  with_display "$jacket" test -q --needs "$needs" "${roots[@]}" "${partition[@]}" "${record[@]}" "${only[@]}" "$@" || status=1
}
run native
run interp --interp
if [[ "${JACKET_TEST_O2:-true}" == true ]]; then
  run o2 -- -O2
fi
if [[ "${WASM:-}" == true ]]; then
  run wasm-interp --interp -os wasm
  run wasm-native -os wasm --runner "node --no-warnings tools/wasi_run.ts"
fi
exit $status
