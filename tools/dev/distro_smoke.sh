#!/usr/bin/env bash
# Installs a jacket release in a clean container per Linux distribution and runs the everyday
# commands (run, build, new, test, fmt, lint, toolchain), with Apple `container`. See
# tools/dev/distro_smoke.sh.
#
#   tools/dev/distro_smoke.sh [DISTRO...]          every distro, or the ones named
#   tools/dev/distro_smoke.sh --list               the distro names
#
# Environment:
#   JAI_VERSION      the release to install (default: the latest)
#   JAI_BASE_URL     where install.sh fetches it from, as <base>/v<version>/<asset>; a file:// URL
#                    of a host folder is mounted into the container (needs JAI_VERSION)
#   SMOKE_ARCH       arm64 (default) or amd64; amd64 runs under Rosetta, whose process spawning
#                    differs from a real x86-64 machine
#   SMOKE_MEMORY, SMOKE_CPUS   container size (default 4G and 4)
#   SMOKE_KEEP=1     keep each container's log in target/distro-smoke
#
# `tools/dev/distro_smoke.sh` installs a jacket release in a clean container for each of Ubuntu, Debian, Fedora, openSUSE Tumbleweed and Arch Linux, then runs the commands a new user runs first. It checks that a release works on each distribution's own C compiler, glibc and file layout. It runs on a Mac with Apple's `container` tool, and is not part of CI. The CI checks of each install channel per OS are the release smoke tests.
#
# ```sh
# tools/dev/distro_smoke.sh                       # every distro, latest release
# JAI_VERSION=0.40.0 tools/dev/distro_smoke.sh arch fedora
# tools/dev/distro_smoke.sh --list
# ```
# ```text
# ubuntu     ok
# debian     ok
# fedora     ok
# opensuse   ok
# arch       FAILED: jacket test
#            log: target/distro-smoke/arch.log
# ```
# ## What each run does
#
# - Each distro gets a fresh container from its public image. The distro's package manager installs `gcc`, `git` and `curl`, and `install.sh` installs the release.
# - `tools/dev/distro_smoke_steps.sh` runs inside the container. It runs `jaic -interp`, `jacket run`, `jacket build` and the built program, `jacket new` and `jacket run`, and a `jacket new --lib` project with a test and a doc example under `jacket test`. Then it runs `jacket fmt --check`, `jacket lint` and `jacket toolchain`.
# - Each step prints `smoke: STEP`. The first failure prints `smoke: FAILED STEP` and stops that container. The script prints one line per distro and exits 1 if any failed.
#
# The containers are arm64 by default, so they run natively on Apple Silicon. `SMOKE_ARCH=amd64` runs x86-64 images under Rosetta. Under Rosetta, Arch's glibc fails `posix_spawn` with ENOMEM once a process has a few 1 GiB thread stacks, which jaic's worker pool has. The linker then cannot start. Native arm64 machines with the same glibc version spawn normally. Treat an amd64-only spawn failure as Rosetta's until it shows up on real hardware.
#
# ## Adding distros and steps
#
# - **Add a distro:** add a `name|image|setup command` line to `distros` in `distro_smoke.sh`. The setup command must install a C compiler, `git` and `curl`.
# - **Add a step:** add a `step "name" command...` line to `distro_smoke_steps.sh`. Use `expect_hello` for a command whose output must be the hello line.
# - **Test a release before it is published:** put its archives and `SHA256SUMS` in `DIR/v<version>/`, then run `JAI_BASE_URL=file://DIR JAI_VERSION=<version> tools/dev/distro_smoke.sh`. The folder is mounted read-only into each container.
#
# ## Environment variables
#
# | Variable | Effect |
# | --- | --- |
# | `JAI_VERSION` | the release to install (default: the latest) |
# | `JAI_BASE_URL` | where `install.sh` fetches from; a `file://` folder is mounted into the container |
# | `SMOKE_ARCH` | `arm64` (default) or `amd64` |
# | `SMOKE_MEMORY`, `SMOKE_CPUS` | container size (default `4G` and `4`) |
# | `SMOKE_KEEP=1` | keep the logs of passing distros in `target/distro-smoke` too |
#
# ## Requirements
#
# - Apple's `container` tool, started with `container system start`.
# - The network, to pull images and fetch packages and the release.
# - `install.sh`, for installing the release.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# name|image|command that installs a C compiler, git and curl
distros=(
  "ubuntu|docker.io/library/ubuntu:24.04|apt-get update -qq && apt-get install -y -qq gcc git curl ca-certificates"
  "debian|docker.io/library/debian:stable|apt-get update -qq && apt-get install -y -qq gcc git curl ca-certificates"
  "fedora|registry.fedoraproject.org/fedora:latest|dnf -y -q install gcc git"
  "opensuse|registry.opensuse.org/opensuse/tumbleweed:latest|zypper -n -q install gcc git curl"
  "arch|ARCH_IMAGE|pacman -Sy --noconfirm --needed --disable-sandbox gcc git"
)

arch="${SMOKE_ARCH:-arm64}"
case "$arch" in
  arm64 | aarch64) arch=arm64; arch_image=docker.io/menci/archlinuxarm:latest ;;
  amd64 | x64 | x86_64) arch=amd64; arch_image=docker.io/library/archlinux:latest ;;
  *) echo "SMOKE_ARCH must be arm64 or amd64" >&2; exit 2 ;;
esac

if [ "${1:-}" = --list ]; then
  for entry in "${distros[@]}"; do echo "${entry%%|*}"; done
  exit 0
fi

command -v container >/dev/null || {
  echo "distro_smoke: needs Apple's container tool" >&2
  echo "note: install it with \`brew install container\`, then run \`container system start\`" >&2
  exit 2
}

wanted=("$@")
mounts=(--volume "$repo/install.sh:/smoke/install.sh:ro" --volume "$repo/tools/dev/distro_smoke_steps.sh:/smoke/steps.sh:ro")
env_args=(--env "JAI_VERSION=${JAI_VERSION:-}")
base="${JAI_BASE_URL:-}"
if [[ "$base" == file://* ]]; then
  [ -n "${JAI_VERSION:-}" ] || { echo "distro_smoke: a file:// JAI_BASE_URL needs JAI_VERSION" >&2; exit 2; }
  mounts+=(--volume "${base#file://}:/smoke/releases:ro")
  base=file:///smoke/releases
fi
[ -z "$base" ] || env_args+=(--env "JAI_BASE_URL=$base")

logs="$repo/target/distro-smoke"
mkdir -p "$logs"
failed=0
for entry in "${distros[@]}"; do
  IFS='|' read -r name image setup <<<"$entry"
  [ "$image" = ARCH_IMAGE ] && image="$arch_image"
  if [ ${#wanted[@]} -gt 0 ] && [[ ! " ${wanted[*]} " == *" $name "* ]]; then continue; fi
  log="$logs/$name.log"
  printf '%-10s ' "$name"
  if container run --rm --arch "$arch" -m "${SMOKE_MEMORY:-4G}" -c "${SMOKE_CPUS:-4}" \
    "${mounts[@]}" "${env_args[@]}" --env "SMOKE_SETUP=$setup" "$image" \
    sh /smoke/steps.sh >"$log" 2>&1; then
    echo "ok"
    [ "${SMOKE_KEEP:-}" = 1 ] || rm -f "$log"
  else
    failed=1
    echo "FAILED: $(grep '^smoke: FAILED' "$log" | tail -1 | cut -c15-)"
    echo "           log: $log"
  fi
done
exit "$failed"
