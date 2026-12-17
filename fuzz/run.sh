#!/usr/bin/env bash
# Fuzz one target for a fixed time with the settings CI uses (see docs/maintainers/tools/testing.md).
#
#   fuzz/run.sh <target> [seconds=600] [workers=1] [extra libFuzzer flags...]
#   FUZZ_SANITIZER=address fuzz/run.sh <target> ...   # the same under AddressSanitizer
#
# Crashes, timeouts and OOMs are collected in fuzz/artifacts/<target>/ without stopping the run
# (fork mode); the exit status is 1 when any were found.
set -euo pipefail
cd "$(dirname "$0")"
target=$1
seconds=${2:-600}
workers=${3:-1}
shift $(($# < 3 ? $# : 3))

# The per-target input size and timeout come from the manifest, fuzz/targets.json.
settings=$(python3 seed_corpus.py --settings "$target") || exit 2
read -r max_len timeout <<EOF
$settings
EOF

mkdir -p "corpus/$target" "artifacts/$target"
if [ -z "$(ls -A "corpus/$target")" ]; then
  python3 seed_corpus.py "$target"
fi

# cargo-fuzz builds for the triple it was itself built for unless told otherwise, and a prebuilt
# (musl) cargo-fuzz then asks for a standard library the toolchain does not have: build for the host.
host=$(rustc -vV | sed -n 's/^host: //p')

# Slow targets run a bounded sample of the corpus: fork mode replays all of it before it starts
# the clock (fuzz/seed_corpus.py trim_corpus).
python3 seed_corpus.py --trim "$target"

# A unit is slow only when it reaches the target's timeout (libFuzzer's default, 10 s, is below
# the LSP targets' 20 s, and run.sh fails on any file in artifacts/).
# Each fork-mode worker and the parent get an equal share of the machine's memory, up to 4 GiB.
# A fixed 4 GiB per worker lets `workers` of them together outgrow a 16 GiB runner, and the kernel
# then kills one with SIGKILL, which libFuzzer reports as an unexplained "deadly signal".
if [ -r /proc/meminfo ]; then
  total_mb=$(awk '/^MemTotal:/ {print int($2 / 1024)}' /proc/meminfo)
else
  total_mb=$(($(sysctl -n hw.memsize) / 1048576))
fi
rss_limit=$((total_mb * 3 / 4 / (workers + 1)))
[ "$rss_limit" -gt 4096 ] && rss_limit=4096

# No sanitizer by default: the compiler is safe Rust except the interpreter's program memory and
# the native-call glue, which the weekly AddressSanitizer run (FUZZ_SANITIZER=address) covers.
# A program's wild pointer faults on purpose and jaic's own handler reports it, so neither ASan nor
# libFuzzer may take SIGSEGV. Debug assertions turn arithmetic overflow into panics.
sanitizer=${FUZZ_SANITIZER:-none}
handle_segv=()
if [ "$sanitizer" = address ]; then
  export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0:handle_segv=0:abort_on_error=1}
  handle_segv=(-handle_segv=0)
fi
cargo fuzz run --sanitizer "$sanitizer" --debug-assertions --target "$host" "$target" "corpus/$target" -- \
  "${handle_segv[@]}" \
  -dict=jai.dict \
  -artifact_prefix="artifacts/$target/" \
  -max_total_time="$seconds" \
  -timeout="$timeout" \
  -report_slow_units="$timeout" \
  -rss_limit_mb="$rss_limit" \
  -max_len="$max_len" \
  -fork="$workers" -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1 \
  -print_final_stats=1 \
  "$@"

if [ -n "$(ls -A "artifacts/$target")" ]; then
  echo "findings in fuzz/artifacts/$target:" >&2
  ls -l "artifacts/$target" >&2
  exit 1
fi
