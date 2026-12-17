#!/usr/bin/env bash
# Builds, tests and runs jaic on Linux (x86-64 or arm64) inside an Apple `container` VM, with no
# network. See docs/maintainers/tools/linux-container.md.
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
