#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Removes `package_name` and its data from the device. Returns `true` when `adb` succeeds.
adb_remove_package :: (package_name: string) -> bool {
    success, output, errors := adb("uninstall", package_name);
    defer free(output);
    defer free(errors);
    return success;
}
