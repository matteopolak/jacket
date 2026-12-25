#!/bin/sh
# Installs Jacket, the Jai toolchain (jacket, jaic, jailsp, jailint, jaifmt) from a GitHub release of
# https://github.com/matteopolak/jacket, verified against the release's SHA256SUMS:
#
#   curl -fsSL https://jacket.matteopolak.com/install.sh | sh
#
# Environment:
#   JAI_VERSION      release to install, e.g. 0.4.0 or v0.4.0 (default: the latest release)
#   JAI_INSTALL_DIR  where releases are unpacked, one folder per version (default: ~/.local/share/jai)
#   JAI_BIN_DIR      where the command symlinks go (default: ~/.local/bin)
#   JAI_BASE_URL     where release assets are fetched from, as <base>/v<version>/<asset> (default:
#                    https://github.com/matteopolak/jacket/releases/download). For mirrors and for
#                    testing against local archives with a file:// URL; needs JAI_VERSION.
#
# Running it again installs the requested (or latest) version, points the symlinks at it and
# removes the versions it installed before. See docs/tools/install.md.
set -eu

REPO="matteopolak/jacket"
TOOLS="jaic jailsp jailint jaifmt jacket"

say() { printf '%s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

# GNU wget can be held to https and TLS 1.2 as curl is below; BusyBox's wget has no such options and
# takes https URLs as they are.
wget_tls() {
    if wget --help 2>&1 | grep -q -e --https-only; then
        printf '%s\n' "--https-only --secure-protocol=TLSv1_2"
    fi
}

download() { # url dest
    if command -v curl > /dev/null 2>&1; then
        case "$1" in
            file://*) curl -fsSL -o "$2" "$1" ;; # only reachable through JAI_BASE_URL
            *) curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1" ;;
        esac
    elif command -v wget > /dev/null 2>&1; then
        # shellcheck disable=SC2046
        wget -q $(wget_tls) -O "$2" "$1"
    else
        fail "neither curl nor wget is installed"
    fi
}

latest_version() {
    # The /releases/latest page redirects to /releases/tag/v<version>; no API rate limit applies.
    if command -v curl > /dev/null 2>&1; then
        url="$(curl --proto '=https' --tlsv1.2 -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest")"
    else
        # shellcheck disable=SC2046
        url="$(wget -S $(wget_tls) -O /dev/null "https://github.com/$REPO/releases/latest" 2>&1 |
            sed -n 's/^ *[Ll]ocation: *\([^ ]*\/tag\/v[^ ]*\).*/\1/p' | head -n 1)"
    fi
    url="$(printf '%s' "$url" | tr -d '\r')"
    case "$url" in
        */tag/v*) printf '%s\n' "${url##*/tag/v}" ;;
        *) fail "could not find the latest release of $REPO (got '$url'); set JAI_VERSION" ;;
    esac
}

sha256() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif command -v shasum > /dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        fail "neither sha256sum nor shasum is installed, so the download cannot be verified"
    fi
}

# The oldest system each Linux build runs on (tools/ci/check_glibc_floor.py).
requirement() { # platform
    case "$1" in
        linux-x64) say "The x86-64 build needs glibc 2.39 or newer (Ubuntu 24.04, Debian 13); musl systems such as Alpine cannot run it." ;;
        linux-arm64) say "The arm64 build needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12); musl systems such as Alpine cannot run it." ;;
    esac
}

absolute() { # folder
    case "$1" in
        /*) printf '%s\n' "$1" ;;
        *) printf '%s\n' "$PWD/$1" ;;
    esac
}

platform() {
    os="$(uname -s)"
    arch="$(uname -m)"
    case "$os" in
        Darwin)
            # A shell running under Rosetta reports x86_64 on Apple silicon.
            if [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2> /dev/null || echo 0)" = 1 ]; then
                arch=arm64
            fi
            case "$arch" in
                arm64 | aarch64) echo macos-arm64 ;;
                x86_64 | amd64) echo macos-x64 ;;
                *) fail "there is no prebuilt Jai toolchain for macOS on $arch: releases ship arm64 and x86-64 builds.
Build from source instead: https://github.com/$REPO/blob/main/docs/tools/install.md (or use the Nix flake)." ;;
            esac
            ;;
        Linux)
            case "$arch" in
                x86_64 | amd64) echo linux-x64 ;;
                aarch64 | arm64) echo linux-arm64 ;;
                *) fail "there is no prebuilt Jai toolchain for Linux on $arch: releases ship x86-64 and arm64 builds.
Build from source or use the Nix flake instead: https://github.com/$REPO/blob/main/docs/tools/install.md" ;;
            esac
            ;;
        MINGW* | MSYS* | CYGWIN* | Windows_NT)
            fail "on Windows, use install.ps1:
  irm https://raw.githubusercontent.com/$REPO/main/install.ps1 | iex" ;;
        *) fail "there is no prebuilt Jai toolchain for $os ($arch); see https://github.com/$REPO/blob/main/docs/tools/install.md" ;;
    esac
}

main() {
    plat="$(platform)"
    version="${JAI_VERSION:-}"
    version="${version#v}"
    base_url="${JAI_BASE_URL:-https://github.com/$REPO/releases/download}"
    if [ -z "$version" ] || [ "$version" = latest ]; then
        [ "$base_url" = "https://github.com/$REPO/releases/download" ] || fail "JAI_BASE_URL needs JAI_VERSION"
        version="$(latest_version)"
    fi
    case "$version" in
        *[!0-9A-Za-z.-]* | "") fail "JAI_VERSION '$version' is not a version like 0.4.0" ;;
    esac
    # Absolute, since a link's target is read from the link's own folder.
    install_dir="$(absolute "${JAI_INSTALL_DIR:-$HOME/.local/share/jai}")"
    bin_dir="$(absolute "${JAI_BIN_DIR:-$HOME/.local/bin}")"
    root="jacket-$plat" # the archive's top folder
    archive="$root.tar.gz"
    base="${base_url%/}/v$version"

    tmp="$(mktemp -d 2> /dev/null || mktemp -d -t jai-install)"
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 130' INT TERM

    say "Downloading jai $version ($archive)"
    download "$base/SHA256SUMS" "$tmp/SHA256SUMS" || fail "could not download $base/SHA256SUMS (is $version a release?)"
    expected="$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS" | tr 'A-F' 'a-f')"
    [ -n "$expected" ] || fail "jai $version has no $archive (SHA256SUMS lists no build for $plat).
Install a later version, or build from source: https://github.com/$REPO/blob/main/docs/tools/install.md"
    download "$base/$archive" "$tmp/$archive" || fail "could not download $base/$archive"
    actual="$(sha256 "$tmp/$archive")"
    [ "$actual" = "$expected" ] || fail "checksum mismatch for $archive: expected $expected, got $actual"
    say "Verified SHA-256 $actual"

    mkdir -p "$tmp/unpack"
    tar -xzf "$tmp/$archive" -C "$tmp/unpack"
    [ -x "$tmp/unpack/$root/jaic" ] || fail "$archive does not contain $root/jaic"

    mkdir -p "$install_dir" "$bin_dir"
    # Refuse to replace a command that is not one of our symlinks (another install of jaic).
    for tool in $TOOLS; do
        link="$bin_dir/$tool"
        if [ -e "$link" ] && [ ! -L "$link" ]; then
            fail "$link exists and is not a symlink; remove it or set JAI_BIN_DIR"
        fi
    done
    target="$install_dir/$version"
    for tool in $TOOLS; do
        [ -x "$tmp/unpack/$root/$tool" ] || fail "jai $version has no $tool; install a newer release"
    done
    rm -rf "$target.new"
    mv "$tmp/unpack/$root" "$target.new"
    # Run it before anything points at it or is removed: a system with an older C library cannot.
    if ! output="$("$target.new/jaic" -version 2>&1)"; then
        rm -rf "$target.new"
        fail "the downloaded jaic does not run on this system, so nothing was changed:
$output
$(requirement "$plat")"
    fi
    rm -rf "$target"
    mv "$target.new" "$target"
    linked=""
    for tool in $TOOLS; do
        ln -sfn "$target/$tool" "$bin_dir/$tool"
        linked="$linked $tool"
    done
    # Versions installed by earlier runs; the symlinks no longer point into them.
    for old in "$install_dir"/[0-9]*; do
        if [ -d "$old" ] && [ "$old" != "$target" ] && [ -x "$old/jaic" ] && [ -d "$old/stdlib" ]; then
            rm -rf "$old"
            say "Removed the previous version in $old"
        fi
    done

    say "Installed jai $version into $target"
    say "Linked$linked into $bin_dir"
    say "Generating C bindings also needs libclang, LLVM 21 or newer: https://github.com/$REPO/blob/main/docs/tools/recipes.md#libclang"
    case ":${PATH:-}:" in
        *":$bin_dir:"*) say "Try it: jaic hello.jai -interp" ;;
        *)
            say ""
            say "$bin_dir is not on your PATH. Add it, for example:"
            case "${SHELL:-}" in
                */fish) say "  fish_add_path $bin_dir" ;;
                */zsh) say "  echo 'export PATH=\"$bin_dir:\$PATH\"' >> ~/.zshrc" ;;
                *) say "  echo 'export PATH=\"$bin_dir:\$PATH\"' >> ~/.profile" ;;
            esac
            say "then open a new shell and run: jaic hello.jai -interp"
            ;;
    esac
}

main "$@"
