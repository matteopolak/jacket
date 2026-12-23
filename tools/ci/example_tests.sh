#!/usr/bin/env bash
# The example projects' own tests, built and interpreted: examples/ (`[test] paths` in
# examples/jacket.toml) and the README's project, docs/examples/readme/hello. The book's projects
# under docs/examples/ run through their `console` blocks in `jacket doc --check`.
# The engine's rendering tests need wgpu-native in target/native-libs/<platform>: CI's native-libs-cache action
# fetches it; elsewhere run tools/bindings/fetch_wgpu_native.py first.
# With JAIC_TEST_FONT_PATH set (CI sets the pinned DejaVu Sans), the tests that draw text (`needs(.TEST_FONT)`) run too.
# With JACKET_GPU set (CI sets it where the runner has a WebGPU adapter: Mesa's lavapipe on Linux, WARP on Windows),
# the tests that render (`needs(.GPU)`) run too and fail when there is no adapter; otherwise they are skipped.
# The runner's devices come from JACKET_NEEDS (CI sets `gpu` where it has a WebGPU adapter: Mesa's lavapipe on Linux,
# WARP on Windows): the tests that render (`needs(.GPU)`) run and fail when there is none; otherwise they are skipped.
# JACKET names the jacket to run (default target/release/jacket). Every run happens; the exit status
# is non-zero if any failed.
# MODES limits the runs to `native`, `interp` or both (default), so a CI job can take half of them.
# Example: JACKET=target/debug/jacket bash tools/ci/example_tests.sh
set -o pipefail
ulimit -c 0
program="${JACKET:-target/release/jacket}"
jacket="$(cd "$(dirname "$program")" && pwd)/$(basename "$program")"
status=0
modes="${MODES:-native interp}"
# shellcheck source=test_needs.sh
source "$(dirname "${BASH_SOURCE[0]}")/test_needs.sh"
needs=(--needs "$(ci_test_needs)")
[[ -n "${JACKET_GPU:-}" ]] && needs+=(--needs gpu)
for dir in examples docs/examples/readme/hello; do
  [[ " $modes " == *" native "* ]] && { (cd "$dir" && "$jacket" test -q "${needs[@]}") || status=1; }
  [[ " $modes " == *" interp "* ]] && { (cd "$dir" && "$jacket" test -q --interp "${needs[@]}") || status=1; }
done
exit $status
