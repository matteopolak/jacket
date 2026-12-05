// The binary manifest written for a project reads back with the package, the permissions and the activity it was given.
#import "Basic";
AT :: #import "Android/Toolchain";
T :: #import "internal/android-toolchain";

main :: () {
    config: AT.Android_Project_Config;
    config.app_id = "org.example.probe";
    config.permissions = .["android.permission.INTERNET"];

    ok, bytes := T.write_binary_app_manifest_to_memory(config);

    assert(ok);
    defer free(bytes);

    read_ok, manifest := T.read_binary_manifest_from_memory(bytes);

    assert(read_ok);
    defer T.Tc_deinit(*manifest);

    print("elements %, namespace %\n", manifest.elements.count, manifest.android_namespace.uri);
    assert(manifest.android_namespace.uri == T.ANDROID_NAMESPACE_URI);

    found_manifest, found_permission, found_activity: bool;

    for manifest.elements {
        if it.kind != .START continue;
        if it.name == "manifest" found_manifest = true;
        if it.name == "uses-permission" found_permission = true;
        if it.name == "activity" found_activity = true;
    }

    assert(found_manifest && found_permission && found_activity);

    package_seen := false;
    for manifest.string_pool if it == "org.example.probe" package_seen = true;

    assert(package_seen);
    print("ok\n");
}
