#!/bin/sh
# Source after setting smoke_name. External T is retained; an owned temp T is removed on exit.
#
# Real applications written in Jai under `examples/`, to exercise the compiler, stdlib and extensions together. They are not in CI, except that `jaic -check` runs over their programs (`crates/jaic-cli/tests/examples.rs`).
#
# - `examples/game2d/`: a 2D shooter plus a JSON backend. `shared/` (API types, typed client), `server/` (Http, Postgres, Tls, Json; `--listen`, `--database`, `--threads`, `--pool-size`, `--tls-cert`/`--tls-key`), `loadtest/` (Io fibers; reports throughput and p50/p99/max), `game/` (Simp, window, input, sound, zip asset pack, hot reload, `--smoke` and `--autoplay N`), and `examples/game2d/tools/assetgen/`.
# - `examples/game3d/`: one program (`game/main.jai`): `Soa` entities updated with `Extensions/SIMD`, a job system on `Thread` and `Atomics`, meshoptimizer meshes, WebGPU rendering. See its README.
# - `examples/kvdb/`: a key-value database. `store/` (checksummed append-only log, recovery, compaction; md5, File), `protocol/` (line protocol, server and client on `Io` fibers), `main.jai` (`Extensions/Args` subcommands), and `tests/`, which `jacket test` runs in that folder. See its README.
# - `examples/sitegen/`: a static site generator. `markdown/` (a Markdown subset to HTML), `site/` (template, pages in a `Xar`, assets named by an `md5` digest, small images inlined with `Base64`, one `Flat_Pool` per build), `main.jai` (`Extensions/Args`), a `demo/` site, and `tests/`, which `jacket test` runs in that folder. See its README.
# - `examples/chat/`: a multi-room chat server, terminal client and command bot on `Io` fibers, with TLS, history recovery, a rate limiter, SMTP through `Mail` on an OS worker, and stats over `Shared_Memory_Channel`. `tests/` runs under `jacket test`. See its README.
# - `examples/chip8/`: a CHIP-8 and SUPER-CHIP interpreter. The CPU is a deterministic library (no files, clock or globals) checked by framebuffer hashes from `Extensions/Digest`; the window uses Simp and `Sound_Player`. See its README.
# - `examples/imageview/`: a folder image browser on `Extensions/UI`: thumbnail pages decoded on `Thread_Group` workers into a byte-capped LRU cache, zoom, pan, rotate, animation and export. See its README.
# - `examples/music/`: a music player on `Extensions/UI`: recursive library scan sorted by Vorbis tags, a queue through `Audio_Output`, streaming via `Extensions/Audio`, a waveform computed on a worker and synced `.lrc` lyrics. See its README.
# - `examples/term/`: a VT terminal emulator on `Extensions/Terminal` and `Extensions/UI`: cell grid, attributes, alternate screen, titles and resize. macOS and Linux; Windows only type-checks. See its README.
# - `examples/traceview/`: a viewer for `Extensions/Iprof_Trace` recordings: frame bars, a flame view, per-zone statistics, search and frame comparison. `examples/traceview/tools/record/` writes a sample trace. See its README.
# - `examples/editor/`: a native text editor on `Extensions/UI` and `Extensions/Desktop` with a `jailsp` client. See its README.
# - `examples/seek/`: a small grep. `search/` (file walk with `visit_files`, globs, `Extensions/Regex` or fixed-text matching, one `Thread_Group` job per file with a buffer per worker, output joined in path order), `main.jai` (`Extensions/Args`), and `tests/`, which `jacket test` runs in that folder. See its README.
#
# ## Running
#
# ```sh
# just dogfood                                # server, load test (HTTP and HTTPS), game smoke
# sh examples/game2d/tools/smoke_server.sh    # backend only
# sh examples/game2d/tools/smoke_game.sh      # game only; FRAME=out.png keeps the offscreen frame
# sh examples/game3d/tools/smoke_game.sh      # 3D game
# sh examples/kvdb/tools/smoke.sh             # key-value database: CLI, recovery, server
# (cd examples/kvdb && jacket test)           # its unit tests
# sh examples/sitegen/tools/smoke.sh          # static site generator: builds the demo site and checks it
# (cd examples/sitegen && jacket test)        # its unit tests
# sh examples/seek/tools/smoke.sh             # grep: every flag, -j 1 against -j 8, exit codes
# (cd examples/seek && jacket test)           # its unit tests
# T=$TMPDIR/editor sh examples/editor/tools/smoke.sh   # editor: builds it, runs --smoke
# sh examples/chip8/tools/smoke.sh            # chip8: golden hashes, seeded replay, window loop
# sh examples/imageview/tools/smoke.sh        # imageview: decode, workers, input, export
# T=$TMPDIR/music sh examples/music/tools/smoke.sh   # music: tags, sorting, muted device playback and seek
# T=$TMPDIR/term sh examples/term/tools/smoke.sh     # term: PTY, input, resize, grid, one FreeType frame
# T=$TMPDIR/traceview sh examples/traceview/tools/smoke.sh   # traceview: selection, sorting, search, comparison
# sh examples/chat/tools/smoke.sh             # chat: rooms, DMs, bot, recovery, limiter, load, SMTP, TLS
# (cd examples/chat && jacket test)           # its unit tests
# ```
# The 2D game needs a display and OpenGL, the 3D game a WebGPU-capable GPU (no window; `--fallback-adapter` and `--gpu-backend auto|vulkan|d3d12|metal` pick a software or specific adapter), the server `initdb`/`pg_ctl`/`openssl` (`examples/game2d/tools/local_postgres.sh` starts a throwaway cluster).
#
# ## Adding an application
#
# Add an app as `examples/<name>/` with its own smoke script, then add a line to `just dogfood`. Fix compiler or stdlib problems with a test; record anything larger as an item in the project tracker.
#
# ## Environment variables
#
# - `T`: build directory for the smoke scripts that take one (seek, sitegen, kvdb, editor, music, term). Unset, they use a temporary directory under `${TMPDIR:-/tmp}` and remove it on exit; a given `T` is kept. `tools/dev/smoke-common.sh` does this and builds with `-j 2`.
# - `JACKET_NEEDS`: the devices the run promises, as in `jacket test --needs` (`gpu`, `audio_device`). The imageview, term, traceview, editor, music and game2d smokes fail instead of skipping a check when a promised device is missing. `Extensions/System` has `needs_declared` and `missing_device` for a new smoke. The editor smoke also draws its GPU frame when `gpu` is promised.
# - `JAIC`: compiler to use. `JAIC_NATIVE_LIBS`: native library directory.
# - `DATABASE_URL`: server database; `WITH_GAME=1` also runs the game smoke against it.
# - `SERVER_URL`, `SERVER_ROOTS`: point the game smoke at a running backend (and the certificate to trust).
# - game3d: `FRAME` (PNG to keep), `THREADS` (default 3), `FALLBACK_ADAPTER=1`, `GPU_BACKEND`.
# - game2d: `EXPECT_PIXEL_SCALE` (or `--expect-pixel-scale`) fails the smoke when the desktop scale differs.
#
# ## GPU workflow
#
# `.github/workflows/dogfood-gpu.yml` is dispatch-only. It runs both games on Ubuntu 24.04 and Windows 2025 without a GPU: game3d on lavapipe (Vulkan) and WARP (D3D12) through the fallback adapter, game2d under Xvfb at `Xft.dpi: 192` (expects scale 2) and on the Windows desktop (scale 1) with the pinned Mesa OpenGL DLL. Each job uploads its frame as a PNG; a missing frame fails the job.
#
# ```sh
# gh workflow run dogfood-gpu.yml --ref main
# ```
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
