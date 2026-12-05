// A framework theme for the generated app. A value is the low 16 bits of the theme's `android.R.style`
// resource id (`0x0103xxxx`).
Android_Default_Theme :: enum u16 {
    Theme :: 0x0005;
    Theme_NoTitleBar :: 0x0006;
    Theme_NoTitleBar_Fullscreen :: 0x0007;
    Theme_Black :: 0x0008;
    Theme_Black_NoTitleBar :: 0x0009;
    Theme_Black_NoTitleBar_Fullscreen :: 0x000a;
    Theme_Dialog :: 0x000b;
    Theme_Light :: 0x000c;
    Theme_Light_NoTitleBar :: 0x000d;
    Theme_Light_NoTitleBar_Fullscreen :: 0x000e;
    Theme_Translucent :: 0x000f;
    Theme_Translucent_NoTitleBar :: 0x0010;
    Theme_Translucent_NoTitleBar_Fullscreen :: 0x0011;
}

// The settings of an app, used to write its Gradle project and its manifest.
// Sources: [@creikey/fastcord, build.jai:322], [@lalishansh/gpu-rhi, build.jai:443], [@dstasio/vulkan_sandbox, build.jai:70]
Android_Project_Config :: struct {
    // A `<uses-feature>` entry.
    Feature :: struct {
        name: string;
        required: bool;
    }

    // A `<meta-data>` entry of the application.
    Meta_Data_Item :: struct {
        name: string;
        value: string;
    }

    // Folder the Gradle project is written to.
    project_path: string;

    app_name := "Native App";
    // The package name.
    app_id := "com.example.nativeapp";
    version_code := 1;
    version_name := "1.0";
    min_sdk_level := 24;
    target_sdk_level := ANDROID_SDK_LEVEL;
    // The native library the activity loads, without `lib` or `.so`.
    lib_name := "main";

    permissions: [] string;
    features: [] Feature;
    application_meta_data: [] Meta_Data_Item;

    theme := Android_Default_Theme.Theme_Black_NoTitleBar;
    screen_orientation := Tc_Android_Screen_Orientation.UNSPECIFIED;
    // Marks the app as VR-only.
    vr: bool;
    quest_enable_passthrough_splash: bool;

    // A complete manifest to use instead of the generated one. Text for the Gradle project, binary for the APK.
    android_manifest: string;

    android_gradle_plugin_version := "8.2.0";
    gradle_version := "8.2";
}

#scope_file
#import "internal/android-toolchain";
