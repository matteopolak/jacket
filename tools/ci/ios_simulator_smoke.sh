#!/usr/bin/env bash
# Run an app in the iOS simulator and check that it starts, logs and draws.
#
#   tools/ci/ios_simulator_smoke.sh examples/ios-hello/target/out/ios-simulator/debug/hello.app
#
# Needs Xcode with an iOS simulator runtime. A booted iPhone simulator is reused and left running; otherwise the
# script boots the first iPhone it finds and shuts it down at the end. The screenshot goes to IOS_SMOKE_OUT (default:
# the temporary folder) and is of the simulator's own screen.
#
# The app is the hello sample: it must log the lines below, to the unified log and (the print) to the console
# `simctl launch --console` shows, and its screenshot must be mostly red.
set -euo pipefail

app=${1:?usage: ios_simulator_smoke.sh APP}
out=${IOS_SMOKE_OUT:-${TMPDIR:-/tmp}}
timeout_seconds=${LAUNCH_SECONDS:-120}
markers=(
  "JAI_IOS_HELLO: hello from Jai"
  "JAI_IOS_HELLO: and through print"
  "JAI_IOS_DREW"
)

command -v xcrun >/dev/null || {
  echo "error: \`xcrun\` not found; install Xcode (https://developer.apple.com/xcode/) and run \`xcode-select -s /Applications/Xcode.app\`" >&2
  exit 1
}

[[ -d $app ]] || {
  echo "error: $app does not exist; build it with \`jacket build --target ios-simulator\`" >&2
  exit 1
}

mkdir -p "$out"
bundle_id=$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")
work=$(mktemp -d)
udid=
booted_here=
log_pid=
console_pid=
cleanup() {
  if [[ -n $log_pid ]]; then kill "$log_pid" 2>/dev/null || true; fi
  if [[ -n $console_pid ]]; then kill "$console_pid" 2>/dev/null || true; fi
  if [[ -n $udid ]]; then xcrun simctl terminate "$udid" "$bundle_id" >/dev/null 2>&1 || true; fi
  if [[ -n $booted_here ]]; then xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

# The first device of `kind` (`booted` or `available`) whose name starts with iPhone.
first_iphone() {
  xcrun simctl list devices "$1" -j | python3 -I -c '
import json, sys
for runtime, devices in sorted(json.load(sys.stdin)["devices"].items(), reverse=True):
    for device in devices:
        if device["name"].startswith("iPhone") and device.get("isAvailable", True):
            print(device["udid"])
            sys.exit(0)
'
}

udid=$(first_iphone booted || true)

if [[ -n $udid ]]; then
  echo "using the simulator that is already booted ($udid)"
else
  udid=$(first_iphone available || true)
  [[ -n $udid ]] || {
    echo "error: no iPhone simulator is installed; install a runtime with \`xcodebuild -downloadPlatform iOS\`" >&2
    exit 1
  }
  echo "booting the simulator $udid"
  xcrun simctl boot "$udid"
  booted_here=1
  xcrun simctl bootstatus "$udid" -b >/dev/null
fi

xcrun simctl terminate "$udid" "$bundle_id" >/dev/null 2>&1 || true
xcrun simctl install "$udid" "$app"

# The unified log's lines of the app (`log stream` in the simulator), and the app's own console.
xcrun simctl spawn "$udid" log stream --style compact --predicate 'subsystem == "jai"' >"$work/log.txt" 2>&1 &
log_pid=$!
# The app logs each line once, as it starts, so it is launched only after `log stream` has opened its stream, which
# it announces with the line naming its filter.
ready=
for _ in $(seq 100); do
  if grep -qF 'Filtering the log data' "$work/log.txt"; then
    ready=1
    break
  fi
  if ! kill -0 "$log_pid" 2>/dev/null; then break; fi
  sleep 0.2
done
if [[ -z $ready ]]; then
  echo "error: \`log stream\` did not start in the simulator:" >&2
  cat "$work/log.txt" >&2
  exit 1
fi
xcrun simctl launch --console "$udid" "$bundle_id" >"$work/console.txt" 2>&1 &
console_pid=$!

missing=()
deadline=$((SECONDS + timeout_seconds))
while ((SECONDS < deadline)); do
  missing=()
  for marker in "${markers[@]}"; do
    grep -qF -- "$marker" "$work/log.txt" || missing+=("$marker")
  done
  grep -qF -- "JAI_IOS_HELLO: and through print" "$work/console.txt" || missing+=("console: JAI_IOS_HELLO: and through print")
  ((${#missing[@]} == 0)) && break
  sleep 2
done

if ((${#missing[@]} > 0)); then
  printf 'error: the app did not log: %s\n' "${missing[@]}" >&2
  echo "--- unified log" >&2
  tail -40 "$work/log.txt" >&2
  echo "--- console" >&2
  tail -40 "$work/console.txt" >&2
  exit 1
fi

echo "ok: the app logged every line it should"

screenshot=$out/ios-hello.png
sleep 2
# A folding phone has a second screen; the app is on the main one.
display=$(xcrun simctl io "$udid" enumerate | python3 "$(dirname "$0")/ios_main_screen.py")
xcrun simctl io "$udid" screenshot "--display=$display" "$screenshot" >"$work/screenshot.txt" 2>&1 || {
  echo "error: the simulator's screen could not be captured:" >&2
  cat "$work/screenshot.txt" >&2
  exit 1
}
echo "screenshot: $screenshot"
python3 -I - "$screenshot" <<'PY'
import struct, sys, zlib

data = open(sys.argv[1], "rb").read()
position, idat = 8, b""
while position < len(data):
    length, kind = struct.unpack(">I4s", data[position : position + 8])
    body = data[position + 8 : position + 8 + length]
    if kind == b"IHDR":
        width, height, depth, colour = struct.unpack(">IIBB", body[:10])
    elif kind == b"IDAT":
        idat += body
    position += 12 + length
if depth != 8 or colour not in (2, 6):
    sys.exit(f"error: the screenshot is not 8-bit RGB or RGBA (depth {depth}, colour type {colour})")
step = 4 if colour == 6 else 3
raw = zlib.decompress(idat)
stride = width * step
previous = bytearray(stride)
red = other = 0
cursor = 0
for row in range(height):
    kind = raw[cursor]
    line = bytearray(raw[cursor + 1 : cursor + 1 + stride])
    cursor += 1 + stride
    for i in range(stride):
        a = line[i - step] if i >= step else 0
        b = previous[i]
        c = previous[i - step] if i >= step else 0
        if kind == 1:
            line[i] = (line[i] + a) & 255
        elif kind == 2:
            line[i] = (line[i] + b) & 255
        elif kind == 3:
            line[i] = (line[i] + ((a + b) >> 1)) & 255
        elif kind == 4:
            pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
            line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
    previous = line
    if row % 37:
        continue
    for x in range(0, width, 41):
        r, g, b = line[x * step : x * step + 3]
        if r > 200 and g < 60 and b < 60:
            red += 1
        else:
            other += 1
share = red / (red + other)
print(f"{share:.0%} of the sampled pixels are red")
if share < 0.9:
    sys.exit("error: the app's window is not on screen (expected it to be red)")
PY
echo "ok: the app drew to the screen"
