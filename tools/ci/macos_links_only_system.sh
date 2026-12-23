#!/usr/bin/env bash
# Fails if a Mach-O file of a release links a library outside the system, one of Homebrew or through `@rpath`.
# A library's own install name is not a link, and `otool -L` lists it first: the line `otool -D` names is skipped.
#
#     bash tools/ci/macos_links_only_system.sh jaic libjaic_backend.dylib
set -eo pipefail
for image in "$@"; do
  otool -L "$image"
  # The first line of each is the file's path; `-D` prints nothing more for a program.
  own="$(otool -D "$image" | sed 1d)"
  links="$(otool -L "$image" | sed 1d)"
  if [ -n "$own" ]; then links="$(printf '%s\n' "$links" | awk -v own="$own" 'index($0, "\t" own " (") != 1')"; fi
  if printf '%s\n' "$links" | grep -E '/opt/homebrew|/usr/local|@rpath'; then
    echo "$image links a library outside the system"; exit 1
  fi
done
