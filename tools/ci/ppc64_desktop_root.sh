#!/usr/bin/env bash
# Builds a big-endian powerpc64 root with Xlib, GLX and Mesa for the cross job's Extensions/Desktop
# and Input tests. Ubuntu has no big-endian powerpc64 packages, so they come from a Debian Ports snapshot.
# Needs apt-get, dpkg-deb, curl and powerpc64-linux-gnu-gcc; it does not need root and leaves the
# machine's own apt alone. DIR must not exist yet. It gets:
#
#   DIR/root   the root: `qemu-ppc64 -L DIR/root` runs a program against it
#   DIR/cc     the cross gcc linking against it: give it to jaic as JAIC_LINKER
#
# Usage: ppc64_desktop_root.sh DIR
set -euo pipefail
if [[ $# != 1 ]]; then
  echo "usage: $0 DIR" >&2
  exit 2
fi
# The pins: one time on snapshot.debian.org, and the keyring that signs the ports archive then.
snapshot=20261201T000000Z
keyring_version=2026.02.04
keyring_sha256=9b3feecd398b14969acc3141d42ed493f322c5a2140a33d4fda4bef2ea9441a6
mkdir "$1"
dir=$(cd "$1" && pwd)
root="$dir/root"
work="$dir/apt"
mkdir -p "$root" "$work"/{etc/apt.conf.d,etc/preferences.d,state/lists/partial,cache/archives/partial,keyring}
: > "$work/status"

curl --fail --silent --show-error --location --retry 5 --output "$work/keyring.deb" \
  "https://snapshot.debian.org/archive/debian/$snapshot/pool/main/d/debian-ports-archive-keyring/debian-ports-archive-keyring_${keyring_version}_all.deb"
echo "$keyring_sha256  $work/keyring.deb" | sha256sum --check --quiet
dpkg-deb --extract "$work/keyring.deb" "$work/keyring"

# apt checks every package against the signed index. The snapshot's index has expired by design.
echo "deb [signed-by=$work/keyring/usr/share/keyrings/debian-ports-archive-keyring.gpg check-valid-until=no]" \
  "https://snapshot.debian.org/archive/debian-ports/$snapshot/ sid main" > "$work/etc/sources.list"
cat > "$work/apt.conf" <<CONF
APT::Architecture "ppc64";
APT::Architectures { "ppc64"; };
APT::Update::Error-Mode "any";
Acquire::Retries "5";
Acquire::https::Timeout "60";
Dir::Etc "$work/etc";
Dir::State "$work/state";
Dir::State::status "$work/status";
Dir::Cache "$work/cache";
Debug::NoLocking "1";
CONF
export APT_CONFIG="$work/apt.conf"
apt-get update
apt-get install --yes --download-only --no-install-recommends \
  libc6-dev libx11-dev libglx-dev libgl-dev libxfixes-dev libglx-mesa0 libgl1-mesa-dri
for package in "$work"/cache/archives/*.deb; do
  dpkg-deb --extract "$package" "$root"
done
# Debian's merged /usr: the loader and the linker scripts name /lib and /lib64.
for name in lib lib64; do
  [[ -e "$root/$name" ]] || ln -s "usr/$name" "$root/$name"
done
printf '#!/bin/sh\nexec powerpc64-linux-gnu-gcc --sysroot=%q "$@"\n' "$root" > "$dir/cc"
chmod +x "$dir/cc"
rm -rf "$work"
