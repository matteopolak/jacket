// test: only(.MACOS)
// plist_start, plist_write_key_value and plist_end feed the two-argument create_app_bundle; codesign signs the bundle
// ad hoc and create_dmg packs it into a disk image.
#import "Basic";
F :: #import "File";
S :: #import "String";
P :: #import "Process";
M :: #import "MacOS_Bundler";
#import "Extensions/System";

command :: (args: ..string) {
    status := P.run_command(..args);
    assert(status.type == .EXITED && status.exit_code == 0);
}

main :: () {
    root := output_path("macos-bundler/distribution");

    command("/bin/rm", "-rf", root);
    command("/bin/mkdir", "-p", root);
    command("/bin/cp", "/usr/bin/true", sprint("%/prog", root));

    previous := get_working_directory();

    defer set_working_directory(previous);
    set_working_directory(root);

    M.plist_start("com.example.demo", "prog", "1.2.0");
    assert(M.plist_write_key_value("LSBackgroundOnly", true));
    assert(M.plist_write_key_value("LSMinimumSystemVersion", "13.0"));
    M.plist_end();
    assert(!M.plist_write_key_value("Late", true));

    app, resources := M.create_app_bundle("demo", "prog");

    assert(app == "demo.app");
    assert(resources == "demo.app/Contents/Resources");

    plist, ok := F.read_entire_file("demo.app/Contents/Info.plist");

    assert(ok);

    for key: string.["CFBundleIdentifier", "com.example.demo", "CFBundleExecutable", "CFBundleVersion", "1.2.0", "CFBundlePackageType", "APPL", "LSBackgroundOnly", "<true/>", "13.0"] {
        assert(S.contains(plist, key));
    }

    assert(M.codesign("demo.app", "-"));
    command("/usr/bin/codesign", "--verify", "demo.app");
    assert(M.create_dmg("demo", "demo.app"));
    command("/bin/test", "-s", "demo.dmg");

    // Without a finished plist the bundle gets a default one.
    other, _ := M.create_app_bundle("plain", "prog");
    plain, plain_ok := F.read_entire_file("plain.app/Contents/Info.plist");

    assert(plain_ok && S.contains(plain, "CFBundleExecutable") && !S.contains(plain, "LSBackgroundOnly"));
    print("ok %\n", other);
}

// Cites: [@asmvik/spaced, build.jai:86], [@colinbellino/chess-jai, first.jai:81]
//= stdout
//| ok plain.app
