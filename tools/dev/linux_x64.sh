#!/usr/bin/env bash
# Builds, tests and runs jaic on Linux (x86-64 or arm64) inside an Apple `container` VM, with no
# network. See tools/dev/linux_x64.sh.
#
#   tools/dev/linux_x64.sh build [cargo args...]
#   tools/dev/linux_x64.sh test [cargo test args...]
#   tools/dev/linux_x64.sh run [-m HOST_PATH]... [--] JAIC_ARGS...
#   tools/dev/linux_x64.sh shell
#   tools/dev/linux_x64.sh sysroots          build the cross image (needs the network, once)
#   tools/dev/linux_x64.sh cross-up|cross-down|cross-exec [--] COMMAND...
#
# Environment:
#   LINUX_ARCH             amd64 (default; also x64, x86_64) or arm64 (aarch64): the VM's architecture
#   LINUX_X64_SCRATCH      folder holding target/ and cargo/ for amd64 (default target/linux-x64 in the repo)
#   LINUX_ARM64_SCRATCH    the same for arm64 (default target/linux-arm64 in the repo)
#   LINUX_X64_IMAGE        image (default docker.io/library/rust:1-bookworm)
#   LINUX_MEMORY, LINUX_CPUS  VM size (default 8G and 4; rustc is killed in a smaller VM)
#   CROSS_MEMORY, CROSS_CPUS  size of the cross container (default 4G and 2; never above 4G on a 16 GiB Mac)
#   JAIC_STDLIB_DIR       host folder of a module set used as JAIC_STDLIB (mounted read-only at /modules)
#   LINUX_X64_NETWORK=1    lets `build` and `test` use the network (only to fetch crates the cache lacks)
#   CROSS_IMAGE            the cross image (default jacket-cross:bookworm, built by `sysroots`)
#   CROSS_SCRATCH          folder `cross-up` mounts read-write (default none; $TMPDIR is always mounted)
#   CROSS_MOUNTS           extra host folders `cross-up` mounts read-write, colon separated
#
# `tools/dev/linux_x64.sh` builds, tests and runs `jaic` as a Linux program (x86-64 or arm64) on an Apple Silicon Mac, for checking target-dependent behaviour: `#asm` forms, system calls, Linux stdlib paths, the signal-context code in `interp/guard.rs`.
#
# ```sh
# tools/dev/linux_x64.sh build
# tools/dev/linux_x64.sh test -p jaic --lib guard
# LINUX_ARCH=arm64 tools/dev/linux_x64.sh test -p jaic-cli --test integration wild_pointers::
# tools/dev/linux_x64.sh run -m "$PWD/scratch" -- -check /repo/examples/basics/main.jai
# tools/dev/linux_x64.sh shell
# ```
# ## What the script runs
#
# It wraps Apple's `container` tool with the image `docker.io/library/rust:1-bookworm`.
#
# - `LINUX_ARCH=amd64` (default) is emulated: slow, but exact for the instruction set. `arm64` runs natively.
# - The repo is mounted read-only at `/repo`. Cargo's home, rustup and `target/` live in a scratch folder (`LINUX_X64_SCRATCH`, `LINUX_ARM64_SCRATCH`; default `target/linux-x64` and `target/linux-arm64` in the repo), so no source file is written.
# - Every command runs with `--network none`, and `build`/`test` add `--offline`. The first fill of the cargo cache is the only step that needs the network: `LINUX_X64_NETWORK=1 tools/dev/linux_x64.sh build`.
# - `build` and `test` pass `--no-default-features`: there is no LLVM in the container, so `-exe` is unavailable. `-check`, `-interp` and the language server work.
# - `run` mounts extra host folders read-only with `-m PATH` and runs `/target/debug/jaic`. `JAIC_STDLIB` is `/repo/stdlib`.
# - The VM gets `LINUX_MEMORY` (default `8G`) and `LINUX_CPUS` (default `4`); rustc is killed in a smaller VM.
#
# `JAIC_STDLIB_DIR` mounts a host module folder at `/modules` and uses it as `JAIC_STDLIB`.
#
# ## Environment variables
#
# - Image, scratch folder, VM size, architecture: `LINUX_X64_IMAGE`, `LINUX_X64_SCRATCH`/`LINUX_ARM64_SCRATCH`, `LINUX_MEMORY`/`LINUX_CPUS`, `LINUX_ARCH`.
# - A new subcommand goes in the `case` at the end of the script; keep the mounts, `vm` options and `--network none` shared.
#
# ## Cross targets: i686, s390x, powerpc64 and armv7
#
# `jaic` builds for Linux CPUs a Mac cannot run. The cross image adds the glibc sysroots, cross C drivers and `qemu-user`; programs link and run inside it.
#
# ```sh
# tools/dev/linux_x64.sh sysroots                       # once, with the network: builds jacket-cross:bookworm
# jacket toolchain add i686-unknown-linux-gnu           # the sysroot jaic links against, from the jacket cache
# jaic -target i686-unknown-linux-gnu prog.jai
# JAIC_CROSS_ARCH=i686 tools/dev/qemu_run.sh ./prog arg...
# jacket test --runner "$PWD/tools/dev/qemu_run.sh" -- -target i686-unknown-linux-gnu
# ```
# - `sysroots` is the only step that needs the network. It builds `tools/dev/linux-cross.Dockerfile` (Debian `qemu-user`, `gcc-*-linux-gnu`, `libc6-dev-*-cross`, `clang`, `lld`); everything after it runs with `--network none`.
# - `cross-up` starts one long-lived container, `jacket-cross`, that mounts the repo, `CROSS_SCRATCH` (a scratch volume, when set), `$TMPDIR` and `CROSS_MOUNTS` at the same paths as on the Mac, so the paths in a link command or a test mean the same thing inside. `cross-exec -- COMMAND` runs in it (about 0.4 s each); `cross-down` removes it.
# - `jaic` links these programs on the Mac itself, with `ld.lld` against the sysroot `jacket toolchain add` fetched (toolchain discovery). The container only runs them. powerpc64 is the exception: lld refuses ELFv1, so it links on Linux with the GNU cross driver.
# - The cross container gets `CROSS_MEMORY` (default `4G`) and `CROSS_CPUS` (default `2`). Keep it at 4G or less on a 16 GiB Mac: qemu plus a cargo build in a larger VM sends the host into swap. `cross-down` then `cross-up` applies a change.
# - `qemu_run.sh` caps each program: its address space is limited to `QEMU_MEMORY_KB` (default 4 GiB; i686 also gets `-R 3G`; qemu-arm reserves all 4 GiB of guest space, so its cap is at least 5 GiB) so a runaway test fails with an allocation error, and `timeout` kills qemu after `QEMU_TIMEOUT` seconds (default 300, exit 124). Run `jacket test` with `-j 1` or `-j 2`, and not while cargo builds.
# - `qemu_run.sh` is the runner: `qemu-i386`, `qemu-s390x`, `qemu-ppc64` or `qemu-arm` with the matching glibc sysroot. Without Apple's `container` it fails with an install hint; there is no fallback.
# - The image is arm64, so armv7 runs under qemu too; the amd64 `LINUX_ARCH` is not used here.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
case "${LINUX_ARCH:-amd64}" in
  amd64 | x64 | x86_64 | x86-64)
    arch=amd64
    scratch="${LINUX_X64_SCRATCH:-$repo/target/linux-x64}"
    ;;
  arm64 | aarch64)
    arch=arm64
    scratch="${LINUX_ARM64_SCRATCH:-$repo/target/linux-arm64}"
    ;;
  *)
    echo "LINUX_ARCH must be amd64 or arm64" >&2
    exit 2
    ;;
esac
memory="${LINUX_MEMORY:-8G}"
cpus="${LINUX_CPUS:-4}"
image="${LINUX_X64_IMAGE:-docker.io/library/rust:1-bookworm}"

usage() {
  sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
}

[ $# -ge 1 ] || usage
cmd="$1"
shift

if ! container system status >/dev/null 2>&1; then
  container system start
fi
mkdir -p "$scratch/target" "$scratch/cargo"

mounts=(
  --volume "$repo:/repo:ro"
  --volume "$scratch/target:/target"
  --volume "$scratch/cargo:/cargo"
)
env_args=(
  --env CARGO_HOME=/cargo
  --env RUSTUP_HOME=/cargo/rustup
  --env PATH=/cargo/bin:/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin
  --env CARGO_TARGET_DIR=/target
)
vm=(--arch "$arch" --memory "$memory" --cpus "$cpus")
network=(--network none)
offline=(--offline)
if [ "${LINUX_X64_NETWORK:-0}" = 1 ]; then
  network=()
  offline=()
fi

case "$cmd" in
  build)
    # No LLVM in the container: -exe is unavailable, -check and -interp work.
    exec container run --rm "${vm[@]}" ${network[@]+"${network[@]}"} "${mounts[@]}" "${env_args[@]}" \
      --workdir /repo "$image" \
      cargo build ${offline[@]+"${offline[@]}"} --no-default-features -p jaic-cli "$@"
    ;;
  test)
    exec container run --rm "${vm[@]}" ${network[@]+"${network[@]}"} "${mounts[@]}" "${env_args[@]}" \
      --workdir /repo "$image" \
      cargo test ${offline[@]+"${offline[@]}"} --no-default-features "$@"
    ;;
  run | shell)
    extra=()
    jaic_env=(--env "JAIC_STDLIB=/repo/stdlib")
    if [ -n "${JAIC_STDLIB_DIR:-}" ]; then
      extra+=(--volume "$JAIC_STDLIB_DIR:/modules:ro")
      jaic_env=(--env "JAIC_STDLIB=/modules")
    fi
    while [ $# -gt 0 ]; do
      case "$1" in
        -m | --mount)
          extra+=(--volume "$2:$2:ro")
          shift 2
          ;;
        --)
          shift
          break
          ;;
        *) break ;;
      esac
    done
    if [ "$cmd" = shell ]; then
      exec container run --rm -it "${vm[@]}" --network none "${mounts[@]}" ${extra[@]+"${extra[@]}"} \
        "${env_args[@]}" "${jaic_env[@]}" --workdir /repo "$image" bash
    fi
    exec container run --rm "${vm[@]}" --network none "${mounts[@]}" ${extra[@]+"${extra[@]}"} \
      "${env_args[@]}" "${jaic_env[@]}" --workdir /repo "$image" /target/debug/jaic "$@"
    ;;
  sysroots)
    # The one step that needs the network: the cross compilers, glibc sysroots and qemu-user
    # (tools/dev/linux-cross.Dockerfile). Everything after it runs with --network none.
    exec container build --tag "${CROSS_IMAGE:-jacket-cross:bookworm}" \
      --file "$repo/tools/dev/linux-cross.Dockerfile" "$repo/tools/dev"
    ;;
  cross-up)
    cross_name=jacket-cross
    cross_image="${CROSS_IMAGE:-jacket-cross:bookworm}"
    if ! grep -q "^${cross_image%%:*} " < <(container image list 2>/dev/null); then
      echo "the cross image $cross_image is missing: run \`tools/dev/linux_x64.sh sysroots\` once, with the network" >&2
      exit 1
    fi
    if container exec "$cross_name" true >/dev/null 2>&1; then
      exit 0
    fi
    container delete "$cross_name" >/dev/null 2>&1 || true
    cross_mounts=(--volume "$repo:$repo")
    IFS=: read -r -a folders <<<"${CROSS_SCRATCH:-}:${TMPDIR:-/tmp}:${CROSS_MOUNTS:-}"
    for folder in "${folders[@]}"; do
      if [ -z "$folder" ] || [ ! -d "$folder" ]; then continue; fi
      physical="$(cd "$folder" && pwd -P)"
      cross_mounts+=(--volume "$physical:$physical")
      # macOS reports $TMPDIR through the /var symlink; programs name it that way.
      logical="${folder%/}"
      [ "$logical" = "$physical" ] || cross_mounts+=(--volume "$physical:$logical")
    done
    container run -d --name "$cross_name" --arch arm64 --memory "${CROSS_MEMORY:-4G}" --cpus "${CROSS_CPUS:-2}" --network none "${cross_mounts[@]}" \
      "$cross_image" sleep infinity >/dev/null 2>&1
    for _ in $(seq 60); do
      container exec "$cross_name" true >/dev/null 2>&1 && exit 0
      sleep 1
    done
    echo "the cross container did not start" >&2
    exit 1
    ;;
  cross-down)
    container stop jacket-cross >/dev/null 2>&1 || true
    container delete jacket-cross >/dev/null 2>&1 || true
    ;;
  cross-exec)
    [ "${1:-}" = -- ] && shift
    [ $# -ge 1 ] || usage
    "$0" cross-up >/dev/null
    exec container exec --workdir "$(pwd -P)" jacket-cross "$@"
    ;;
  *) usage ;;
esac
