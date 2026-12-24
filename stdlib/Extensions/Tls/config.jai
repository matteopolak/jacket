// The settings of a TLS endpoint: who it is (certificate and key), who it trusts (roots), and which
// protocol versions and ALPN protocols it speaks. A config is built once with `tls_config_init`
// and then shared by every connection and every scheduler thread; nothing changes in it afterwards.

// A TLS protocol version, for `Tls_Config.min_version` and `max_version`: the range a client offers or a server accepts.
// The defaults are the whole range, `TLS_1_2` to `TLS_1_3`, and the version that was settled on is reported by
// `version(stream)` as `"TLSv1.2"` or `"TLSv1.3"`. Older versions are not supported. `tls_config_init` fails with `.CONFIG` when the range
// is empty (`min_version` above `max_version`).
//
// ```jai
// config: Tls_Config;
// config.min_version = .TLS_1_3;
// config.max_version = .TLS_1_2;
//
// error := tls_config_init(*config);
// assert(error.kind == .CONFIG);
// ```
Tls_Version :: enum u8 {
    TLS_1_2;
    TLS_1_3;
}

// Decides whether to trust a peer's certificate chain, instead of mbedTLS's own verification. `chain`
// is the peer's certificates in DER, its own first; `server_name` is what the client asked for (empty
// on the server). Returns "" to accept, or why the chain is rejected. It runs on the fiber that is
// doing the handshake, after the handshake itself succeeded, and may wait.
Tls_Verify_Proc :: #type (chain: [][] u8, server_name: string, data: *void) -> string;

// Gets one line of the NSS key log format (no newline), such as
// `CLIENT_HANDSHAKE_TRAFFIC_SECRET <client random> <secret>`, in hex.
Tls_Key_Log_Proc :: #type (line: string, data: *void);

// Zero-initialised, a config is a client that verifies servers against the system's roots. Fill in
// the fields you need, then call [tls_config_init].
//
// ```jai,no_run
// client: Tls_Config;
// client.alpn = .["h2", "http/1.1"];
// assert(tls_config_init(*client).kind == .NONE);
// defer tls_config_free(*client);
// ```
Tls_Config :: struct {
    // Server (and, for a client that must prove who it is, client): the certificate chain as PEM,
    // the endpoint's own certificate first, and its private key: PEM or DER (PKCS#8, PKCS#1 or
    // SEC1; the name `_pem` is kept from when only PEM was read). `private_key_password` decrypts
    // an encrypted PKCS#8 key (PBES2 with PBKDF2 and AES or 3DES) or an OpenSSL-style encrypted
    // PEM one; empty for a key that is not encrypted.
    certificate_chain_pem: string;
    private_key_pem: string;
    private_key_password: string;

    // The certificate authorities to trust, as PEM (any number of certificates). Empty: the system's
    // (macOS and Windows use their own trust stores). They must be authorities: the server's own certificate listed
    // here does not make a client trust it unless it is self-signed (the usual rule), so a certificate that a CA signed is
    // trusted by giving that CA, or an intermediate (see `root_must_be_self_signed`).
    roots_pem: string;

    // Certificate revocation lists as PEM (any number, or one DER), for the server's certificate on a
    // client and for the clients' on a server with `client_auth`. That certificate must be covered:
    // if no list in here was issued by its issuer, or one lists the certificate, the connection
    // fails. Lists for the other certificates of a chain are used when present. A client on macOS or
    // Windows needs `roots_pem` with it.
    crl_pem: string;

    // The protocols to offer (client) or accept (server) through ALPN, most preferred first:
    // `.["h2", "http/1.1"]`; each name is 1 to 255 bytes with no zero byte. Empty: no ALPN extension.
    // A server that has a list and a client that offers protocols but none in common fails the
    // handshake.
    alpn: [] string;

    // Client: check the server's certificate chain and name. Turning it off makes the connection
    // open to anyone in the middle; it exists for tests and for talking to devices on a private
    // network, and is never the default.
    verify := true;

    // Client: check that the server's certificate is for the name `tls_connect` is given. Off, the
    // chain is still checked, and the name is still sent as SNI. For callers that match the name
    // by their own rules (a database's, say); with `verify_proc` or the system's verifier on
    // macOS and Windows the name is simply not passed on.
    verify_name := true;

    // With `roots_pem`, or on a server with `client_auth`: the chain must end in a self-signed certificate of the roots.
    // Otherwise any certificate listed there is a trust anchor, intermediate CAs included (the
    // library's rule); OpenSSL-based clients need the root, and this option gives that behaviour.
    root_must_be_self_signed := false;

    // Server: ask the client for a certificate and check it against `roots_pem` (or the system's
    // roots on Linux). Clients without a valid certificate fail the handshake. With `verify_proc`,
    // that procedure judges the client's chain instead.
    client_auth := false;

    min_version := Tls_Version.TLS_1_2;
    max_version := Tls_Version.TLS_1_3;

    // Replaces mbedTLS's check of the peer's chain (`roots_pem` and the system roots are then not
    // used for verification, and `crl_pem` is not either). The system verifiers of macOS and Windows are
    // this mechanism too.
    verify_proc: Tls_Verify_Proc;
    verify_data: *void;

    // Client: called with each secret a handshake derives, as a key log line that tools such as
    // Wireshark read to decrypt a capture. For debugging only: the lines decrypt the connection.
    key_log_proc: Tls_Key_Log_Proc;
    key_log_data: *void;

    // Set by `tls_config_init` (its type is internal to the module): do not touch it, and do not
    // copy a config after that.
    native: *Tls_Native;
}

#scope_module

// What a config builds: one mbedTLS configuration for each side, and the objects they point to.
Tls_Native :: struct {
    client: *mbedtls_ssl_config;
    server: *mbedtls_ssl_config;
    // Why there is no `client` (no system roots): `tls_connect` returns it.
    client_error: Tls_Error;

    own_chain: *mbedtls_x509_crt;
    own_key: *mbedtls_pk_context;
    roots: *mbedtls_x509_crt;
    crl: *mbedtls_x509_crl;
    check_name: bool;
    // The library judges the name (the chain is checked by it, not by `verify_proc` or the system).
    name_in_library: bool;

    // Which `tls_config_init` built this: never repeated in a process, unlike an address.
    generation: u64;

    // The ALPN names as C strings and the list mbedTLS holds on to: names, then a null.
    alpn_names: [..] *u8;
    alpn_list: [..] *u8;

    // For a client: checks the chain after the handshake. Null: mbedTLS has checked it (or no check).
    external_verify: Tls_Verify_Proc;
    external_data: *void;
    // The server's `verify_proc`, for the clients' chains.
    client_verify: Tls_Verify_Proc;
    client_verify_data: *void;
}

#scope_export

// Parses the certificates and keys and builds the mbedTLS configurations. Call it once before the
// first connection; the config must stay where it is and outlive every stream made from it.
// Returns `.CONFIG` with a reason for a certificate or key that does not parse, a version range
// that is empty, or a server certificate without its key. A config with no certificate is a
// client; one with a certificate and key can also accept.
//
// - config: the filled-in config. The native state is attached to it.
//
// ```jai,no_run
// config: Tls_Config; // a client, trusting the system's roots
// error := tls_config_init(*config);
// assert(error.kind == .NONE, "%", error_text(error));
// tls_config_free(*config);
// ```
tls_config_init :: (config: *Tls_Config) -> Tls_Error {
    if config.native return .{};

    status := jai_tls_init();

    if status != 0 return make_error(.CONFIG, "mbedTLS could not start", status);

    native := New(Tls_Native);

    native.generation = atomic_add(*config_generations, cast(u64) 1) + 1;

    error := build_native(config, native);

    if error.kind != .NONE {
        release_native(native);

        return error;
    }

    config.native = native;

    return .{};
}

// Releases what `tls_config_init` built. Streams made from the config must be closed first.
//
// - config: the config to release. It can be initialised again afterwards.
//
// ```jai,no_run
// config: Tls_Config;
// tls_config_init(*config);
// tls_config_free(*config);
// ```
tls_config_free :: (config: *Tls_Config) {
    if !config.native return;

    release_native(config.native);

    config.native = null;
}

// Takes the setup out of a config and leaves the config freed (as after `tls_config_free`), so the setup can outlive
// the config while streams made from it are still open on other threads. Free it with `tls_detached_free` once the last
// of them is closed. A pool that frees configs for several threads uses this.
//
// - config: the config to take the setup from.
//
// Returns the setup, or null for a config that was not set up.
//
// ```jai,no_run
// config: Tls_Config;
// tls_config_init(*config);
// setup := tls_config_detach(*config);
// assert(config.native == null);
// tls_detached_free(setup);
// ```
tls_config_detach :: (config: *Tls_Config) -> *void {
    native := config.native;

    config.native = null;

    return native;
}

// Frees a setup that `tls_config_detach` returned. Every stream made from it must be closed first. Null is fine.
//
// - setup: what `tls_config_detach` returned.
tls_detached_free :: (setup: *void) {
    if !setup return;

    release_native(cast(*Tls_Native) setup);
}

// Which setup the config is in: every `tls_config_init` that succeeds gives a new number, and 0 means not set up.
// A pool that keys connections by a config's address can add this to tell the config from a later one at the same address.
//
// - config: the config to ask about.
//
// ```jai,no_run
// config: Tls_Config;
// assert(tls_config_generation(*config) == 0);
// tls_config_init(*config);
// first := tls_config_generation(*config);
// tls_config_free(*config);
// tls_config_init(*config);
// assert(first != 0 && tls_config_generation(*config) != first);
// tls_config_free(*config);
// ```
tls_config_generation :: (config: *Tls_Config) -> u64 {
    if !config || !config.native return 0;

    return config.native.generation;
}

// Whether `tls_accept` works with this config: it was set up, and has a certificate and key.
//
// - config: the config to check.
//
// ```jai,no_run
// client: Tls_Config;
// tls_config_init(*client);
// assert(!can_accept(*client)); // no certificate and key
// tls_config_free(*client);
// ```
can_accept :: (config: *Tls_Config) -> bool {
    return config.native != null && config.native.server != null;
}

#scope_module

config_generations: u64;

SYSTEM_VERIFIER :: OS == .MACOS || OS == .WINDOWS;

version_number :: (version: Tls_Version) -> mbedtls_ssl_protocol_version {
    return ifx version == .TLS_1_3 then mbedtls_ssl_protocol_version.TLS1_3 else mbedtls_ssl_protocol_version.TLS1_2;
}

parse_certificates :: (text: string, what: string) -> *mbedtls_x509_crt, Tls_Error {
    crt := jai_tls_crt_new();

    if !crt return null, make_error(.CONFIG, "out of memory");

    status := jai_tls_crt_parse(crt, text.data, cast(u64) text.count);

    if status != 0 {
        jai_tls_crt_free(crt);

        if status > 0 return null, make_error(.CONFIG, tprint("% certificates in the % could not be parsed", status, what));

        return null, make_error(.CONFIG, tprint("the %: %", what, library_message(status)), status);
    }

    return crt, .{};
}

build_native :: (config: *Tls_Config, native: *Tls_Native) -> Tls_Error {
    if config.min_version > config.max_version {
        return make_error(.CONFIG, "min_version is above max_version");
    }

    if (config.certificate_chain_pem.count > 0) != (config.private_key_pem.count > 0) {
        return make_error(.CONFIG, "certificate_chain_pem and private_key_pem go together");
    }

    error: Tls_Error;

    if config.certificate_chain_pem.count > 0 {
        native.own_chain, error = parse_certificates(config.certificate_chain_pem, "certificate chain");

        if error.kind != .NONE return error;

        native.own_key = jai_tls_pk_new();

        if !native.own_key return make_error(.CONFIG, "out of memory");

        status := jai_tls_pk_parse(native.own_key, config.private_key_pem.data, cast(u64) config.private_key_pem.count, config.private_key_password.data, cast(u64) config.private_key_password.count);

        if status != 0 {
            error = make_error(.CONFIG, tprint("the private key: %", library_message(status)), status);
            error.wrong_key_password = status == MBEDTLS_ERR_PK_PASSWORD_MISMATCH || status == MBEDTLS_ERR_PK_PASSWORD_REQUIRED || config.private_key_password.count > 0;

            return error;
        }
    }

    native.check_name = config.verify_name;

    if config.crl_pem.count > 0 {
        native.crl = jai_tls_crl_new();

        if !native.crl return make_error(.CONFIG, "out of memory");

        status := jai_tls_crl_parse(native.crl, config.crl_pem.data, cast(u64) config.crl_pem.count);

        if status != 0 return make_error(.CONFIG, tprint("the revocation lists could not be read: %", library_message(status)), status);
    }

    if config.roots_pem.count > 0 {
        native.roots, error = parse_certificates(config.roots_pem, "roots");

        if error.kind != .NONE return error;
    }

    for name: config.alpn {
        if name.count == 0 || name.count > 255 return make_error(.CONFIG, "an ALPN name is empty or longer than 255 bytes");

        // The library takes the names as C strings: a zero byte would end one early.
        for byte: name if byte == 0 return make_error(.CONFIG, "an ALPN name has a zero byte in it");

        array_add(*native.alpn_names, to_c_string(name));
        array_add(*native.alpn_list, native.alpn_names[native.alpn_names.count - 1]);
    }

    if native.alpn_list.count > 0 array_add(*native.alpn_list, null);

    min := version_number(config.min_version);
    max := version_number(config.max_version);

    error = build_client(config, native, min, max);

    if error.kind != .NONE return error;

    if native.own_chain {
        error = build_server(config, native, min, max);

        if error.kind != .NONE return error;
    }

    return .{};
}

build_client :: (config: *Tls_Config, native: *Tls_Native, min: mbedtls_ssl_protocol_version, max: mbedtls_ssl_protocol_version) -> Tls_Error {
    status: s32;

    conf := jai_tls_conf_new(1, min, max, *status);

    if !conf return make_error(.CONFIG, "the mbedTLS client configuration failed", status);

    if native.own_chain {
        status = mbedtls_ssl_conf_own_cert(conf, native.own_chain, native.own_key);

        if status != 0 {
            jai_tls_conf_free(conf);

            return from_library(.CONFIG, status);
        }
    }

    if !config.verify {
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_NONE);
    } else if config.verify_proc {
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_OPTIONAL);

        native.external_verify = config.verify_proc;
        native.external_data = config.verify_data;
    } else if native.roots {
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_REQUIRED);
        mbedtls_ssl_conf_ca_chain(conf, native.roots, native.crl);
        native.name_in_library = config.verify_name;
        jai_tls_conf_verify(conf, native.roots, native.crl, cast(s32) ifx config.verify_name then 0 else 1, cast(s32) ifx config.root_must_be_self_signed then 1 else 0);
    } else #if SYSTEM_VERIFIER {
        if native.crl {
            jai_tls_conf_free(conf);

            native.client_error = make_error(.CONFIG, "crl_pem needs roots_pem here: the system's verifier does not read it");

            return .{};
        }

        // The operating system's verifier has the last word (see trust_*.jai).
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_OPTIONAL);

        native.external_verify = system_verify;
    } else {
        system_roots := jai_tls_system_roots();

        if !system_roots {
            jai_tls_conf_free(conf);

            native.client_error = make_error(.CONFIG, "no system root certificates were found (set SSL_CERT_FILE or SSL_CERT_DIR, or give roots_pem)");

            return .{};
        }

        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_REQUIRED);
        mbedtls_ssl_conf_ca_chain(conf, system_roots, native.crl);
        native.name_in_library = config.verify_name;
        jai_tls_conf_verify(conf, system_roots, native.crl, cast(s32) ifx config.verify_name then 0 else 1, cast(s32) ifx config.root_must_be_self_signed then 1 else 0);
    }

    if native.alpn_list.count > 0 {
        status = mbedtls_ssl_conf_alpn_protocols(conf, native.alpn_list.data);

        if status != 0 {
            jai_tls_conf_free(conf);

            return from_library(.CONFIG, status);
        }
    }

    native.client = conf;

    return .{};
}

build_server :: (config: *Tls_Config, native: *Tls_Native, min: mbedtls_ssl_protocol_version, max: mbedtls_ssl_protocol_version) -> Tls_Error {
    status: s32;

    conf := jai_tls_conf_new(0, min, max, *status);

    if !conf return make_error(.CONFIG, "the mbedTLS server configuration failed", status);

    status = mbedtls_ssl_conf_own_cert(conf, native.own_chain, native.own_key);

    if status != 0 {
        jai_tls_conf_free(conf);

        return from_library(.CONFIG, status);
    }

    if config.client_auth && config.verify_proc {
        // The procedure judges the chain after the handshake, so no authorities are needed here.
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_OPTIONAL);

        native.client_verify = config.verify_proc;
        native.client_verify_data = config.verify_data;
    } else if config.client_auth {
        trust := native.roots;

        #if !SYSTEM_VERIFIER {
            if !trust trust = jai_tls_system_roots();
        }

        if !trust {
            jai_tls_conf_free(conf);

            return make_error(.CONFIG, "client_auth needs roots_pem to check the clients' certificates against");
        }

        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_REQUIRED);
        mbedtls_ssl_conf_ca_chain(conf, trust, native.crl);
        // A client's certificate names no host; the rest is checked as a server's is.
        jai_tls_conf_verify(conf, trust, native.crl, 1, cast(s32) ifx config.root_must_be_self_signed then 1 else 0);
    } else {
        mbedtls_ssl_conf_authmode(conf, MBEDTLS_SSL_VERIFY_NONE);
    }

    if native.alpn_list.count > 0 {
        status = mbedtls_ssl_conf_alpn_protocols(conf, native.alpn_list.data);

        if status != 0 {
            jai_tls_conf_free(conf);

            return from_library(.CONFIG, status);
        }
    }

    mbedtls_ssl_conf_sni(conf, sni_callback, null);

    native.server = conf;

    return .{};
}

release_native :: (native: *Tls_Native) {
    if native.client jai_tls_conf_free(native.client);
    if native.server jai_tls_conf_free(native.server);
    if native.own_chain jai_tls_crt_free(native.own_chain);
    if native.own_key jai_tls_pk_free(native.own_key);
    if native.roots jai_tls_crt_free(native.roots);
    if native.crl jai_tls_crl_free(native.crl);

    for native.alpn_names free(it);

    array_free(native.alpn_names);
    array_free(native.alpn_list);

    free(native);
}
