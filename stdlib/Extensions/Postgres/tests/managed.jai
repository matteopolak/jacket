// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Managed PostgreSQL. The pure logic (platform choice, cache paths, the checksum table) always
// runs; with JAI_PG_TEST_MANAGED=1 it also downloads the pinned release into a temporary cache,
// starts a server, queries it, stops it, and starts it again on the same data folder.
#import "Basic";
#import "String";
#import "Extensions/System";
Files :: #import "Extensions/File";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

main :: () {
    test_logic();
    test_project_settings();
    test_lock();

    #if OS != .WINDOWS test_socket_is_private();

    if environment_variable("JAI_PG_TEST_MANAGED") == "1" {
        Io.io_run(() {
            test_real();
        });
    }

    print("ok\n");
}

test_logic :: () {
    assert(Pg.managed_triple_for(.MACOS, true, false) == "aarch64-apple-darwin");
    assert(Pg.managed_triple_for(.MACOS, false, false) == "x86_64-apple-darwin");
    assert(Pg.managed_triple_for(.LINUX, false, false) == "x86_64-unknown-linux-gnu");
    assert(Pg.managed_triple_for(.LINUX, true, true) == "aarch64-unknown-linux-musl");
    assert(Pg.managed_triple_for(.WINDOWS, false, true) == "x86_64-pc-windows-msvc");

    // Every platform the triple function can name has a pinned checksum, 64 hex digits long.
    for os: Pg.Managed_Os.[.MACOS, .LINUX, .WINDOWS] {
        for arm: bool.[false, true] {
            for musl: bool.[false, true] {
                triple := Pg.managed_triple_for(os, arm, musl);
                sum := Pg.managed_checksum(Pg.MANAGED_VERSION, triple);
                assert(sum.count == 64, "no checksum for %", triple);
            }
        }
    }

    here := Pg.managed_triple();

    assert(here != "", "no release for this platform");
    assert(Pg.managed_checksum(Pg.MANAGED_VERSION, here).count == 64);
    assert(Pg.managed_checksum("1.0.0", here) == "");
    cache := Pg.managed_cache_dir();

    assert(cache != "" && cache.count > "jacket/postgres".count && ends_with(cache, "jacket/postgres"));
}

// The keys are the ones `jacket` documents for `[postgres]` in jacket.toml.
test_project_settings :: () {
    root, failure := Files.make_temp_dir("pg-settings-");

    assert(!Files.failed(failure));
    defer Files.remove_temp_dir(*root);

    toml := "[postgres]\nmanaged = true\nmanaged-version = \"16.15.1\"\n";

    assert(!Files.failed(Files.write_text(Files.join(root.path, "jacket.toml"), toml)));

    managed, version := Pg.project_managed_settings(root.path);

    assert(managed == 1);
    assert(version == "16.15.1", "managed-version not read: '%'", version);
}

// A start that fails still takes the lock and gives it back: the same data folder can be tried again at once.
test_lock :: () {
    folder, made := Files.make_temp_dir("jai-pg-managed-lock-");

    assert(!Files.failed(made));
    defer Files.remove_temp_dir(*folder);

    settings: Pg.Managed_Settings;

    settings.version = "1.0.0";
    settings.cache_dir = folder.path;
    settings.data_dir = Files.join(folder.path, "data");

    for 0..2 {
        error := Pg.prepare_managed(settings);

        assert(contains(error, "no pinned checksum"), "prepare %: %", it, error);
        assert(Files.is_file(Files.join(folder.path, "data.lock")));
    }

    // Another stream of the same file cannot take the lock while a start holds it, and can once the start is over.
    file, opened := Files.open(Files.join(folder.path, "data.lock"), .APPEND);

    assert(!Files.failed(opened));

    got, failure := Files.try_lock(*file);

    assert(!Files.failed(failure) && got);
    assert(!Files.failed(Files.close(*file)));
}

test_real :: () {
    root := tprint("%/jacket-managed-test-%", get_working_directory(), to_nanoseconds(current_time_consensus()));
    settings: Pg.Managed_Settings;
    settings.cache_dir = tprint("%/cache", root);
    settings.data_dir = tprint("%/data", root);
    settings.port = 54339;

    #if OS == .WINDOWS restrict_to_administrators(root);

    started := current_time_monotonic();

    server, error := Pg.start_managed(settings);

    assert(error == "", "start: %", error);
    print("first start: % ms\n", to_milliseconds(current_time_monotonic() - started));
    assert(server.started_here);
    check_server(server);

    // A second start finds the running server and reuses it.
    again, error2 := Pg.start_managed(settings);

    assert(error2 == "", "reuse: %", error2);
    assert(!again.started_here && again.port == server.port);
    assert(Pg.stop_managed(*again) == "");
    check_server(again);

    stop_error := Pg.stop_managed(*server);

    assert(stop_error == "", "stop: %", stop_error);

    // Stopped: the next start reuses the data folder and the downloaded binaries.
    started = current_time_monotonic();
    third, error3 := Pg.start_managed(settings);

    assert(error3 == "", "restart: %", error3);
    print("restart: % ms\n", to_milliseconds(current_time_monotonic() - started));
    assert(third.started_here);
    check_server(third);
    assert(Pg.stop_managed(*third) == "");

    // The mismatching-checksum path: an unknown version has no pin.
    unknown := settings;
    unknown.version = "1.0.0";
    _, bad := Pg.ensure_binaries(unknown);

    assert(bad != "");

    assert(!Files.failed(Files.remove_tree(root)));
}

// When the test runs elevated, its folder admits only Administrators and SYSTEM, as a folder an administrator made
// can: `initdb` gives that group up, so it works only if managed mode gives the user rights of their own.
restrict_to_administrators :: (folder: string) {
    system := environment_variable("SystemRoot");
    groups := run(sprint("%/System32/whoami.exe", system), "/groups");

    defer free_run(*groups);

    assert(succeeded(groups), "whoami: %", groups.err);

    if !contains(groups.out, "S-1-16-12288") return; // not elevated: nothing to lose

    assert(!Files.failed(Files.make_dir(folder)));

    native := copy_string(folder,, temp);

    for *native if it.* == #char "/" it.* = #char "\\";

    result := run(sprint("%/System32/icacls.exe", system), native, "/inheritance:r", "/grant", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "/q");

    defer free_run(*result);

    assert(succeeded(result), "icacls: % %", result.out, result.err);
}

check_server :: (server: Pg.Managed_Server) {
    db, pg_error := Pg.connect(server.config);

    assert(pg_error.kind == .NONE, "connect: %", Pg.error_text(pg_error));
    defer Pg.close(db);

    result, query_error := Pg.query_dynamic(db, "select version(), current_setting('fsync')");

    assert(query_error.kind == .NONE, "query: %", Pg.error_text(query_error));
    defer Pg.free(*result);

    version := Pg.get(*result, 0, 0, string);

    assert(begins_with(version, "PostgreSQL 17."), "version: %", version);
    assert(Pg.get(*result, 0, 1, string) == "off");
}

//= stdout
//| ok
//= stderr

#if OS != .WINDOWS {
    // Trust authentication lets whoever reaches the socket in as superuser, so the socket and the folder managed mode
    // picks for it are this user's alone. Stand-ins for the server's programs keep this offline.
    test_socket_is_private :: () {
        temporary, made := Files.make_temp_dir("jacket-managed-socket-");

        assert(!Files.failed(made));

        root := temporary.path;

        defer Files.remove_tree(root);

        bin := tprint("%/cache/%-%/bin", root, Pg.MANAGED_VERSION, Pg.managed_triple());

        assert(!Files.failed(Files.make_dir(bin, parents = true)));

        script := "#!/bin/sh\ncase \"$(basename \"$0\") $1\" in\n  \"pg_ctl status\") exit 3;;\n  initdb*) mkdir -p \"$2\"; echo 16 > \"$2/PG_VERSION\"; : > \"$2/postgresql.conf\";;\nesac\nexit 0\n";

        for string.["initdb", "pg_ctl", "postgres"] {
            path := tprint("%/%", bin, it);

            assert(!Files.failed(Files.write_text(path, script)));
            assert(!Files.failed(Files.set_permissions(path, 0x1ED)));
        }

        settings: Pg.Managed_Settings;

        settings.cache_dir = tprint("%/cache", root);
        // Too long a path for the socket to go inside it, so it goes under /tmp.
        settings.data_dir = tprint("%/a-project-folder-with-a-name-long-enough-that-its-socket-goes-elsewhere/data", root);

        server, error := Pg.start_managed(settings);

        assert(!error, "%", error);
        assert(begins_with(server.socket_dir, "/tmp/jacket-pg-"), "%", server.socket_dir);

        defer Files.remove_tree(server.socket_dir);

        check_private(server.socket_dir);

        conf, _ := Files.read_text(tprint("%/jacket.conf", settings.data_dir));

        assert(contains(conf, "unix_socket_permissions = 0700"), "%", conf);

        // A folder left open to others is closed again.
        assert(!Files.failed(Files.set_permissions(server.socket_dir, 0x1FF)));

        _, error = Pg.start_managed(settings);

        assert(!error, "%", error);
        check_private(server.socket_dir);

        // A link in its place is somebody else's doing.
        assert(!Files.failed(Files.remove_tree(server.socket_dir)));
        assert(!Files.failed(Files.make_link(server.socket_dir, root)));

        _, error = Pg.start_managed(settings);

        assert(contains(error, "socket folder"), "a link was accepted: '%'", error);
        Files.erase(server.socket_dir);
    }

    check_private :: (folder: string) {
        info, failure := Files.stat(folder, follow_links = false);

        assert(!Files.failed(failure) && info.permissions == 0x1C0, "% has mode %", folder, formatInt(info.permissions, base = 8));
    }
}
