#!/usr/bin/env bash
# The example projects' own tests, built and interpreted: examples/ (`[test] paths` in
# examples/jacket.toml) and the README's project, docs/examples/readme/hello. The book's projects
# under docs/examples/ run through their `console` blocks in `jacket doc --check`.
# The engine's rendering tests need wgpu-native, so it is fetched first into target/native-libs/<platform>
# (tools/bindings/fetch_wgpu_native.py), where jaic looks for native libraries.
# JACKET names the jacket to run (default target/release/jacket). Every run happens; the exit status
# is non-zero if any failed.
# Example: JACKET=target/debug/jacket bash tools/ci/example_tests.sh
set -o pipefail
ulimit -c 0
program="${JACKET:-target/release/jacket}"
jacket="$(cd "$(dirname "$program")" && pwd)/$(basename "$program")"
PYTHONPATH="${PYTHONPATH:-tools}" python3 tools/bindings/fetch_wgpu_native.py || exit 1
status=0
for dir in examples docs/examples/readme/hello; do
  (cd "$dir" && "$jacket" test -q) || status=1
  (cd "$dir" && "$jacket" test -q --interp) || status=1
done
exit $status
