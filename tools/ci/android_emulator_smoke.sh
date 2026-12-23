#!/usr/bin/env bash
# Run an APK on a headless x86-64 Android emulator and check that it starts and draws.
#
#   tools/ci/android_emulator_smoke.sh examples/android-hello/target/out/android/debug/hello.apk
#
# Needs the SDK that tools/ci/install_android_sdk.py installs (ANDROID_HOME). The emulator runs with KVM when
# /dev/kvm is usable; without it the script says so and uses the emulator's software CPU, which boots in tens of
# minutes instead of one. A running emulator is reused and left running.
#
# The app is the hello sample: it must log the lines below, and its screenshot must be mostly red. Then the font
# scale changes, which makes the system destroy the activity and make a new one in the same process: the new one must
# draw too. The system also does that by itself shortly after a first boot.
#
# Every `adb` call has a time limit, `ADB_SECONDS` (installing has five times that): a device that stops answering
# fails the check, naming the call.
set -euo pipefail

apk=${1:?usage: android_emulator_smoke.sh APK}
sdk=${ANDROID_HOME:?set ANDROID_HOME to the Android SDK (tools/ci/install_android_sdk.py installs one)}
root=$(cd "$(dirname "$0")/../.." && pwd)
api=$(python3 "$root/tools/ci/pins.py" get android_system_image)
image="system-images;android-$api;default;x86_64"
avd=jai-smoke
log_tag=jai
markers=(
  "JAI_ANDROID_HELLO: hello from Jai"
  "JAI_ANDROID_HELLO: and through print"
  "JAI_ANDROID_ERRNO: NOT_FOUND"
  "JAI_ANDROID_DREW"
)
boot_seconds=${BOOT_SECONDS:-3000}
adb_seconds=${ADB_SECONDS:-120}
export PATH=$sdk/cmdline-tools/latest/bin:$sdk/emulator:$sdk/platform-tools:$PATH

for tool in adb emulator avdmanager python3 timeout; do
  command -v "$tool" >/dev/null || {
    echo "error: \`$tool\` not found under $sdk; run tools/ci/install_android_sdk.py" >&2
    exit 1
  }
done

[[ -f $apk ]] || {
  echo "error: $apk does not exist; build it with \`jacket build --target android\`" >&2
  exit 1
}

aapt2=$(find "$sdk"/build-tools -name aapt2 -type f | sort -V | tail -1)
package=$("$aapt2" dump packagename "$apk")
emulator_pid=
font_scale=

# `adb` with a time limit of `$1` seconds. A call that runs out ends the script, also from inside `$(...)`, where an
# `exit` would only leave the subshell.
adb_within() {
  local seconds=$1 status=0
  shift
  timeout -k 10 "$seconds" adb "$@" || status=$?
  if ((status == 124 || status == 137)); then
    echo "error: \`adb $*\` did not answer within ${seconds}s" >&2
    kill -s USR1 $$
  fi
  return "$status"
}
device() { adb_within "$adb_seconds" "$@"; }
trap 'exit 1' USR1

cleanup() {
  trap '' USR1
  if [[ -n $font_scale ]]; then device shell settings put system font_scale "$font_scale" || true; fi
  if [[ -n $emulator_pid ]]; then kill "$emulator_pid" 2>/dev/null || true; fi
}
trap cleanup EXIT

if grep -q '^emulator-.*device$' <<<"$(device devices)"; then
  echo "using the emulator that is already running"
else
  accel=()
  if [[ -r /dev/kvm && -w /dev/kvm ]]; then
    echo "KVM is available: the emulator is hardware accelerated"
  else
    echo "notice: /dev/kvm is not usable; the emulator runs on its software CPU and boots slowly" >&2
    export ANDROID_I_WANT_MY_TCG=yes
    accel=(-accel off)
  fi

  grep -q "Name: $avd" <<<"$(avdmanager list avd)" ||
    echo no | avdmanager create avd --force --name "$avd" --package "$image" --device pixel_5
  emulator -avd "$avd" -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics \
    -gpu swiftshader_indirect "${accel[@]}" >"${TMPDIR:-/tmp}/emulator.log" 2>&1 &
  emulator_pid=$!
fi

adb_within "$boot_seconds" wait-for-device
deadline=$((SECONDS + boot_seconds))
until [[ "$(device shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]; do
  if ((SECONDS > deadline)); then
    echo "error: the emulator did not finish booting within ${boot_seconds}s" >&2
    tail -20 "${TMPDIR:-/tmp}/emulator.log" >&2 || true
    exit 1
  fi
  sleep 5
done

device shell am force-stop "$package" || true
device logcat -c
adb_within $((adb_seconds * 5)) install -r "$apk"
device shell am start -W -n "$package/android.app.NativeActivity"

fail() {
  echo "error: $1" >&2
  device logcat -d | tail -60 >&2
  exit 1
}

# How many times the app has reported a frame.
frames_logged() {
  grep -cF -- "JAI_ANDROID_DREW" <<<"$(device logcat -d -s "$log_tag")" || true
}

# The app's window is what the screen shows once it logged every line, more often than `$1` times that it drew, and
# the system has taken away the splash screen it covers a starting app with. The app draws before that happens.
wait_for_app() {
  local missing marker logged windows layers
  for _ in $(seq 1 120); do
    logged=$(device logcat -d -s "$log_tag")
    missing=()
    for marker in "${markers[@]}"; do
      grep -qF -- "$marker" <<<"$logged" || missing+=("the app did not log: $marker")
    done
    (($(frames_logged) > $1)) || missing+=("the app did not draw again")
    windows=$(device shell dumpsys window windows)
    layers=$(device shell dumpsys SurfaceFlinger --list)
    if grep -qF "Splash Screen $package" <<<"$windows" || grep -qF starting_reveal <<<"$layers"; then
      missing+=("the system did not remove the splash screen")
    fi
    ((${#missing[@]} == 0)) && return
    sleep 2
  done
  printf 'error: %s\n' "${missing[@]}" >&2
  fail "gave up waiting for the app"
}

check_screen() {
  # The raw screenshot is a header (width, height, format, and on newer systems the colour space) and RGBA pixels.
  device exec-out screencap >"${TMPDIR:-/tmp}/jai-screen.raw"
  python3 -I - "${TMPDIR:-/tmp}/jai-screen.raw" <<'PY' || fail "the screenshot is not the app's"
import struct, sys

data = open(sys.argv[1], "rb").read()
width, height, _ = struct.unpack_from("<III", data)
header = len(data) - width * height * 4
if header not in (12, 16):
    sys.exit(f"error: the screenshot is {len(data)} bytes, not a {width}x{height} RGBA image")
pixels = memoryview(data)[header:]
red = other = 0
for offset in range(0, len(pixels), 4 * 97):
    r, g, b = pixels[offset], pixels[offset + 1], pixels[offset + 2]
    if r > 60 and r > 3 * g and r > 3 * b:
        red += 1
    else:
        other += 1
share = red / (red + other)
print(f"{share:.0%} of the sampled pixels are red")
if share < 0.5:
    sys.exit("error: the app's window is not on screen (expected it to be mostly red)")
PY
}

wait_for_app 0
echo "ok: the app logged every line it should"
check_screen
echo "ok: the app drew to the screen"

frames=$(frames_logged)
font_scale=$(device shell settings get system font_scale | tr -d '\r')
[[ $font_scale == null ]] && font_scale=1.0
new_scale=1.3
[[ $font_scale == "$new_scale" ]] && new_scale=1.15
device shell settings put system font_scale "$new_scale"
wait_for_app "$frames"
check_screen
echo "ok: the app drew again in a new activity"
