// `resolve_places` rules, and the places that exist on this machine.
#import "Basic";
F :: #import "Extensions/File";

rules_follow_the_platform :: () {
    #if OS == .LINUX {
        assert(F.resolve_places(.HOME, "/home/ann", "", "") == "/home/ann");
        assert(F.resolve_places(.CONFIG, "/home/ann", "", "") == "/home/ann/.config");
        assert(F.resolve_places(.CONFIG, "/home/ann", "", "/etc/xdg") == "/etc/xdg");
        assert(F.resolve_places(.CONFIG, "/home/ann", "", "relative/path") == "/home/ann/.config");
        assert(F.resolve_places(.CACHE, "/home/ann", "", "") == "/home/ann/.cache");
        assert(F.resolve_places(.CACHE, "/home/ann", "", "/var/c") == "/var/c");
        assert(F.resolve_places(.CONFIG, "", "", "") == "");
        assert(F.resolve_places(.CACHE, "", "", "/var/c") == "");
    }

    #if OS == .MACOS {
        assert(F.resolve_places(.CONFIG, "/Users/ann", "", "") == "/Users/ann/Library/Application Support");
        assert(F.resolve_places(.CACHE, "/Users/ann", "", "") == "/Users/ann/Library/Caches");
    }

    #if OS == .WINDOWS {
        assert(F.resolve_places(.CONFIG, "C:/Users/ann", "C:/Users/ann/AppData/Roaming", "") == "C:/Users/ann/AppData/Roaming");
        assert(F.resolve_places(.CACHE, "C:/Users/ann", "C:/Users/ann/AppData/Local", "") == "C:/Users/ann/AppData/Local");
    }
}

#if OS != .WASM {
    this_machine :: () {
        assert(F.executable_path().count > 0);
        home := F.home_directory();
        assert(F.config_directory().count == 0 || home.count > 0 || OS == .WINDOWS);
        assert(F.cache_directory().count == 0 || home.count > 0 || OS == .WINDOWS);
    }
}

main :: () {
    rules_follow_the_platform();
    #if OS != .WASM this_machine();
    print("ok\n");
}

//= stdout
//| ok
