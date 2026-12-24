// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// The parts of the client that need no server: URLs, SQLSTATEs, UUIDs and calendar arithmetic.
#import "Basic";
#import "String";
#import "File";
Pg :: #import "Extensions/Postgres";
Io :: #import "Extensions/Io";
Base64 :: #import "Base64";

// File modes matter only where the client checks them: not on Windows.
#if OS != .WINDOWS {
    POSIX :: #import "POSIX";

    chmod_private :: (path: string) {
        POSIX.chmod(temp_c_string(path), 0x180); // 0600
    }

    chmod_open :: (path: string) {
        POSIX.chmod(temp_c_string(path), 0x1A4); // 0644
    }

    set_variable :: (name: string, value: string) {
        POSIX.setenv(temp_c_string(name), temp_c_string(value), 1);
    }
} else {
    Windows :: #import "Windows";

    set_variable :: (name: string, value: string) {
        Windows.SetEnvironmentVariableA(temp_c_string(name), temp_c_string(value));
    }

    chmod_private :: (path: string) {}
    chmod_open :: (path: string) {}
}

main :: () {
    test_urls();
    test_conninfo();
    test_conninfo_empty();
    test_refused_options();
    test_require_auth();
    test_saslprep();
    test_scram();
    test_passfile();
    test_dotenv_is_temporary();
    test_missing_migrations_folder();
    test_schema_target_without_migrations();
    test_ssl_options();
    test_sqlstates();
    test_uuids();
    test_calendar();
    test_calendar_far();
    test_numerics();
    test_dotenv();
    test_json_options();
    test_error_size();
    test_free_overloads();
    test_pool_free();
    print("ok\n");
}

// The hot calls return the error by value: it stays small, and its extra fields are always readable.
// `free` must bind to each Postgres overload, not Basic's `free(*void)`: a zero value of every
// owning type is released and stays zero.
test_free_overloads :: () {
    result: Pg.Result;

    Pg.free(*result);
    assert(result.row_count == 0);

    rows: Pg.Rows(s64);

    Pg.free(*rows);
    assert(rows.result.row_count == 0);

    error: Pg.Pg_Error;

    assert(error.kind == .NONE);

    config: Pg.Config;

    Pg.free(*config);

    info: Pg.Statement_Info;

    Pg.free(*info);

    copied: Pg.Copy_Rows(s64);

    Pg.free(*copied);
    assert(copied.rows.count == 0);

    parsed, parse_error := Pg.parse_config("host=db");

    assert(parse_error.kind == .NONE && parsed.host == "db");
    Pg.free(*parsed);
    assert(!parsed.owned);
}

// Closing a pool with no connections frees it: the maintainer fiber ends and releases the pool's
// memory, which must reach the pool's own `free` once and not itself again.
test_pool_free :: () {
    Io.io_run(() {
        pool, error := Pg.create_pool(Pg.Config.{});

        assert(error.kind == .NONE);
        assert(pool != null);
        Pg.close(pool);
    });
}

test_error_size :: () {
    assert(size_of(Pg.Pg_Error) <= 48, "Pg_Error grew to % bytes", size_of(Pg.Pg_Error));

    none: Pg.Pg_Error;
    fields := Pg.error_fields(none);

    assert(fields && !fields.constraint && fields.position == 0);
}

Theme_Only :: struct {
    theme: string;
}

test_json_options :: () {
    raw := Pg.Json_Raw.{ text = "{\"theme\":\"dark\",\"extra\":1}" };

    value, error := Pg.json_value(raw);

    assert(error.kind == .NONE && value.kind == .OBJECT);

    theme, theme_error := Pg.decode_json(Theme_Only, raw);

    assert(theme_error.kind == .NONE && theme.theme == "dark");

    _, strict_error := Pg.decode_json(Theme_Only, raw, .{ unknown_fields = .DENY });

    assert(strict_error.kind != .NONE);

    _, bad_error := Pg.json_value(.{ text = "{\"a\":" });

    assert(bad_error.kind != .NONE);

    // the packed form a `Json_Columns` entry carries
    packed := Pg.pack_json_options(.{ unknown_fields = .DENY, missing_fields = .DEFAULT, duplicate_keys = .ERROR });
    unpacked := Pg.unpack_json_options(packed);

    assert(unpacked.unknown_fields == .DENY && unpacked.missing_fields == .DEFAULT && unpacked.duplicate_keys == .ERROR);
    assert(Pg.pack_json_options(.{}) == 0);
}

test_dotenv :: () {
    text := "# comment\n\nA=plain\nexport B = \"quoted # kept \\\"q\\\" \\n.\"\nC='single # kept'\nD=trailing   # dropped\r\nE=\nF=one\nF=two\nnot an assignment\n=nope\nG H=spaced name\nJACKET_DATABASE_URL=postgres://u@h/d?x=1#frag\n";

    value, found := Pg.dotenv_value(text, "A");

    assert(found && value == "plain");

    value, found = Pg.dotenv_value(text, "B");
    assert(found && value == "quoted # kept \"q\" \n.");

    value, found = Pg.dotenv_value(text, "C");
    assert(found && value == "single # kept");

    value, found = Pg.dotenv_value(text, "D");
    assert(found && value == "trailing");

    value, found = Pg.dotenv_value(text, "E");
    assert(found && value == "");

    value, found = Pg.dotenv_value(text, "F");
    assert(found && value == "two");

    value, found = Pg.dotenv_value(text, "G H");
    assert(!found);

    value, found = Pg.dotenv_value(text, "missing");
    assert(!found);

    value, found = Pg.dotenv_value(text, "JACKET_DATABASE_URL");
    assert(found && value == "postgres://u@h/d?x=1#frag");
}

test_urls :: () {
    config, error := Pg.parse_config("postgres://app:p%40ss@db.example.com:6543/app_dev?sslmode=verify-full&application_name=api&connect_timeout=3");

    assert(error.kind == .NONE);
    assert(config.user == "app" && config.password == "p@ss");
    assert(config.host == "db.example.com" && config.port == 6543 && config.database == "app_dev");
    assert(config.ssl_mode == .VERIFY_FULL && config.application_name == "api" && config.connect_timeout == 3000);
    Pg.free(*config);

    config, error = Pg.parse_config("postgresql://[::1]/x?channel_binding=require&sslnegotiation=direct&sslmode=require");
    assert(error.kind == .NONE);
    assert(config.host == "::1" && config.port == 5432 && config.channel_binding == .REQUIRE && config.ssl_direct);
    assert(config.application_name == "jai" && config.user == "");
    Pg.free(*config);

    config, error = Pg.parse_config("postgres:///app?host=%2Fvar%2Frun%2Fpostgresql&user=me");
    assert(error.kind == .NONE);
    assert(config.host == "/var/run/postgresql" && config.user == "me" && config.database == "app");
    Pg.free(*config);

    // The query parameters win over the authority, as in libpq.
    config, error = Pg.parse_config("postgres://u@localhost:1/app?host=/tmp/sock&port=54329");
    assert(error.kind == .NONE);
    assert(config.host == "/tmp/sock" && config.port == 54329 && config.user == "u", tprint("%:%", config.host, config.port));
    Pg.free(*config);

    config, error = Pg.parse_config("postgres://localhost");
    assert(error.kind == .NONE && config.host == "localhost" && config.database == "");
    Pg.free(*config);

    bad :: string.[
        "mysql://localhost", "postgres://h:0/d", "postgres://h:70000/d", "postgres://h:x/d",
        "postgres://[::1/d", "postgres://h/d?sslmode=sometimes", "postgres://h/d?nope=1",
        "postgres://h/d?port", "postgres://h/d%2", "postgres://h/d%zz",
        "postgres://h/d?sslmode=verify-ca&sslrootcert=/no/such/file.pem",
        "postgres://h/d?sslmode=verify-full&sslrootcert=/no/such/file.pem",
        "postgres://h/d?sslmode=require&sslrootcert=system",
        "postgres://h/d?sslcertmode=sometimes", "postgres://h/d?sslsni=2",
        "postgres://h/d?ssl_min_protocol_version=TLSv9",
        "postgres://h/d?ssl_min_protocol_version=TLSv1.3&ssl_max_protocol_version=TLSv1.2",
    ];
    for bad {
        config, error = Pg.parse_config(it);
        if error.kind != .CONFIG {
            print("% parsed\n", it);
            assert(false);
        }

    }
}

// A `Conninfo.{}` has nothing set, and setting an option in one makes room for every keyword.
test_conninfo_empty :: () {
    empty: Pg.Conninfo;
    value, set := Pg.conninfo_get(empty, "host");

    assert(value == "" && !set);

    config, error := Pg.config_from_conninfo(empty);
    blank, blank_error := Pg.parse_config("");

    assert(error.kind == .NONE && blank_error.kind == .NONE);
    assert(config.host == blank.host && config.port == blank.port && config.user == blank.user && config.hosts.count == blank.hosts.count);
    Pg.free(*config);
    Pg.free(*blank);

    info: Pg.Conninfo;

    assert(Pg.conninfo_set(*info, "port", "5433"));
    assert(Pg.conninfo_set(*info, "host", "db"));
    value, set = Pg.conninfo_get(info, "host");
    assert(value == "db" && set);
    _, set = Pg.conninfo_get(info, "user");
    assert(!set);

    config, error = Pg.config_from_conninfo(info);

    assert(error.kind == .NONE && config.host == "db" && config.port == 5433);
    Pg.free(*config);
    Pg.free(*info);

    // Short arrays: the slots past their ends are unset, and setting one keeps what was there.
    short: Pg.Conninfo;
    short.values = NewArray(2, string);
    short.is_set = NewArray(1, bool);
    short.values[1] = copy_string("u");
    short.is_set[0] = true;
    short.values[0] = copy_string("svc");

    value, set = Pg.conninfo_get(short, "service");
    assert(value == "svc" && set);
    _, set = Pg.conninfo_get(short, "user");
    assert(!set);
    assert(Pg.conninfo_set(*short, "dbname", "app"));
    value, set = Pg.conninfo_get(short, "dbname");
    assert(value == "app" && set);
    value, set = Pg.conninfo_get(short, "service");
    assert(value == "svc" && set);
    _, set = Pg.conninfo_get(short, "user");
    assert(!set);
    Pg.free(*short);
}

test_conninfo :: () {
    config, error := Pg.parse_config("host=db1,db2 port=5433,5434 user='a b' dbname=app password=a\\ b require_auth=scram-sha-256 sslmode=require application_name=x");

    assert(error.kind == .NONE);
    assert(config.host == "db1" && config.port == 5433 && config.hosts.count == 2);
    assert(config.hosts[1].host == "db2" && config.hosts[1].port == 5434);
    assert(config.user == "a b" && config.password == "a b" && config.database == "app");
    assert(config.require_auth == "scram-sha-256" && config.ssl_mode == .REQUIRE && config.application_name == "x");
    Pg.free(*config);

    config, error = Pg.parse_config("postgresql://u:p%40ss@h1:1,[::1]:2/db?hostaddr=1.2.3.4,5.6.7.8&sslmode=disable");
    assert(error.kind == .NONE);
    assert(config.hosts.count == 2 && config.hosts[1].host == "::1" && config.hosts[1].port == 2);
    assert(config.hostaddr == "1.2.3.4" && config.password == "p@ss" && config.ssl_mode == .DISABLE);
    Pg.free(*config);

    config, error = Pg.parse_config("postgres://h/d?min_protocol_version=3.0&max_protocol_version=latest");
    assert(error.kind == .NONE && config.min_protocol_version == .V3_0 && config.max_protocol_version == .LATEST);
    Pg.free(*config);

    // The system's own roots, unless a variable names others.
    set_variable("SSL_CERT_FILE", "");
    set_variable("SSL_CERT_DIR", "");
    config, error = Pg.parse_config("sslrootcert=system");
    assert(error.kind == .NONE && config.ssl_mode == .VERIFY_FULL && config.ssl_root_cert_pem == "");
    Pg.free(*config);

    assert(write_entire_file("system-roots.pem", "roots"));
    set_variable("SSL_CERT_FILE", "system-roots.pem");
    config, error = Pg.parse_config("sslrootcert=system");
    assert(error.kind == .NONE && config.ssl_root_cert_pem == "roots");
    Pg.free(*config);
    set_variable("SSL_CERT_FILE", "");
    file_delete("system-roots.pem");

    // libpq's error texts.
    errors :: string.[
        "postgre://", "missing \"=\" after \"postgre://\" in connection info string",
        "postgres://[::1", "end of string reached when looking for matching \"]\" in IPv6 host address in URI: \"postgres://[::1\"",
        "postgres://[::1]z", "unexpected character \"z\" at position 17 in URI (expected \":\" or \"/\"): \"postgres://[::1]z\"",
        "postgresql://host?key=key=value", "extra key/value separator \"=\" in URI query parameter: \"key\"",
        "postgresql://host?zzz", "missing key/value separator \"=\" in URI query parameter: \"zzz\"",
        "postgresql://a%00b", "forbidden value %00 in percent-encoded value: \"a%00b\"",
        "postgresql://%1", "invalid percent-encoded token: \"%1\"",
        "postgresql://host/db?u%7aer=x", "invalid URI query parameter: \"uzer\"",
        "host=a b", "missing \"=\" after \"b\" in connection info string",
        "host='a", "unterminated quoted string in connection info string",
        "nope=1", "invalid connection option \"nope\"",
        "port=x", "invalid port number: \"x\"",
        "host=a,b port=1,2,3", "could not match 3 port numbers to 2 hosts",
        "max_protocol_version=4.0", "invalid max_protocol_version value: \"4.0\"",
        "sslmode=maybe", "invalid sslmode value: \"maybe\"",
    ];

    for 0..errors.count / 2 - 1 {
        config, error = Pg.parse_config(errors[it * 2]);

        if error.kind != .CONFIG || error.message != errors[it * 2 + 1] {
            print("% gave %\n", errors[it * 2], Pg.error_text(error));
            assert(false);
        }

    }

    info, _ := Pg.parse_conninfo_options("postgres://h?options=-c%20x%3D1&host=chosen");
    value, found := Pg.conninfo_get(info, "options");

    assert(found && value == "-c x=1");
    value, found = Pg.conninfo_get(info, "host");
    assert(found && value == "chosen");
    _, found = Pg.conninfo_get(info, "port");
    assert(!found);
    Pg.free(*info);
}

// Options the client cannot honor are refused, not ignored, and `verify-full` needs a name to check.
test_refused_options :: () {
    refused :: (text: string, mentions: string) {
        _, error := Pg.parse_config(text);
        assert(error.kind == .CONFIG && contains(Pg.error_text(error), mentions), "% gave % %", text, error.kind, Pg.error_text(error));
    }

    refused("service=prod", "service");
    refused("postgres:///app?service=prod", "service");
    refused("host=/tmp requirepeer=postgres", "requirepeer");
    refused("hostaddr=127.0.0.1 sslmode=verify-full", "host name must be specified");
    refused("host=db, hostaddr=127.0.0.1,127.0.0.2 sslmode=verify-full", "host name must be specified");

    set_variable("PGSERVICE", "prod");
    config, error := Pg.parse_config("", use_environment = true);

    assert(error.kind == .CONFIG && contains(Pg.error_text(error), "service"));
    set_variable("PGSERVICE", "");

    for string.["host=db hostaddr=127.0.0.1 sslmode=verify-full", "hostaddr=127.0.0.1 sslmode=verify-ca", "service='' host=db"] {
        config, error = Pg.parse_config(it);
        assert(error.kind == .NONE, "% gave %", it, Pg.error_text(error));
        Pg.free(*config);
    }

    // A config built by hand is checked when it connects.
    Io.io_run(() {
        by_hand: Pg.Config;
        by_hand.host = "";
        by_hand.hostaddr = "127.0.0.1";
        by_hand.ssl_mode = .VERIFY_FULL;
        by_hand.user = "app";
        db, error := Pg.connect(by_hand);

        assert(!db && error.kind == .CONFIG && contains(Pg.error_text(error), "host name must be specified"), Pg.error_text(error));

        // `verify-ca` checks the chain and not the name, so any certificate the system trusts would pass: it needs
        // roots of its own.
        by_hand.host = "db.invalid";
        by_hand.ssl_mode = .VERIFY_CA;
        db, error = Pg.connect(by_hand);
        assert(!db && error.kind == .CONFIG && contains(Pg.error_text(error), "verify-ca needs a root certificate"), Pg.error_text(error));
    });
}

test_require_auth :: () {
    policy, error := Pg.parse_require_auth("");

    assert(error.kind == .NONE && !policy.restricted);

    policy, error = Pg.parse_require_auth("password,md5");
    assert(error.kind == .NONE && policy.restricted && policy.allowed == (Pg.Auth_Method.PASSWORD | .MD5));

    policy, error = Pg.parse_require_auth("!none");
    assert(error.kind == .NONE && !(policy.allowed & .NONE) && (policy.allowed & .SCRAM_SHA_256));

    bad :: string.[
        "scram-sha-256,!md5", "negative require_auth method \"!md5\" cannot be mixed with non-negative methods",
        "!password,!none,scram-sha-256", "require_auth method \"scram-sha-256\" cannot be mixed with negative methods",
        "password,md5,password", "require_auth method \"password\" is specified more than once",
        "!none,!md5,!none", "require_auth method \"!none\" is specified more than once",
        "none,abcdefg", "invalid require_auth value: \"abcdefg\"",
    ];

    for 0..bad.count / 2 - 1 {
        policy, error = Pg.parse_require_auth(bad[it * 2]);
        assert(error.kind == .CONFIG && error.message == bad[it * 2 + 1]);
    }
}

test_saslprep :: () {
    // The examples of RFC 4013, section 3.
    prepared, ok := Pg.saslprep("I\xc2\xadX");

    assert(ok && prepared == "IX");
    prepared, ok = Pg.saslprep("\xe2\x85\xa8");
    assert(ok && prepared == "IX");
    prepared, ok = Pg.saslprep("\xc2\xaa");
    assert(ok && prepared == "a");
    prepared, ok = Pg.saslprep("user");
    assert(ok && prepared == "user");
    // Spaces become plain spaces.
    prepared, ok = Pg.saslprep("a\xc2\xa0b");
    assert(ok && prepared == "a b");
    // A prohibited character, a bidirectional violation and invalid UTF-8 leave the password as it is.
    _, ok = Pg.saslprep("a\xc2\x85b");
    assert(!ok);
    _, ok = Pg.saslprep("foo\xd8\xa71bar");
    assert(!ok);
    _, ok = Pg.saslprep("\xff");
    assert(!ok);
    // A password made only of right-to-left letters, with a digit between them, is fine.
    prepared, ok = Pg.saslprep("\xd8\xa71\xd8\xa7");
    assert(ok && prepared == "\xd8\xa71\xd8\xa7");

    secret := Pg.scram_secret("pass", 1024);

    assert(begins_with(secret, "SCRAM-SHA-256$1024:"));
    assert(Pg.md5_secret("pass", "user").count == 35);
}

// The SCRAM-SHA-256 example of RFC 7677 section 3, and the cache of SaltedPassword.
test_scram :: () {
    first_bare := "n=user,r=rOprNGfwEbeRWgbNEkqO";
    nonce := "rOprNGfwEbeRWgbNEkqO";
    server_nonce := "rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0";
    server_first := "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    salt, decoded := Base64.base64_decode("W22ZaJ0SNY7soEsUEjb6gQ==");

    assert(decoded);
    assert(begins_with(server_nonce, nonce));

    runs := Pg.scram_pbkdf2_runs();
    final, signature := Pg.scram_client_proof("pencil", first_bare, "n,,", server_first, server_nonce, salt, 4096);

    assert(final == "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ=", "client-final-message %", final);
    assert(Base64.base64_encode(string.{ 32, signature.data }) == "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=");
    assert(Pg.scram_pbkdf2_runs() == runs + 1);

    // The same password, salt and iterations again: no second PBKDF2, and the same answer.
    again, again_signature := Pg.scram_client_proof("pencil", first_bare, "n,,", server_first, server_nonce, salt, 4096);

    assert(again == final && memcmp(again_signature.data, signature.data, 32) == 0);
    assert(Pg.scram_pbkdf2_runs() == runs + 1);

    // Another password, salt or iteration count is another entry.
    _, wrong := Pg.scram_client_proof("pencil2", first_bare, "n,,", server_first, server_nonce, salt, 4096);

    assert(memcmp(wrong.data, signature.data, 32) != 0 && Pg.scram_pbkdf2_runs() == runs + 2);
    Pg.scram_client_proof("pencil", first_bare, "n,,", server_first, server_nonce, salt, 4097);
    assert(Pg.scram_pbkdf2_runs() == runs + 3);

    // The cache is bounded: many other entries push the first one out.
    for 1..32 Pg.scram_client_proof("pencil", first_bare, "n,,", server_first, server_nonce, salt, 10 + it);

    before := Pg.scram_pbkdf2_runs();

    Pg.scram_client_proof("pencil", first_bare, "n,,", server_first, server_nonce, salt, 4096);
    assert(Pg.scram_pbkdf2_runs() == before + 1);
}

test_passfile :: () {
    path := "passfile-test.pgpass";
    text := "# a comment\nother:5432:*:*:no\n*:5432:app:me:with\\:colon:ignored\nlocalhost:*:*:*:fallback\n";

    assert(write_entire_file(path, text));
    chmod_private(path);

    config: Pg.Config;
    config.passfile = path;
    assert(Pg.passfile_password(config, "db", 5432, "app", "me") == "with:colon");
    assert(Pg.passfile_password(config, "db", 5433, "app", "me") == "");
    assert(Pg.passfile_password(config, "/tmp", 5432, "x", "y") == "fallback");

    #if OS != .WINDOWS {
        chmod_open(path);
        assert(Pg.passfile_password(config, "db", 5432, "app", "me") == "");
    }

    file_delete(path);
}

test_ssl_options :: () {
    // A root certificate that is missing matters only when the server is to be verified.
    config, error := Pg.parse_config("host=h sslmode=require sslrootcert=/no/such/file.pem sslcert=/no/such.crt");

    assert(error.kind == .NONE && config.ssl_root_cert_pem == "" && config.ssl_cert_pem == "");
    assert(config.ssl_cert_mode == .ALLOW && config.ssl_sni);
    Pg.free(*config);

    config, error = Pg.parse_config("host=h sslsni=0 sslcertmode=require ssl_min_protocol_version=TLSv1.3 sslpassword=pw");
    assert(error.kind == .NONE && !config.ssl_sni && config.ssl_cert_mode == .REQUIRE);
    assert(config.ssl_min_protocol_version == .TLS_1_3 && config.ssl_max_protocol_version == .TLS_1_3 && config.ssl_key_password == "pw");
    Pg.free(*config);

    // A certificate needs its key, and a key only its owner may read.
    assert(write_entire_file("ssl-options.crt", "certificate\n"));
    assert(write_entire_file("ssl-options.key", "key\n"));

    config, error = Pg.parse_config("host=h sslcert=ssl-options.crt sslkey=missing.key");
    assert(error.kind == .CONFIG && contains(error.message, "certificate present, but not private key file \"missing.key\""));

    #if OS != .WINDOWS {
        chmod_open("ssl-options.key");
        config, error = Pg.parse_config("host=h sslcert=ssl-options.crt sslkey=ssl-options.key");
        assert(error.kind == .CONFIG && contains(error.message, "has group or world access"));
    }

    chmod_private("ssl-options.key");
    config, error = Pg.parse_config("host=h sslcert=ssl-options.crt sslkey=ssl-options.key sslcertmode=disable");
    assert(error.kind == .NONE && config.ssl_cert_pem == "");
    Pg.free(*config);

    config, error = Pg.parse_config("host=h sslcert=ssl-options.crt sslkey=ssl-options.key");
    assert(error.kind == .NONE && config.ssl_cert_pem == "certificate\n" && config.ssl_key == "key\n");
    Pg.free(*config);

    file_delete("ssl-options.crt");
    file_delete("ssl-options.key");
}

test_sqlstates :: () {
    assert(Pg.sqlstate_of("23505") == .UNIQUE_VIOLATION);
    assert(Pg.sqlstate_text(.UNIQUE_VIOLATION) == "23505");
    assert(Pg.sqlstate_class(.UNIQUE_VIOLATION) == .INTEGRITY_CONSTRAINT_VIOLATION);
    assert(Pg.sqlstate_class(.SERIALIZATION_FAILURE) == Pg.sqlstate_of("40000"));
    // Codes the enum does not name still round-trip.
    assert(Pg.sqlstate_text(Pg.sqlstate_of("XX123")) == "XX123");
}

test_uuids :: () {
    u, ok := Pg.parse_uuid("A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11");

    assert(ok && u.bytes[0] == 0xa0 && u.bytes[15] == 0x11);
    assert(Pg.uuid_text(u) == "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11");
    u, ok = Pg.parse_uuid("a0eebc999c0b4ef8bb6d6bb9bd380a11");
    assert(ok);
    _, ok = Pg.parse_uuid("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a1");
    assert(!ok);
    _, ok = Pg.parse_uuid("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11ff");
    assert(!ok);
    _, ok = Pg.parse_uuid("g0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11");
    assert(!ok);
}

// Parts past their ranges roll over into the next larger one, and a day or instant too far for
// the type is its `infinity` or `-infinity`, whatever the arguments.
test_calendar_far :: () {
    BIG :: 0x7fff_ffff_ffff_ffff;

    assert(Pg.date_from_civil(2000, 13, 1).days == Pg.date_from_civil(2001, 1, 1).days);
    assert(Pg.date_from_civil(2000, 1, 0).days == -1);
    assert(Pg.date_from_civil(2000, -11, 1).days == Pg.date_from_civil(1999, 1, 1).days);
    assert(Pg.date_from_civil(2000 - 100_000_000_000_000_000, 1 + 1_200_000_000_000_000_000, 1).days == 0);
    assert(Pg.date_from_civil(2000, 1, 1 + 1_000_000).days == 1_000_000);

    assert(Pg.date_from_civil(6_000_000, 1, 1).days == Pg.DATE_INFINITY);
    assert(Pg.date_from_civil(-6_000_000, 1, 1).days == Pg.DATE_MINUS_INFINITY);
    assert(Pg.date_from_civil(BIG, BIG, BIG).days == Pg.DATE_INFINITY);
    assert(Pg.date_from_civil(-BIG - 1, -BIG - 1, -BIG - 1).days == Pg.DATE_MINUS_INFINITY);
    assert(Pg.date_from_civil(2000, 1, BIG).days == Pg.DATE_INFINITY);
    assert(Pg.date_from_civil(BIG, 1, -BIG - 1).days == Pg.DATE_INFINITY);

    assert(Pg.timestamp_from_civil(2000, 1, 1, 24).microseconds == Pg.timestamp_from_civil(2000, 1, 2).microseconds);
    assert(Pg.timestamp_from_civil(2000, 1, 1, 0, 0, 0, -1).microseconds == -1);
    assert(Pg.timestamp_from_civil(2000, 1, 1 + 1_000_000_000_000, -24_000_000_000_000).microseconds == 0);
    assert(Pg.timestamp_from_civil(2000, 1, 1, 0, 0, 0, BIG - 1).microseconds == BIG - 1);
    assert(Pg.timestamp_from_civil(2000, 1, 1, 0, 0, 0, -BIG).microseconds == -BIG);

    assert(Pg.timestamp_from_civil(300_000, 1, 1).microseconds == Pg.TIMESTAMP_INFINITY);
    assert(Pg.timestamp_from_civil(-300_000, 1, 1).microseconds == Pg.TIMESTAMP_MINUS_INFINITY);
    assert(Pg.timestamp_from_civil(2000, 1, 1, 0, 0, 0, BIG).microseconds == Pg.TIMESTAMP_INFINITY);
    assert(Pg.timestamp_from_civil(2000, 1, 1, 0, 0, 0, -BIG - 1).microseconds == Pg.TIMESTAMP_MINUS_INFINITY);
    assert(Pg.timestamp_from_civil(2000, 1, 1, BIG, BIG, BIG, BIG).microseconds == Pg.TIMESTAMP_INFINITY);
    assert(Pg.timestamp_from_civil(BIG, BIG, BIG).microseconds == Pg.TIMESTAMP_INFINITY);
    assert(Pg.timestamp_from_civil(6_000_000, 1, 1).microseconds == Pg.TIMESTAMP_INFINITY);
}

test_calendar :: () {
    // The span arithmetic below uses the module's operators.
    using Pg;

    assert(Pg.date_from_civil(2000, 1, 1).days == 0);
    assert(Pg.date_from_civil(1970, 1, 1).days == -10_957);
    assert(Pg.date_from_civil(2024, 2, 29).days == 8_825);
    year, month, day := Pg.civil_from_date(.{ 8_825 });

    assert(year == 2024 && month == 2 && day == 29);

    // Every day for a few centuries either side round-trips, including year 0 (1 BC).
    for days: -800_000..800_000 {
        if days % 997 continue;
        y, m, d := Pg.civil_from_date(.{ cast(s32) days });
        assert(Pg.date_from_civil(y, m, d).days == days);
        assert(m >= 1 && m <= 12 && d >= 1 && d <= 31);
    }

    t := Pg.timestamp_from_unix_microseconds(0);

    assert(t.microseconds == -946_684_800_000_000 && Pg.unix_microseconds(t) == 0);
    assert(Pg.timestamp_from_civil(2000, 1, 2, 0, 0, 1).microseconds == 86_401_000_000);
    assert(Pg.now().microseconds > Pg.timestamp_from_civil(2020, 1, 1).microseconds);

    // arithmetic with spans
    noon := Pg.timestamp_from_civil(2024, 3, 15, 12);

    assert((noon + Pg.days(1)).microseconds == Pg.timestamp_from_civil(2024, 3, 16, 12).microseconds);
    assert((noon - Pg.days(15)).microseconds == Pg.timestamp_from_civil(2024, 2, 29, 12).microseconds);
    assert((noon + Pg.hours(13)).microseconds == Pg.timestamp_from_civil(2024, 3, 16, 1).microseconds);
    assert((noon - Pg.minutes(90)).microseconds == Pg.timestamp_from_civil(2024, 3, 15, 10, 30).microseconds);
    assert((noon + Pg.seconds(-1)).microseconds == Pg.timestamp_from_civil(2024, 3, 15, 11, 59, 59).microseconds);
    assert((Pg.days(1) + noon).microseconds == (noon + Pg.days(1)).microseconds);
    assert((Pg.now() - Pg.days(7)).microseconds < Pg.now().microseconds);

    span := Pg.days(2) + Pg.hours(3) - Pg.minutes(30);

    assert(span.days == 2 && span.microseconds == 9_000_000_000 && (-span).days == -2);

    // months clamp to the end of a shorter month, and negative ones borrow from the year
    end_of_january := Pg.timestamp_from_civil(2024, 1, 31, 8, 30);
    step: Pg.Sql_Interval;
    step.months = 1;

    assert((end_of_january + step).microseconds == Pg.timestamp_from_civil(2024, 2, 29, 8, 30).microseconds);

    step.months = -2;

    assert((end_of_january + step).microseconds == Pg.timestamp_from_civil(2023, 11, 30, 8, 30).microseconds);

    step.months = 13;

    assert((Pg.timestamp_from_civil(2023, 1, 31) + step).microseconds == Pg.timestamp_from_civil(2024, 2, 29).microseconds);

    // infinity stays infinity
    forever: Pg.Timestamp;
    forever.microseconds = Pg.TIMESTAMP_INFINITY;

    assert((forever - Pg.days(1)).microseconds == Pg.TIMESTAMP_INFINITY);
}

test_numerics :: () {
    n, ok := Pg.numeric_to_s64(.{ "-123.99" });

    assert(ok && n == -123);
    n, ok = Pg.numeric_to_s64(.{ "99999999999999999999" });
    assert(!ok);
    n, ok = Pg.numeric_to_s64(.{ "NaN" });
    assert(!ok);
    f: float64;
    f, ok = Pg.numeric_to_float64(.{ "1.25" });
    assert(ok && f == 1.25);
    f, ok = Pg.numeric_to_float64(.{ "-Infinity" });
    assert(ok && f < 0 && f * 0 != f * 0);
    assert(Pg.or_else(Pg.Nullable(s64).{ null = true }, 7) == 7);
    assert(Pg.or_else(Pg.some(3), 7) == 3);
}

// A mistyped migrations folder is a problem, not a project with no migrations.
test_missing_migrations_folder :: () {
    migrations, problem := Pg.read_migrations("/no/such/migrations");

    assert(!migrations.count && contains(problem, "no migrations folder"), "'%'", problem);
}

// A project without migrations has no schema database: its queries are checked against the server's own.
test_schema_target_without_migrations :: () {
    schemas: Pg.Schema_Databases;
    target, problem := Pg.schema_target(*schemas, null, .{}, "");

    assert(!problem && !target.database && !target.failed && !target.built, "'%'", problem);
}

// A value is in temporary storage, as documented: reading one leaves nothing on the heap.
heap_allocations: s64;
heap: Allocator;

counting_heap :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .ALLOCATE heap_allocations += 1;

    return heap.proc(mode, size, old_size, old_memory, heap.data);
}

test_dotenv_is_temporary :: () {
    heap = context.allocator;

    push_allocator(counting_heap, null);

    value, found := Pg.dotenv_value("A=\"quoted\\nvalue\"", "A");

    assert(found && value == "quoted\nvalue", "'%'", value);
    assert(!heap_allocations, "% allocations on the heap", heap_allocations);
}

//= stdout
//| ok
//= stderr
