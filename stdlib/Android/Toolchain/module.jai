// Builds Android apps, installs them on a device and inspects or signs APK files.
//
// - Projects: [generate_android_project] writes a Gradle project and [write_binary_app_manifest_to_file]
//   writes the binary manifest, both from an [Android_Project_Config].
// - Builds: [android_generate_apk] makes an APK with Gradle or the SDK command-line tools, as chosen by
//   [Android_Build_Options]. The NDK is located with [android_find_ndk_path].
// - Devices: [adb], [adb_install], [adb_push] and [android_copy_file_to_device] run `adb` from the SDK found by
//   [is_adb_installed]; `adb_device_serial` selects the device.
// - Files: [read_binary_manifest_from_apk] reads a manifest out of an APK.
//
// Module parameters: `SDK_LEVEL` (default 34) is the default target API level and `ENABLE_ARM_LSE` (default
// true) lets the compiler assume the ARM LSE atomics.
//
// Tools are found through `ANDROID_HOME` and its older names, `JAVA_HOME` and the NDK variables, and are run as
// child processes. Strings and arrays that a procedure returns are owned by the caller unless its docs say
// they point into temporary storage. Most malformed-input failures log an error and also fail an assertion.

#module_parameters(
    // The Android API level to build against and target.
    SDK_LEVEL := 34,
    // Targets arm64 CPUs with the LSE atomic instructions.
    ENABLE_ARM_LSE := true
);

// Is the Android API level the module targets by default; the value of the `SDK_LEVEL` module parameter.
// Sources: [@orangelightning219/jai-modules, extended_freetype/generate.jai:221], [@bsalmon842/bs_modules, VMA/generate.jai:54], [@apilatosba/nvidia_sadeg, modules/Vulkan_Memory_Allocator/generate.jai:54]
ANDROID_SDK_LEVEL :: SDK_LEVEL;

#load "project-types.jai";
#load "project-api.jai";
#load "manifest-types.jai";
#load "manifest-api.jai";
#load "sdk-api.jai";
#load "helper-api.jai";
#load "device-api.jai";
#load "gradle-api.jai";
#load "project-build-types.jai";
#load "build-api.jai";
#load "loader-api.jai";

#load "abi-names.jai";

// Returns the 20-byte SHA-1 digest of a string.
sha1 :: (s: string) -> [20] u8 {
    return Digests.sha1(s);
}

// Returns the 32-byte SHA-256 digest of a string.
sha256 :: (s: string) -> [32] u8 {
    return Digests.sha256(s);
}

#load "signing-model.jai";
#load "direct-key.jai";
#load "tool-password.jai";
#load "jks-generation.jai";
#load "format-helpers.jai";

#load "asn1-extension.jai";
#load "adb-types.jai";
#load "adb-process.jai";
#load "adb-transfer.jai";
#load "adb-apps.jai";
#load "java-discovery.jai";
#load "sdk-discovery.jai";
#load "config-flags.jai";
#load "x509-structure.jai";
#load "android-zip-wire.jai";
#load "android-zip-records.jai";
#load "android-zip-writer.jai";
#load "android-apk.jai";

#load "crypto-provider.jai";
#load "jks-reader.jai";
#load "jks-decryption.jai";
#load "apk-signing-model.jai";
#load "apk-signing-framing.jai";
#load "apk-signing-digest.jai";
#load "apk-signing-assembly.jai";
#load "apk-signing-orchestration.jai";

#scope_file
Digests :: #import "internal/crypto/sha";
