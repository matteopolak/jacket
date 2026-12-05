// Writes a Gradle project for `config` into `config.project_path`.
//
// Creates the Gradle build files, `gradle.properties`, the wrapper properties and
// `app/src/main/AndroidManifest.xml`, which is `config.android_manifest` when set and a generated
// native-activity manifest otherwise. Does not write the Gradle wrapper scripts. Values from `config` are
// escaped for their file. With `recreate_existing_files` false the call returns `false` when
// `app/build.gradle` already exists. Also returns `false` when `project_path` is empty or a file cannot be
// written.
// Sources: [@lalishansh/gpu-rhi, build.jai:450], [@dstasio/vulkan_sandbox, build.jai:77]
generate_android_project :: (using config: Android_Project_Config, recreate_existing_files := true) -> bool {
    return android_project_generate(config, recreate_existing_files);
}

#load "android-project.jai";
