#!/usr/bin/env bash
# Runs the stdlib roots of a roots file (tools/dev/*-roots.txt) with `jacket test` under a runner.
# Run it from `stdlib/`.
#
#   JACKET=target/debug/jacket tools/ci/cross_roots.sh tools/dev/s390x-roots.txt \
#       "qemu-s390x -L /usr/s390x-linux-gnu" s390x-unknown-linux-gnu
set -euo pipefail
roots="$1" runner="$2" triple="$3"
jacket="${JACKET:-$GITHUB_WORKSPACE/target/debug/jacket}"

# Read first: in a process substitution a roots file that cannot be read would run no test and pass.
roots_list=$(grep -v '^#' "$roots")

failed=()

# Every root runs, so one run names all that fail.
while read -r root; do
  (cd "$root" && "$jacket" test --runner "$runner" -- -target "$triple" < /dev/null) || failed+=("$root")
done <<< "$roots_list"

if [ ${#failed[@]} -gt 0 ]; then
  echo "cross_roots.sh: tests failed for $triple in: ${failed[*]}" >&2
  exit 1
fi
