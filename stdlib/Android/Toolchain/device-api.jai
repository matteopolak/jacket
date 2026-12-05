// Picks the device that later `adb` calls target, at compile time.
//
// Logs an error and returns without selecting when `adb` is not installed, no ready device is attached, or
// several are ready and none matches. A device whose serial equals `adb_device_serial` wins; otherwise one
// whose model is `preferred_model_name` (the last match); otherwise the only ready device. The choice is
// stored in `adb_device_serial`. `required_reason` completes the error messages.
// Sources: [@lalishansh/gpu-rhi, build.jai:433]
android_check_for_adb_and_select_device :: (required_reason := "by metaprogram", preferred_model_name := "") #compile_time {
    installed := Tc_is_adb_installed();
    if !installed {
        log_error("ADB is required % but was not found\n", required_reason);
        return;
    }

    success, devices := Tc_adb_devices(true);
    if !success || devices.count == 0 {
        log_error("No ready Android device is available %\n", required_reason);
        return;
    }

    selected := -1;

    for device, index: devices {
        if Tc_adb_device_serial.count > 0 && device.serial == Tc_adb_device_serial {
            selected = index;
            break;
        }

        if preferred_model_name.count > 0 && device.model_name == preferred_model_name selected = index;
    }

    if selected < 0 && devices.count == 1 selected = 0;

    if selected < 0 {
        log_error("Multiple Android devices are ready; set a serial or preferred model\n");
        return;
    }

    android_device_retain_serial(devices[selected].serial);
}

// Installs the APK at `apk_path` with `adb install`; returns `true` on success.
//
// - reinstall_keeping_data: passes `-r`.
// - allow_test_apk: passes `-t`.
// - allow_version_code_downgrade: passes `-d`.
// - uninstall_and_retry_on_key_mismatch: when the install fails with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`,
//   reads the package name from the APK's manifest, uninstalls that package (deleting its data) and installs
//   again.
// - log_errors: logs a failed `adb` command.
// Sources: [@lalishansh/gpu-rhi, build.jai:546]
adb_install :: (apk_path: string, reinstall_keeping_data := false, allow_test_apk := false, allow_version_code_downgrade := false, uninstall_and_retry_on_key_mismatch := true, log_errors := true) -> bool {
    arguments: [..] string;

    defer array_free(arguments);
    array_add(*arguments, "install");
    if reinstall_keeping_data array_add(*arguments, "-r");
    if allow_test_apk array_add(*arguments, "-t");
    if allow_version_code_downgrade array_add(*arguments, "-d");

    array_add(*arguments, apk_path);
    success, output, errors := adb(..arguments, log_adb_command_errors = log_errors);

    defer free(output);
    defer free(errors);
    if success return true;
    if !uninstall_and_retry_on_key_mismatch || (!Android_Device_Strings.contains(output, "INSTALL_FAILED_UPDATE_INCOMPATIBLE") && !Android_Device_Strings.contains(errors, "INSTALL_FAILED_UPDATE_INCOMPATIBLE")) return false;

    read_ok, manifest := Tc_read_binary_manifest_from_apk(apk_path);
    if !read_ok return false;

    defer Tc_deinit(*manifest);
    package := android_device_manifest_package(manifest);
    if package.count == 0 || !Tc_adb_uninstall(package) return false;

    retried, retry_output, retry_errors := adb(..arguments, log_adb_command_errors = log_errors);

    defer free(retry_output);
    defer free(retry_errors);

    return retried;
}

#scope_file
#import "Basic";
Android_Device_Strings :: #import "String";
#load "android-device.jai";

#scope_file
#import "internal/android-toolchain";
