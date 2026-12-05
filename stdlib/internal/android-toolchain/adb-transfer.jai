#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Uninstalls `package_name` from the device, deleting its data; returns `true` when `adb` succeeds.
Tc_adb_uninstall :: (package_name: string) -> bool {
    success, output, errors := adb("uninstall", package_name);
    defer free(output);
    defer free(errors);
    return success;
}
