#!/bin/sh
# Non-interactive editor session; jailsp is required when present on PATH.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
smoke_name=editor
# shellcheck source=tools/dev/smoke-common.sh
. "$here/../../../tools/dev/smoke-common.sh"
cd "$here/../../.."
if command -v jailsp >/dev/null 2>&1; then
    JAI_EDITOR_SERVER=$(command -v jailsp)
    export JAI_EDITOR_SERVER EDITOR_REQUIRE_LSP=1
else
    echo 'skip live LSP checks: jailsp not found on PATH'
    export JAI_EDITOR_SERVER=off
fi
# The real debugger run needs `jacket` (beside the compiler, or `JACKET`) and lldb-dap, which `jacket
# debug` says how to install. CI must have both.
jacket=${JACKET:-$(dirname "$(command -v "$jaic")")/jacket}
if [ -x "$jacket" ]; then
    export JAI_EDITOR_DEBUGGER="$jacket" EDITOR_REQUIRE_DEBUGGER=1
elif [ -n "${CI:-}" ]; then
    fail "no jacket at $jacket to run the debugger with"
else
    echo "skip the debugger run: no jacket at $jacket (set JACKET)"
fi
smoke_build examples/editor/main.jai -exe "$T/editor"
"$T/editor" --smoke
