// Builds and signs Android apps and installs them on a device.
//
// - Projects: [generate_android_project] writes a Gradle project from an [Android_Project_Config].
// - Builds: [android_generate_apk] makes an APK with Gradle or the SDK command-line tools, as chosen by
//   [Android_Build_Options]. The NDK is located with [android_find_ndk_path].
// - Devices: [adb], [adb_install] and [adb_push] run `adb` from the SDK.
//
// Format sources: [@spec-android-r-style]
//
// Program parameters, one setting for the whole program (`#import "Android/Toolchain"()(SDK_LEVEL = 33)`):
// `SDK_LEVEL` (default 34) is the default target API level and `ENABLE_ARM_LSE` (default true) lets the compiler
// assume the ARM LSE atomics.
//
// Tools are found through `ANDROID_HOME` and its older names, `JAVA_HOME` and the NDK variables, and are run as
// child processes. Strings and arrays that a procedure returns are owned by the caller unless its docs say
// they point into temporary storage. Most malformed-input failures log an error and also fail an assertion.

#module_parameters()(
    // The Android API level to build against and target.
    SDK_LEVEL := 34,
    // Targets arm64 CPUs with the LSE atomic instructions.
    ENABLE_ARM_LSE := true
);

// Is the Android API level the module targets by default; the value of the `SDK_LEVEL` program parameter.
// Sources: [@orangelightning219/jai-modules, extended_freetype/generate.jai:221], [@bsalmon842/bs_modules, VMA/generate.jai:54], [@apilatosba/nvidia_sadeg, modules/Vulkan_Memory_Allocator/generate.jai:54]
ANDROID_SDK_LEVEL :: SDK_LEVEL;

#load "project-types.jai";
#load "project-api.jai";
#load "sdk-api.jai";
#load "device-api.jai";
#load "gradle-api.jai";
#load "project-build-types.jai";
#load "build-api.jai";

#load "abi-names.jai";

#load "adb-process.jai";
#load "adb-transfer.jai";
#load "java-discovery.jai";
#load "sdk-discovery.jai";
#load "android-zip-wire.jai";

#scope_file
