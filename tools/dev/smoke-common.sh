#!/bin/sh
# Shared setup of the smoke scripts under `examples/<name>/tools/` (seek, sitegen, kvdb, editor, music, term): source it
# after setting `smoke_name`.
#
# - `T`: the build directory. Unset, a temporary directory under `${TMPDIR:-/tmp}` is made and removed on exit; a given
#   `T` is kept. `TMPDIR` is then set to `$T/tmp`, so compiler and app scratch stay together, and `$work` is a scratch
#   directory inside it.
# - `JAIC`: the compiler, default `jaic`.
# - `smoke_build ARGS...` runs the compiler with `-j 2`; `fail MESSAGE` prints it and exits 1.
# - A `server_pid` the script sets is killed on every exit path. Interrupts exit with 130 and termination with 143.
#
# Smoke scripts that do not source this file take `T`, `JAIC` and the variables named in their own headers
# (`JACKET_NEEDS`, `FRAME`, `THREADS`, `SERVER_URL`, `DATABASE_URL`, ...).
#
# `just dogfood` runs the smoke scripts of the examples; `.github/workflows/dogfood-gpu.yml` (dispatch only) runs the
# game2d and game3d smokes without a GPU: game3d through the fallback adapter, game2d under Xvfb on Linux and on the
# Windows desktop with a pinned Mesa OpenGL driver.
jaic=${JAIC:-jaic}
: "${smoke_name:?set smoke_name before sourcing smoke-common.sh}"
smoke_owned=0
if [ -n "${T:-}" ]; then
    mkdir -p "$T"
else
    T=$(mktemp -d "${TMPDIR:-/tmp}/${smoke_name}-smoke.XXXXXX")
    smoke_owned=1
fi
# Resolve before callers change directories. Compiler and app scratch stay together.
T=$(cd "$T" && pwd)
mkdir -p "$T/tmp"
export T TMPDIR="$T/tmp"
# shellcheck disable=SC2034
work=$(mktemp -d "$TMPDIR/${smoke_name}-work.XXXXXX")

smoke_cleanup() {
    # kvdb registers its running server here so every exit path still reaps it.
    if [ -n "${server_pid:-}" ]; then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" 2>/dev/null || true
    fi
    rm -rf "$work"
    if [ "$smoke_owned" = 1 ]; then rm -rf "$T"; fi
}
trap smoke_cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

fail() {
    echo "smoke: FAILED: $*" >&2
    exit 1
}

# Keep local smoke compilation bounded while sharing the compiler selection.
smoke_build() {
    "$jaic" "$@" -j 2
}
