#!/usr/bin/env bash
# Runs the stdlib roots of a roots file (tools/dev/*-roots.txt) with `jacket test` under a runner.
# Run it from `stdlib/`. A line is a root, or a root, a tab and a `jacket test -E` filter that
# leaves out the tests the runner cannot run correctly.
#
#   JACKET=target/debug/jacket tools/ci/cross_roots.sh tools/dev/s390x-roots.txt \
#       "qemu-s390x -L /usr/s390x-linux-gnu" s390x-unknown-linux-gnu
set -euo pipefail
roots="$1" runner="$2" triple="$3"
jacket="${JACKET:-$GITHUB_WORKSPACE/target/debug/jacket}"

while IFS=$'\t' read -r root filter; do
  [ -n "$root" ] || continue
  args=()
  [ -z "${filter:-}" ] || args=(-E "$filter")
  (cd "$root" && "$jacket" test ${args[@]+"${args[@]}"} --runner "$runner" -- -target "$triple") || exit 1
done < <(grep -v '^#' "$roots")
