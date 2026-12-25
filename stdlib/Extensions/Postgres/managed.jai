#scope_module
// Managed PostgreSQL: downloads pinned server binaries once, keeps a throwaway cluster, starts it
// on a Unix socket (TCP on localhost for Windows) and hands back a `Config`. See
// docs/postgres/managed.md.
//
// ```jai,ignore
// settings: Pg.Managed_Settings;
// server, error := Pg.start_managed(settings);
// if error { print("%\n", error); return; }
// defer Pg.stop_managed(*server);
// db, pg_error := Pg.connect(server.config); // inside Io.io_run
// ```
//
// Nothing here talks to the server, so none of it needs a fiber. The calls block while they
// download, unpack and wait for the server.

// The default release. `Managed_Settings.version` may name any other release the checksum table
// below pins: the latest of each supported major version (15, 16, 17 and 18).
MANAGED_VERSION :: "17.11.1";

// Where and which PostgreSQL release managed mode runs. The zero value uses the defaults below.
Managed_Settings :: struct {
    // Which release to use; it needs an entry in `MANAGED_ARCHIVES`.
    version := MANAGED_VERSION;
    // Where the downloaded binaries live. Empty: `managed_cache_dir()`.
    cache_dir: string;
    // The cluster's folder. Empty: `<cache_dir>/cluster-<major version>`.
    data_dir: string;
    // Where the Unix socket goes (ignored on Windows). Empty: `<data_dir>/sock`, or a short
    // folder under /tmp when that path is too long for a socket.
    socket_dir: string;
    // 0: 5432 for a Unix socket (it only names the socket file), a free-looking port on Windows.
    port: u16;
    // Seconds `pg_ctl` waits for the server to start or stop.
    timeout_seconds := 60;
    // Lines appended to the managed settings file, e.g. "max_connections = 50".
    extra_conf: string;
}

// The settings the compile-time describe service uses: the defaults, with `JACKET_PG_MANAGED_VERSION`
// (a pinned release such as "16.15.1") and `JACKET_PG_MANAGED_CACHE` (the cache folder) applied.
// Managed mode as the project's jacket.toml sets it, under `[postgres]`: `managed = true` turns it
// on (-1 when the file or key is missing) and `managed-version = "16.15.1"` picks a release.
// JACKET_PG_MANAGED and JACKET_PG_MANAGED_VERSION win over both.
project_managed_settings :: (root: string) -> managed: s64, version: string {
    path := Files.join(root, "jacket.toml");
    if !Files.exists(path) return -1, "";

    text, failure := Files.read_text(path,, temp);
    if Files.failed(failure) return -1, "";

    managed := -1;
    version := "";
    in_section := false;

    for line: split(text, "\n",, temp) {
        trimmed := trim(line);
        hash := find_index_from_left(trimmed, #char "#");

        if hash >= 0 && !contains(slice(trimmed, 0, hash), "\"") trimmed = trim(slice(trimmed, 0, hash));
        if !trimmed continue;

        if trimmed[0] == #char "[" {
            in_section = trimmed == "[postgres]";
            continue;
        }

        if !in_section continue;

        equals := find_index_from_left(trimmed, #char "=");
        if equals < 0 continue;

        key := trim(slice(trimmed, 0, equals));
        value := trim(advance(trimmed, equals + 1));

        if key == "managed" {
            if value == "true" managed = 1;
            else if value == "false" managed = 0;
        } else if key == "managed-version" && value.count >= 2 && value[0] == #char "\"" && value[value.count - 1] == #char "\"" {
            version = copy_string(slice(value, 1, value.count - 2),, temp);
        }
    }

    return managed, version;
}

// The settings for the project at `root`: the environment, then its jacket.toml.
managed_settings_for :: (root: string) -> Managed_Settings {
    settings := managed_settings_from_environment();

    if !environment_variable("JACKET_PG_MANAGED_VERSION") {
        _, version := project_managed_settings(root);
        if version settings.version = version;
    }

    return settings;
}

// The managed-mode settings that `JACKET_PG_MANAGED_VERSION` and `JACKET_PG_MANAGED_CACHE` set;
// the rest stay at their defaults.
managed_settings_from_environment :: () -> Managed_Settings {
    settings: Managed_Settings;

    version := environment_variable("JACKET_PG_MANAGED_VERSION");

    if version settings.version = version;

    settings.cache_dir = environment_variable("JACKET_PG_MANAGED_CACHE");

    return settings;
}

// A running managed server and how to connect to it.
Managed_Server :: struct {
    config: Config; // connect with this; user `postgres`, database `postgres`, no password
    url: string; // the same as a `postgresql://` URL
    bin_dir: string;
    data_dir: string;
    socket_dir: string; // empty on Windows
    port: u16;
    started_here: bool; // false: a server was already running on `data_dir` and was reused
}

// The operating systems managed mode has PostgreSQL releases for.
Managed_Os :: enum u8 {
    MACOS;
    LINUX;
    WINDOWS;
}

// One PostgreSQL release archive managed mode accepts, by target triple and checksum.
Managed_Archive :: struct {
    version: string;
    triple: string;
    sha256: string; // of the `.tar.gz`, as committed here
}

// SHA-256 of every release archive the managed mode accepts, taken from the release's `.sha256`
// files and cross-checked against the digests GitHub reports for the assets. A download is
// compared with these, never with a checksum fetched next to it.
MANAGED_ARCHIVES :: Managed_Archive.[
    .{ "15.19.1", "aarch64-apple-darwin", "02214be6486ec1be214eae66664f384be218b0893d29a9c151408afe5646a8ab" },
    .{ "15.19.1", "x86_64-apple-darwin", "4e8149811d40eb09fdbcef532d1fea177b2b267132a188450af0139969bc96f0" },
    .{ "15.19.1", "aarch64-unknown-linux-gnu", "d38b8cfd65e02fd6f08b2368b2d607c70d0d0527b1ca12baeee780cc2a947b07" },
    .{ "15.19.1", "x86_64-unknown-linux-gnu", "f34ebfdbff9029f47011709fe8ef68d4a65ea5caadfd065e68a1161e2a021565" },
    .{ "15.19.1", "aarch64-unknown-linux-musl", "6948dd84286157fbee74c6b4c6980a52a6716ab0461403d4735d96f094fb86ec" },
    .{ "15.19.1", "x86_64-unknown-linux-musl", "b0844ce1e1a6ad00222d586a5c3e8ba22fce8c32d6319f5948f7aaa67a1a08ff" },
    .{ "15.19.1", "x86_64-pc-windows-msvc", "7f2c068b3e7c55b3df8eed6c3baa5891edbcb6121cf73ba3124cf1d6478f8232" },
    .{ "16.15.1", "aarch64-apple-darwin", "0a70b8a3bbb991b5671dc7678ba9a8cf1a389f2fc595ac4834fb1e29e757b89e" },
    .{ "16.15.1", "x86_64-apple-darwin", "1b10aa67f9c111dd288f96d800c995dc424ab1e474fb8dd60ea6d05edb055f4c" },
    .{ "16.15.1", "aarch64-unknown-linux-gnu", "0a6fdf1639ac702fc8a97cd9e4ffeeea6281cf5c9f614beec3e4687525556bd8" },
    .{ "16.15.1", "x86_64-unknown-linux-gnu", "0c42e7c05f0cb596b82ac07990c96fc261ec2e8106055d557c76442d712dbf74" },
    .{ "16.15.1", "aarch64-unknown-linux-musl", "1d417dd2985bbdf24bde03be6868373c86b2792595ec463e060c3296c88608c4" },
    .{ "16.15.1", "x86_64-unknown-linux-musl", "48d00d5ba39e2ef757db9dbaad53f3e87f05636d4ee345fa68bdf618e28778e4" },
    .{ "16.15.1", "aarch64-pc-windows-msvc", "51862a60500d3826394b8a0df5ec5d14840d180cdf97ea239295031c125d1104" },
    .{ "16.15.1", "x86_64-pc-windows-msvc", "9d617660ac12b599b57481b4b7a3b9658d35fe3ebc2fd72c95ea595d775c95ad" },
    .{ "17.11.1", "aarch64-apple-darwin", "f4b2ff0587d80b6f22bf09ec2d133a3c2949b6423318d3fed0f4ddddddf2f004" },
    .{ "17.11.1", "x86_64-apple-darwin", "edb44b25cf8bffec60fa300fbe100fa4238bf2cab4f4bd98d4b7255c61780df3" },
    .{ "17.11.1", "aarch64-unknown-linux-gnu", "edaab3230a014680ebedd836824962628f66ceabd94c36ba3f953bf9e04dc166" },
    .{ "17.11.1", "x86_64-unknown-linux-gnu", "aa8e2e97574bd789119ac01f1dddcd7a038c84e5c308d7b753018618258f0fbd" },
    .{ "17.11.1", "aarch64-unknown-linux-musl", "1791b7126eafafa519996fcca88f5c4066e659879d73fe7bcceacb994de02776" },
    .{ "17.11.1", "x86_64-unknown-linux-musl", "f554c6a5d232da640ba256ea1a26b8f7dd38621295998268aad3be79e7a60fd0" },
    .{ "17.11.1", "aarch64-pc-windows-msvc", "966a689aa98a3488649b6065d15c2fc635b720c4006ca54542814b5c7499a617" },
    .{ "17.11.1", "x86_64-pc-windows-msvc", "9855f1b2a9acf127e148fbdd929ef118bfe2fc095c9358a7da74bdc02cedfc27" },
    .{ "18.6.1", "aarch64-apple-darwin", "89e91cc80650a43d22c018b95ca356a0c9e15838a1182fed2880bfb5d7d9c9a6" },
    .{ "18.6.1", "x86_64-apple-darwin", "4229812543e19c91864ebdf5d8f78883c5816d51d4cc5d065298260c1f64d37e" },
    .{ "18.6.1", "aarch64-unknown-linux-gnu", "1ab47fa2f06ff70454309ad02e5d89c46488300d43977231481fd6b160b9d556" },
    .{ "18.6.1", "x86_64-unknown-linux-gnu", "e84b02dd8d0ce5879fb697330a789231c8b8f8d958dae3ad4d90fecc710b1315" },
    .{ "18.6.1", "aarch64-unknown-linux-musl", "d33d7d3249d7cf7ae72f35aaa20e46d30bdc1c17f4d102b2b3a39d618848ea8b" },
    .{ "18.6.1", "x86_64-unknown-linux-musl", "80287b4596d427cf8456eb946c44b1607b3d2f0a0ad48ffe26dde0068bee5ff3" },
    .{ "18.6.1", "aarch64-pc-windows-msvc", "29669a4e020f252d8ff7a59e5e5c4632901fcff0e5ee7793f8b011a0e2157f68" },
    .{ "18.6.1", "x86_64-pc-windows-msvc", "0c0c845626ed77c605d716051c9e8df3368d07fbbd9f61ea39a4c5c0536fde7e" },
];

// The port a Unix socket server uses by default (it only names the socket file), and the range
// Windows picks from (the dynamic ports).
MANAGED_SOCKET_PORT :: 5432;
MANAGED_PORT_BASE :: 49152;
MANAGED_PORT_SPAN :: 16000;

// The largest release archive a download may be, in bytes; the archives are tens of megabytes.
MANAGED_DOWNLOAD_LIMIT :: 512 * 1024 * 1024;

MANAGED_RELEASE_URL :: "https://github.com/theseus-rs/postgresql-binaries/releases/download";

// The release's name for a platform, or "" when it publishes nothing for it. `musl` only matters
// on Linux.
managed_triple_for :: (os: Managed_Os, arm64: bool, musl: bool) -> string {
    if os == {
        case .MACOS;
            if arm64 return "aarch64-apple-darwin";

            return "x86_64-apple-darwin";
        case .WINDOWS;
            if arm64 return "aarch64-pc-windows-msvc";

            return "x86_64-pc-windows-msvc";
        case .LINUX;
            if musl {
                if arm64 return "aarch64-unknown-linux-musl";
                return "x86_64-unknown-linux-musl";
            }

            if arm64 return "aarch64-unknown-linux-gnu";

            return "x86_64-unknown-linux-gnu";
    }

    return "";
}

// The triple for the machine this runs on. "" when there is none (an unsupported OS or CPU).
managed_triple :: () -> string {
    #if OS == .MACOS {
        return managed_triple_for(.MACOS, CPU == .ARM64, false);
    } else #if OS == .WINDOWS {
        return managed_triple_for(.WINDOWS, CPU == .ARM64, false);
    } else #if OS == .LINUX {
        musl := Files.exists("/lib/ld-musl-x86_64.so.1") || Files.exists("/lib/ld-musl-aarch64.so.1");
        return managed_triple_for(.LINUX, CPU == .ARM64, musl);
    } else {
        return "";
    }
}

// The pinned SHA-256 for a release and triple, or "".
managed_checksum :: (version: string, triple: string) -> string {
    for MANAGED_ARCHIVES if it.version == version && it.triple == triple return it.sha256;
    return "";
}

// The folder managed mode keeps downloaded releases in: `jacket/postgres` in the user's cache folder (`XDG_CACHE_HOME` or
// `~/.cache` on Linux, `~/Library/Caches` on macOS, `LOCALAPPDATA` on Windows). Empty when the system has no cache folder.
managed_cache_dir :: () -> string {
    cache := Files.cache_directory();
    if !cache return "";

    return Files.join(cache, "jacket", "postgres");
}

// Downloads the release for this machine into the cache unless it is there, and returns its
// `bin` folder. Callers hold the managed-mode lock, so one process at a time unpacks into a new
// folder of its own and renames it into place.
ensure_binaries :: (settings: Managed_Settings) -> bin_dir: string, error: string {
    triple := managed_triple();
    if !triple return "", sprint("no PostgreSQL binaries are published for this platform");

    expected := managed_checksum(settings.version, triple);
    if !expected return "", sprint("no pinned checksum for PostgreSQL % on %; add it to MANAGED_ARCHIVES", settings.version, triple);

    cache := settings.cache_dir;
    if !cache cache = managed_cache_dir();
    if !cache return "", sprint("cannot find a cache folder: set Managed_Settings.cache_dir");

    root := sprint("%/%-%", cache, settings.version, triple);
    bin := sprint("%/bin", root);

    if managed_binaries_ready(bin) return bin, "";

    made := Files.make_dir(cache, parents = true);
    if Files.failed(made) return "", sprint("cannot create %: %", cache, Files.describe(made));

    // Inside the cache, so that the unpacked folder moves into place within one volume.
    work, work_failure := Files.make_temp_dir(".tmp-", cache);
    if Files.failed(work_failure) return "", sprint("cannot create a folder in %: %", cache, Files.describe(work_failure));

    defer Files.remove_temp_dir(*work);

    archive := Files.join(work.path, "archive.tar.gz");
    url := sprint("%/%/postgresql-%-%.tar.gz", MANAGED_RELEASE_URL, settings.version, settings.version, triple);
    download_error := managed_download(url, archive);

    if download_error return "", sprint("downloading % failed: %", url, download_error);

    sum, digest_failure := Digest.digest_file(.SHA256, archive);
    if Files.failed(digest_failure) return "", sprint("cannot read the downloaded %: %", archive, Files.describe(digest_failure));

    actual := Digest.to_hex(sum);
    if actual != expected return "", sprint("the download of % does not match the pinned checksum (got %, want %)", url, actual, expected);

    unpacked := Files.join(work.path, "unpacked");

    made = Files.make_dir(unpacked);
    if Files.failed(made) return "", sprint("cannot create %: %", unpacked, Files.describe(made));

    unpack_error := managed_unpack(archive, unpacked);
    if unpack_error return "", sprint("unpacking the archive failed: %", unpack_error);
    if !managed_binaries_ready(sprint("%/bin", unpacked)) return "", sprint("the archive has no bin/pg_ctl: %", url);

    moved := Files.move(unpacked, root);
    if Files.failed(moved) return "", sprint("cannot move the unpacked binaries to %: %", root, Files.describe(moved));

    return bin, "";
}

// Makes sure the binaries are there, creates the cluster if needed, and starts a server on it,
// or reuses one already running on the same data folder (found through `postmaster.pid`). The
// returned `config` connects as `postgres`.
//
// The cluster uses `fsync = off`, `synchronous_commit = off` and `full_page_writes = off`: it is
// for throwaway data and loses it on a crash. Two processes starting the same data folder take
// turns on a lock file next to it (`<data_dir>.lock`): the second waits for the first, then
// finds the server running and reuses it. The system drops the lock when its owner ends, so one
// that died holds nothing.
start_managed :: (settings: Managed_Settings) -> Managed_Server, error: string {
    data := managed_data_dir(settings);
    if !data return .{}, "no cache folder: set HOME (or Managed_Settings.cache_dir or data_dir)";

    lock, lock_error := acquire_managed_lock(data);
    if lock_error return .{}, lock_error;

    defer release_managed_lock(*lock);

    return start_managed_locked(settings);
}

// The cluster's folder: the setting, else `<cache>/cluster-<major version>`.
managed_data_dir :: (settings: Managed_Settings) -> string {
    if settings.data_dir return settings.data_dir;

    cache := settings.cache_dir;
    if !cache cache = managed_cache_dir();
    if !cache return "";

    return sprint("%/cluster-%", cache, managed_major(settings.version));
}

// Everything `start_managed` does before starting the server: the download, and the cluster.
// These are the slow parts (seconds to tens of seconds, the first time only), so code with a
// time limit on its requests calls this first, somewhere without one, and `start_managed` is
// then quick. Safe to call again and from several processes; it returns an error text.
prepare_managed :: (settings: Managed_Settings) -> error: string {
    data := managed_data_dir(settings);
    if !data return "no cache folder: set HOME (or Managed_Settings.cache_dir or data_dir)";

    lock, lock_error := acquire_managed_lock(data);
    if lock_error return lock_error;

    defer release_managed_lock(*lock);

    _, error := prepare_managed_locked(settings);

    return error;
}

// Downloads the release and creates the cluster when they are missing, and returns the folder of
// the binaries or an error. The caller holds the managed-mode lock.
prepare_managed_locked :: (settings: Managed_Settings) -> bin: string, error: string {
    bin, error := ensure_binaries(settings);
    if error return "", error;

    data := managed_data_dir(settings);
    if managed_has_quote(data) return "", sprint("the data folder must not contain a single quote: %", data);

    marker := sprint("%/.jacket-managed", data);
    if !Files.exists(marker) {
        if Files.exists(sprint("%/PG_VERSION", data)) {
            return "", sprint("% holds a PostgreSQL cluster that managed mode did not create (or an initdb that did not finish); remove it or pick another data_dir", data);
        }

        made := Files.make_dir(data, parents = true);
        if Files.failed(made) return "", sprint("cannot create %: %", data, Files.describe(made));

        cache := settings.cache_dir;
        if !cache cache = managed_cache_dir();

        grant_error := managed_grant_user(cache, data);
        if grant_error return "", grant_error;

        ok, text := managed_run(managed_tool(bin, "initdb"), "-D", data, "-U", "postgres", "--auth=trust", "-E", "UTF8", "--locale=C", "--no-sync");
        if !ok return "", sprint("initdb failed: %", text);

        conf := sprint("%/postgresql.conf", data);
        existing, read_failure := Files.read_text(conf);

        if Files.failed(read_failure) return "", sprint("cannot read %", Files.describe(read_failure));

        defer free(existing);

        written := Files.write_text(conf, sprint("%\n\ninclude_if_exists = 'jacket.conf'\n", existing));
        if Files.failed(written) return "", sprint("cannot write %", Files.describe(written));

        written = Files.write_text(marker, "managed by Jacket: initdb finished\n");
        if Files.failed(written) return "", sprint("cannot write %", Files.describe(written));
    }

    return bin, "";
}

// Prepares the cluster and starts its server, or reuses one already running on the data folder.
// The caller holds the managed-mode lock.
start_managed_locked :: (settings: Managed_Settings) -> Managed_Server, error: string {
    bin, error := prepare_managed_locked(settings);
    if error return .{}, error;

    server: Managed_Server;
    server.bin_dir = bin;
    server.data_dir = managed_data_dir(settings);

    data := server.data_dir;

    running, _ := managed_run(managed_tool(bin, "pg_ctl"), "status", "-D", data);

    if running {
        found := managed_describe_running(*server);
        if !found return .{}, sprint("the server on % is running, but its postmaster.pid is unreadable", data);

        return server, "";
    }

    port := settings.port;
    socket_dir := "";

    #if OS == .WINDOWS {
        if port == 0 port = cast(u16) (MANAGED_PORT_BASE + (process_id() * 31 + to_microseconds(current_time_monotonic())) % MANAGED_PORT_SPAN);
    } else {
        if port == 0 port = MANAGED_SOCKET_PORT;

        socket_dir = settings.socket_dir;
        if !socket_dir socket_dir = managed_default_socket_dir(data);
        if managed_has_quote(socket_dir) return .{}, sprint("the socket folder must not contain a single quote: %", socket_dir);
        if socket_dir.count + 16 > 100 return .{}, sprint("the socket folder % is too long for a Unix socket; set Managed_Settings.socket_dir to a shorter path", socket_dir);

        made := Files.make_dir(socket_dir, parents = true);
        if Files.failed(made) return .{}, sprint("cannot create %: %", socket_dir, Files.describe(made));

        // A folder the settings name is the caller's to protect; the one chosen here is this user's alone.
        if !settings.socket_dir {
            private_error := managed_private_folder(socket_dir);
            if private_error return .{}, private_error;
        }
    }

    written := Files.write_text(sprint("%/jacket.conf", data), managed_conf(port, socket_dir, settings.extra_conf));
    if Files.failed(written) return .{}, sprint("cannot write %/jacket.conf: %", data, Files.describe(written));

    start_ok, text := managed_run_start(managed_tool(bin, "pg_ctl"), "start", "-D", data, "-l", sprint("%/server.log", data), "-w", "-t", sprint("%", settings.timeout_seconds));
    if !start_ok return .{}, sprint("pg_ctl start failed: % (see %/server.log)", text, data);

    server.started_here = true;
    server.port = port;
    server.socket_dir = socket_dir;
    managed_fill_config(*server);

    return server, "";
}

// Stops a server `start_managed` started. A server it found already running is left alone unless
// `force` is set. Returns an error text, empty when it stopped (or was not asked to).
stop_managed :: (server: *Managed_Server, force := false) -> string {
    if !server.bin_dir return "";
    if !server.started_here && !force return "";

    ok, text := managed_run(managed_tool(server.bin_dir, "pg_ctl"), "stop", "-D", server.data_dir, "-m", "fast", "-w", "-t", "30");
    if !ok return sprint("pg_ctl stop failed: %", text);

    server.started_here = false;

    return "";
}

#scope_file

Proc :: #import "Process";
Files :: #import "Extensions/File";
Sys :: #import "Extensions/System";
Arch :: #import "Extensions/Archive";

#if TLS {
    Http :: #import "Extensions/Http";
}

MANAGED_EXE :: ifx OS == .WINDOWS then ".exe" else "";

// How long to wait for another process that holds the lock: it may be downloading the archive.
MANAGED_LOCK_WAIT_SECONDS :: 600;

// Takes the lock file `<data>.lock`, waiting for its holder to finish. Returns the open file, which holds the lock until it
// is closed.
acquire_managed_lock :: (data: string) -> lock: Files.Stream, error: string {
    path := sprint("%.lock", data);
    parent := Files.parent(path);

    if parent {
        made := Files.make_dir(parent, parents = true);
        if Files.failed(made) return .{}, sprint("cannot create %: %", parent, Files.describe(made));
    }

    // Opening for append creates the file when it is missing and never empties it.
    lock, opened := Files.open(path, .APPEND);
    if Files.failed(opened) return .{}, sprint("cannot open %: %", path, Files.describe(opened));

    waited := 0;

    while waited <= MANAGED_LOCK_WAIT_SECONDS * 1000 {
        got, failure := Files.try_lock(*lock);

        if Files.failed(failure) {
            Files.close(*lock);
            return .{}, sprint("cannot lock %: %", path, Files.describe(failure));
        }

        if got return lock, "";

        sleep_milliseconds(100);
        waited += 100;
    }

    Files.close(*lock);

    return .{}, sprint("another process has been starting the managed server for %s; if none is, remove %", MANAGED_LOCK_WAIT_SECONDS, path);
}

release_managed_lock :: (lock: *Files.Stream) {
    Files.close(lock);
}

managed_tool :: (bin: string, name: string) -> string {
    return sprint("%/%%", bin, name, MANAGED_EXE);
}

managed_binaries_ready :: (bin: string) -> bool {
    return Files.exists(managed_tool(bin, "pg_ctl")) && Files.exists(managed_tool(bin, "postgres"));
}

managed_major :: (version: string) -> string {
    dot := find_index_from_left(version, #char ".");
    if dot < 0 return version;

    return slice(version, 0, dot);
}

managed_has_quote :: (path: string) -> bool {
    for path if it == #char "'" || it == 10 return true;
    return false;
}

// Runs a program, capturing its output. The text is what it printed on failure.
managed_run :: (args: ..string) -> bool, string {
    result := Sys.run(..args);

    defer Sys.free_run(*result);

    if result.status == .NOT_STARTED return false, sprint("cannot run %", args[0]);

    if !Sys.succeeded(result) {
        return false, sprint("% exited with %: % %", args[0], result.code, result.err, result.out);
    }

    return true, copy_string(result.out,, temp);
}

// On Windows, `initdb` and `pg_ctl` give up the Administrators group before they work, so a user who runs elevated loses
// any access to `folders` that came only through that group. This gives the user rights of their own on each, and on
// everything inside. An error text, empty when it worked and on other systems.
managed_grant_user :: (folders: ..string) -> string {
    #if OS == .WINDOWS {
        system := environment_variable("SystemRoot");

        // The user's SID, which names the account whatever its spelling: the line is `"DOMAIN\name","S-1-5-..."`.
        ok, line := managed_run(sprint("%/System32/whoami.exe", system), "/user", "/fo", "csv", "/nh");

        if !ok return sprint("cannot find the current user: %", line);

        found := find_index_from_left(line, ",\"S-");
        if found < 0 return sprint("cannot find the current user's SID in: %", line);

        sid := slice(line, found + 2, line.count - found - 2);
        end := find_index_from_left(sid, #char "\"");

        if end < 0 return sprint("cannot find the current user's SID in: %", line);

        sid.count = end;

        for folder: folders {
            native := copy_string(folder,, temp);

            for *native if it.* == #char "/" it.* = #char "\\";

            granted, text := managed_run(sprint("%/System32/icacls.exe", system), native, "/grant", sprint("*%:(OI)(CI)F", sid), "/q");
            if !granted return sprint("cannot give yourself rights on %: %", folder, text);
        }
    }

    return "";
}

// Unpacks the `.tar.gz` at `archive` into the folder `into`, without its top folder: an error text, empty when it worked.
managed_unpack :: (archive: string, into: string) -> string {
    bytes, read_failure := Files.read_all(archive);
    if Files.failed(read_failure) return sprint("cannot read %: %", archive, Files.describe(read_failure));

    defer free(bytes.data);

    limits: Arch.Archive_Limits;

    limits.max_archive = 2 << 30;
    limits.max_entry = 512 << 20;
    limits.max_total = 2 << 30;

    opened, open_error := Arch.read_archive(bytes, .TAR_GZIP, limits);
    if open_error.kind != .NONE return Arch.error_text(open_error);

    defer Arch.free(*opened);

    error := Arch.extract(*opened, into, limits, strip_components = 1);
    if error.kind != .NONE return Arch.error_text(error);

    return "";
}

// Downloads `url` into the file `path`: an error text, empty when it worked.
managed_download :: (url: string, path: string) -> string {
    #if TLS {
        error := Http.download(url, path, max_size = MANAGED_DOWNLOAD_LIMIT);
        if error.kind != .NONE return Http.error_text(error);

        return "";
    } else {
        return "managed mode needs the Extensions/Tls module to download over https; build with TLS on";
    }
}

// Runs `pg_ctl start`. On Windows the server it launches inherits pg_ctl's output handles and
// keeps them open while it runs, so captured output would never end: the output is not captured
// there, and the server log says what went wrong. The launch also leaves out the job object that
// ends a child with its parent, which would take the server down as soon as pg_ctl returned.
managed_run_start :: (args: ..string) -> bool, string {
    #if OS != .WINDOWS return managed_run(..args);

    process: Proc.Process;
    if !Proc.create_process(*process, ..args, kill_process_if_parent_exits = false) return false, sprint("cannot run %", args[0]);

    defer Proc.deinit(*process);

    waited, result := Proc.get_process_result(*process);
    if !waited || result.type != .EXITED || result.exit_code != 0 return false, sprint("% exited with %", args[0], result.exit_code);

    return true, "";
}

// A short folder for the socket when the data folder's own path would not fit in a socket address.
managed_default_socket_dir :: (data: string) -> string {
    inside := sprint("%/sock", data);
    if inside.count + 16 <= 100 return inside;

    free(inside);

    return sprint("/tmp/jacket-pg-%", slice(Digest.to_hex(Digest.digest(.SHA256, data)), 0, 16));
}

// Makes `folder` this user's alone, or says why it cannot be trusted: under /tmp another user can have made it first,
// and whoever owns it can put their own server where clients connect.
#if OS != .WINDOWS {
    managed_private_folder :: (folder: string) -> error: string {
        info, failure := Files.stat(folder, follow_links = false);
        if Files.failed(failure) return sprint("cannot inspect the socket folder %: %", folder, Files.describe(failure));

        status: POSIX_Files.stat_t;

        if info.kind != .DIRECTORY || POSIX_Files.stat(temp_c_string(folder), *status) != 0 || status.st_uid != POSIX_Files.geteuid() {
            return sprint("the socket folder % is not a folder of this user's; remove it or set Managed_Settings.socket_dir", folder);
        }

        closed := Files.set_permissions(folder, 0x1C0); // 0700
        if Files.failed(closed) return sprint("cannot make the socket folder % private: %", folder, Files.describe(closed));

        return "";
    }
}

managed_conf :: (port: u16, socket_dir: string, extra: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;
    print_to_builder(*builder, "# Written by Jacket's managed mode on every start; edit Managed_Settings instead.\n");
    print_to_builder(*builder, "port = %\n", port);

    if socket_dir {
        print_to_builder(*builder, "listen_addresses = ''\nunix_socket_directories = '%'\nunix_socket_permissions = 0700\n", socket_dir);
    } else {
        print_to_builder(*builder, "listen_addresses = '127.0.0.1'\n");
    }

    print_to_builder(*builder, "fsync = off\nsynchronous_commit = off\nfull_page_writes = off\n");
    print_to_builder(*builder, "max_connections = 40\nshared_buffers = 32MB\nlog_min_messages = warning\n");
    if extra print_to_builder(*builder, "%\n", extra);

    return builder_to_string(*builder,, temp);
}

managed_fill_config :: (server: *Managed_Server) {
    config: Config;
    config.user = "postgres";
    config.database = "postgres";
    config.port = server.port;
    config.ssl_mode = .DISABLE;
    config.application_name = "jacket-managed";

    if server.socket_dir {
        config.host = server.socket_dir;
        server.url = sprint("postgresql://postgres@/postgres?host=%&port=%&sslmode=disable", managed_percent_encode(server.socket_dir), server.port);
    } else {
        config.host = "127.0.0.1";
        server.url = sprint("postgresql://postgres@127.0.0.1:%/postgres?sslmode=disable", server.port);
    }

    server.config = config;
}

managed_percent_encode :: (text: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for text {
        keep := (it >= #char "a" && it <= #char "z") || (it >= #char "A" && it <= #char "Z") || (it >= #char "0" && it <= #char "9") || it == #char "-" || it == #char "_" || it == #char "." || it == #char "~";
        if keep append(*builder, it);
        else {
            append(*builder, "%");
            print_to_builder(*builder, "%", formatInt(it, base = 16, minimum_digits = 2));
        }
    }

    return builder_to_string(*builder,, temp);
}

// Fills the port and socket folder of an already running server from its `postmaster.pid`
// (lines: pid, data folder, start time, port, socket folder, listen address).
PID_LINE_PORT :: 3;
PID_LINE_SOCKET :: 4;

managed_describe_running :: (server: *Managed_Server) -> bool {
    text, failure := Files.read_text(sprint("%/postmaster.pid", server.data_dir));
    if Files.failed(failure) return false;

    defer free(text.data);
    lines := split(text, "\n");
    if lines.count <= PID_LINE_SOCKET return false;

    port, valid := string_to_int(trim(lines[PID_LINE_PORT]));
    if !valid return false;

    server.port = cast(u16) port;

    #if OS != .WINDOWS {
        server.socket_dir = copy_string(trim(lines[PID_LINE_SOCKET]));
    }

    managed_fill_config(server);

    return true;
}
