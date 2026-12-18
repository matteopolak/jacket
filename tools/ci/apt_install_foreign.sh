#!/usr/bin/env bash
# Install Ubuntu packages built for other CPU architectures, such as the libraries a cross sysroot
# links against, with the retries and timeouts of apt_lib.sh. The architectures come from the
# package names (libx11-dev:s390x); their packages are served from ports.ubuntu.com, and the
# hosted runner's own sources are limited to the runner's architecture so apt does not look for
# them there. Native packages may be named too. Usage: apt_install_foreign.sh PACKAGE...
set -euo pipefail
if [[ $# == 0 ]]; then
  echo "usage: $0 PACKAGE..." >&2
  exit 2
fi
# shellcheck source=tools/ci/apt_lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/apt_lib.sh"
native=$(dpkg --print-architecture)
# shellcheck source=/dev/null
codename=$(. /etc/os-release && echo "$VERSION_CODENAME")
foreign=$(printf '%s\n' "$@" | sed -n 's/^[^:]*:\([a-z0-9]*\)$/\1/p' | grep -vx "$native" | sort -u | paste -sd ' ' -)
if [[ -z "$foreign" ]]; then
  exec "$(dirname "${BASH_SOURCE[0]}")/apt_install.sh" "$@"
fi
apt_configure /etc/apt
parts=/etc/apt/jai-ci-sources.list.d
if [[ -e "$parts/ubuntu.sources" ]]; then
  sudo sed -i "/^Types:/a Architectures: $native" "$parts/ubuntu.sources"
else
  sudo sed -i "s/^deb /deb [arch=$native] /" "$parts/ubuntu.list"
fi
for arch in $foreign; do
  sudo dpkg --add-architecture "$arch"
done
printf '%s\n' \
  'Types: deb' \
  'URIs: http://ports.ubuntu.com/ubuntu-ports' \
  "Suites: $codename $codename-updates" \
  'Components: main universe' \
  "Architectures: $foreign" \
  'Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg' \
  | sudo tee "$parts/ubuntu-ports.sources" > /dev/null
apt_update
apt_prefetch "$@"
apt_get install --yes --no-install-recommends "$@"
