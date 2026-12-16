#!/usr/bin/env bash
# Boot an x86-64 Android emulator, install the hello sample's APK, start it, and wait for the
# line it logs. Needs ANDROID_HOME and an APK path; run it on a host with KVM.
#   tools/ci/android_emulator_smoke.sh target/out/android/debug/hello.apk
set -euo pipefail

apk=${1:?usage: android_emulator_smoke.sh APK}
sdk=${ANDROID_HOME:?set ANDROID_HOME to the Android SDK}
api=34
image="system-images;android-$api;default;x86_64"
marker=JAI_ANDROID_HELLO
path=$sdk/cmdline-tools/latest/bin:$sdk/emulator:$sdk/platform-tools:$PATH
export PATH=$path

if [[ ! -e /dev/kvm ]]; then
  echo "error: /dev/kvm is missing; the x86-64 emulator needs hardware acceleration" >&2
  exit 1
fi

if ! command -v sdkmanager >/dev/null; then
  echo "error: sdkmanager not found under $sdk/cmdline-tools; install the SDK command-line tools" >&2
  exit 1
fi

yes | sdkmanager --licenses >/dev/null || true
sdkmanager "emulator" "$image" >/dev/null
echo no | avdmanager create avd --force --name jai-smoke --package "$image" --device pixel_5

emulator -avd jai-smoke -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect \
  >/tmp/emulator.log 2>&1 &
emulator_pid=$!
trap 'kill "$emulator_pid" 2>/dev/null || true' EXIT

adb wait-for-device
until [[ "$(adb shell getprop sys.boot_completed | tr -d '\r')" == 1 ]]; do sleep 2; done

adb logcat -c
adb install -r "$apk"
package=$(aapt2 dump packagename "$apk" 2>/dev/null || true)
package=${package:-dev.jacket.hello}
adb shell am start -n "$package/android.app.NativeActivity"

for _ in $(seq 1 60); do
  if adb logcat -d -s jai | grep -q "$marker"; then
    echo "ok: the app logged $marker"
    exit 0
  fi
  sleep 1
done

echo "error: the app did not log $marker within a minute" >&2
adb logcat -d | tail -50 >&2
exit 1
