// The target triple and NDK folders a build for Android hands to clang: the procedures of
// [Android/Toolchain] that public code imports under this name.

get_android_target_triple :: Android_Toolchain.get_android_target_triple;

get_ndk_paths :: Android_Toolchain.get_ndk_paths;

ANDROID_SDK_LEVEL :: Android_Toolchain.ANDROID_SDK_LEVEL;

#scope_file
Android_Toolchain :: #import "Android/Toolchain";
