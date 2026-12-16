# shellcheck shell=bash
# Shared by the CI install scripts (source it): apt-get that survives the hosted runners' stalling mirror.
#
# The runners' Ubuntu mirror sometimes stalls mid-transfer, and apt waits on a stalled connection
# indefinitely. Time out stalled requests and retry them; the setting stays for the job's later
# apt-get calls.
# Hosted images also configure optional vendor feeds. Keep the job's dependency
# repositories explicit rather than making unrelated feeds prerequisites of every update.
apt_configure() {
  local apt_root=${1:?apt_configure requires an APT configuration root} base name parts
  parts="$apt_root/jai-ci-sources.list.d"
  if [[ -s "$apt_root/sources.list.d/ubuntu.sources" ]]; then
    base="$apt_root/sources.list.d/ubuntu.sources"
    name=ubuntu.sources
  elif [[ -s "$apt_root/sources.list" ]]; then
    base="$apt_root/sources.list"
    name=ubuntu.list
  else
    echo 'Cannot configure CI APT: no Ubuntu base package sources found.' >&2
    return 1
  fi
  sudo install -d "$parts" "$apt_root/apt.conf.d"
  sudo rm -f "$parts/ubuntu.sources" "$parts/ubuntu.list"
  sudo install -m 0644 "$base" "$parts/$name"
  # apt runs under sudo, which drops the proxy variables, so a proxy the environment names is
  # written into apt's own configuration.
  local proxies=() http_proxy_url=${http_proxy:-${HTTP_PROXY:-}} https_proxy_url=${https_proxy:-${HTTPS_PROXY:-}}
  [[ -n "$http_proxy_url" ]] && proxies+=("Acquire::http::Proxy \"$http_proxy_url\";")
  [[ -n "$https_proxy_url" ]] && proxies+=("Acquire::https::Proxy \"$https_proxy_url\";")
  printf '%s\n' \
    'Acquire::Retries "5";' 'Acquire::http::Timeout "30";' 'Acquire::https::Timeout "30";' \
    'APT::Update::Error-Mode "any";' \
    'Dir::Etc::sourcelist "/dev/null";' \
    "Dir::Etc::sourceparts \"$parts\";" \
    ${proxies[@]+"${proxies[@]}"} \
    | sudo tee "$apt_root/apt.conf.d/80jai-ci-network" > /dev/null
  # JAI_APT_ARCHIVES: a directory the job caches between runs (setup-unix), so packages come from
  # the cache instead of the mirror. apt keeps what it downloads there.
  if [[ -n "${JAI_APT_ARCHIVES:-}" ]]; then
    sudo install -d "$JAI_APT_ARCHIVES/partial"
    printf '%s\n' "Dir::Cache::Archives \"$JAI_APT_ARCHIVES/\";" \
      'APT::Keep-Downloaded-Packages "true";' 'Binary::apt::APT::Keep-Downloaded-Packages "true";' \
      'APT::Sandbox::User "root";' \
      | sudo tee "$apt_root/apt.conf.d/81jai-ci-archives" > /dev/null
  fi
  # Runners are thrown away after the job: skip fsync, the docs and man pages, and the man-db
  # index rebuild, which take most of an install's time.
  if [[ "$apt_root" == /etc/apt ]]; then
    printf '%s\n' force-unsafe-io 'path-exclude=/usr/share/doc/*' 'path-exclude=/usr/share/man/*' \
      'path-exclude=/usr/share/info/*' 'path-exclude=/usr/share/locale/*' \
      | sudo tee /etc/dpkg/dpkg.cfg.d/80jai-ci > /dev/null
    sudo rm -f /var/lib/man-db/auto-update
    # Nor rebuild the boot image when an install upgrades systemd or udev: minutes, never booted.
    if [[ -f /etc/initramfs-tools/update-initramfs.conf ]]; then
      sudo sed -i 's/^update_initramfs=.*/update_initramfs=no/' /etc/initramfs-tools/update-initramfs.conf
    fi
  fi
}

# Run an apt-get command, giving up on an attempt after three minutes and trying up to five times.
# An install cut off mid-way leaves dpkg half done, so finish that before the retry. Its output is
# shown only when an attempt fails.
# `apt-get update` once per job: later installs reuse the index unless a new source was added.
apt_update() {
  local stamp="${RUNNER_TEMP:-/tmp}/jai-ci-apt-updated" sources
  sources=$(cat /etc/apt/jai-ci-sources.list.d/* 2> /dev/null | sha256sum)
  if [[ -f "$stamp" && "$(cat "$stamp")" == "$sources" ]]; then
    return 0
  fi
  apt_get update
  printf '%s' "$sources" > "$stamp"
}

apt_get() {
  local attempt log
  log=$(mktemp "${TMPDIR:-/tmp}/apt-get.XXXXXX")
  for attempt in 1 2 3 4 5; do
    # shellcheck disable=SC2024 # the log is ours; only apt-get needs root
    if sudo timeout 180 apt-get "$@" > "$log" 2>&1; then
      rm -f "$log"
      return 0
    fi
    tail -n 40 "$log" >&2
    echo "apt-get $1 failed or stalled (attempt $attempt of 5)" >&2
    sudo dpkg --configure -a || true
    apt_drop_mirror
  done
  return 1
}

# The runners' sources read their mirrors from a list (`mirror+file:`), and apt keeps using the first
# one while it stalls without failing. After a failed attempt, drop that mirror so the next attempt
# uses the following one; the last mirror is always kept. JAI_APT_MIRRORS overrides the list's path.
apt_drop_mirror() {
  local mirrors=${JAI_APT_MIRRORS:-/etc/apt/apt-mirrors.txt}
  [[ -f "$mirrors" ]] || return 0
  if (( $(grep -c . "$mirrors") > 1 )); then
    local rest
    rest=$(awk 'NF && !dropped { dropped = 1; next } 1' "$mirrors")
    printf '%s\n' "$rest" | sudo tee "$mirrors" > /dev/null
    echo "next mirror: $(grep -m 1 . "$mirrors")" >&2
  fi
}

# Best-effort: fetch the packages an install would need over several connections into apt's archive
# cache, so one slow connection cannot stall the whole install (a transfer slower than 20 kB/s for
# 15 seconds is restarted). The real install then finds the
# files (apt checks their hashes and refetches anything bad). Never fails; apt_get does the work.
apt_prefetch() {
  local uris
  uris=$(sudo apt-get install --yes --no-install-recommends --print-uris "$@" 2> /dev/null \
    | sed -n "s/^'\([^']*\)' \([^ ]*\) .*/\1 \2/p") || return 0
  [[ -n "$uris" ]] || return 0
  local archives=${JAI_APT_ARCHIVES:-/var/cache/apt/archives}
  # shellcheck disable=SC2016 # $0 and $1 belong to the inner bash
  printf '%s\n' "$uris" \
    | ARCHIVES=$archives xargs -P 8 -L 1 bash -c 'sudo timeout 180 curl --fail --silent --location --retry 3 --retry-all-errors --connect-timeout 20 --speed-limit 20000 --speed-time 15 --output "$ARCHIVES/$1" "$0"' \
    || true
}
