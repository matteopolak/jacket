// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Handshakes on loopback, checked against the protocol documents: the alert numbers and names of
// RFC 8446 section 6, the alerts a failed handshake sends, ALPN (RFC 7301) and SNI (RFC 6066
// section 3). The certificates are the test-only ones in fixtures.
#import "Basic";
#import "Extensions/Testing";
// support/suite.jai (the Io, Tls and fixture helpers) is loaded by host-names.jai: the test files of
// this folder are built as one module, which loads it once.

Probe :: struct {
    kind: Tls.Tls_Error_Kind;
    client_alert: u8;
    server_alert: u8;
    flags: u32;
    server_kind: Tls.Tls_Error_Kind;
    sni: string;
    alpn: string;
    server_alpn: string;
    text: string;
}

probes: [17] Probe;

// One handshake of `server_file`'s certificate with a client trusting `roots`.
probe :: (slot: int, server_file: string, name: string, min := Tls.Tls_Version.TLS_1_2, max := Tls.Tls_Version.TLS_1_3, client_max := Tls.Tls_Version.TLS_1_3, server_alpn: [] string = .[], client_alpn: [] string = .[], verify_name := true) {
    server_config := make_config(server_file, "", server_alpn, min, max);
    client_config := make_config("", "ca", client_alpn, .TLS_1_2, ifx client_max != .TLS_1_3 then client_max else max);

    client_config.verify_name = verify_name;

    init(*server_config);

    config_error := Tls.tls_config_init(*client_config);

    if config_error.kind != .NONE {
        probes[slot] = .{ kind = config_error.kind, text = copy_string(Tls.error_text(config_error)) };

        Tls.tls_config_free(*server_config);

        return;
    }

    pair := connect_pair(*server_config, *client_config, name);

    result: Probe;

    result.kind = pair.client.error.kind;
    result.client_alert = pair.client.error.alert;
    result.server_alert = pair.server.error.alert;
    result.flags = pair.client.error.verify_flags;
    result.server_kind = pair.server.error.kind;
    result.text = copy_string(Tls.error_text(pair.client.error));

    if pair.server.stream result.sni = copy_string(Tls.server_name(pair.server.stream));
    if pair.client.stream result.alpn = copy_string(Tls.alpn_protocol(pair.client.stream));
    if pair.server.stream result.server_alpn = copy_string(Tls.alpn_protocol(pair.server.stream));

    probes[slot] = result;

    close_pair(*pair);

    Tls.tls_config_free(*server_config);
    Tls.tls_config_free(*client_config);
}

// RFC 8446 section 6 (and the registry it points to, with the alerts of RFC 5246 and RFC 6066 that
// TLS 1.3 no longer sends): the description numbers and their names. Every other number has none.
Alert :: struct {
    number: u8;
    name: string;
}

ALERTS :: Alert.[
    .{ 0, "close_notify" }, .{ 10, "unexpected_message" }, .{ 20, "bad_record_mac" },
    .{ 21, "decryption_failed" }, .{ 22, "record_overflow" }, .{ 30, "decompression_failure" },
    .{ 40, "handshake_failure" }, .{ 41, "no_certificate" }, .{ 42, "bad_certificate" },
    .{ 43, "unsupported_certificate" }, .{ 44, "certificate_revoked" }, .{ 45, "certificate_expired" },
    .{ 46, "certificate_unknown" }, .{ 47, "illegal_parameter" }, .{ 48, "unknown_ca" },
    .{ 49, "access_denied" }, .{ 50, "decode_error" }, .{ 51, "decrypt_error" },
    .{ 60, "export_restriction" }, .{ 70, "protocol_version" }, .{ 71, "insufficient_security" },
    .{ 80, "internal_error" }, .{ 86, "inappropriate_fallback" }, .{ 90, "user_canceled" },
    .{ 100, "no_renegotiation" }, .{ 109, "missing_extension" }, .{ 110, "unsupported_extension" },
    .{ 111, "certificate_unobtainable" }, .{ 112, "unrecognized_name" },
    .{ 113, "bad_certificate_status_response" }, .{ 114, "bad_certificate_hash_value" },
    .{ 115, "unknown_psk_identity" }, .{ 116, "certificate_required" }, .{ 120, "no_application_protocol" },
];

alert_names_follow_the_registry :: () {
    for ALERTS expect_equal(Tls.alert_name(it.number), it.name, tprint("alert %", it.number));

    // 121 (ech_required) was assigned after this module was written; leave it out.
    for 0..255 {
        known := false;

        for alert: ALERTS if alert.number == it known = true;

        if !known && it != 121 expect_equal(Tls.alert_name(cast(u8) it), "", tprint("alert %", it));
    }
} @test

repeated :: (byte: u8, count: int) -> string {
    data := cast(*u8) alloc(count);

    for 0..count - 1 data[it] = byte;

    return .{ count, data };
}

// 253 characters in labels of 62: the longest a host name can be (RFC 1035 section 2.3.4).
join_labels :: () -> string {
    name := repeated(#char "a", 253);

    for 0..2 name.data[(it + 1) * 63 - 1] = #char ".";

    return name;
}

// Strings the probes need; they outlive the test that makes them, so none is in temporary storage.
long_protocol: string;
long_name: string;
too_long_name: string;
protocol_with_zero: string;

// Frees what the last `run_probes` made. A test calls it when it is done with the probes.
free_probes :: () {
    for *probe: probes {
        free(probe.sni.data);
        free(probe.alpn.data);
        free(probe.server_alpn.data);
        free(probe.text.data);
        probe.* = .{};
    }

    free(long_protocol.data);
    free(long_name.data);
    free(too_long_name.data);
}

run_probes :: () {
    long_protocol = repeated(#char "p", 255);
    long_name = join_labels();
    too_long_name = repeated(#char "n", 300);
    protocol_with_zero = "a\0b";

    // The alerts a failed handshake carries (TLS 1.2: mbedTLS' own early alerts in 1.3 are sealed
    // with keys its peer does not use yet) and what the client reports of the certificate.
    probe(0, "expired", "localhost", max = .TLS_1_2);
    probe(1, "wrong_name", "localhost", max = .TLS_1_2);
    probe(2, "unknown", "localhost", max = .TLS_1_2);
    probe(3, "server", "localhost", max = .TLS_1_2, server_alpn = .["h2"], client_alpn = .["spdy"]);
    probe(4, "server", "localhost", server_alpn = .["h2"], client_alpn = .["spdy"]);
    probe(5, "server", "localhost", min = .TLS_1_3, client_max = .TLS_1_2);

    // The server name the client sends.
    probe(6, "server", "127.0.0.1");
    probe(7, "server", "::1");
    probe(8, "server", "localhost.");
    probe(9, "server", "", verify_name = false);
    probe(10, "server", "LocalHost", verify_name = false);
    probe(11, "server", long_name, verify_name = false);
    probe(12, "server", too_long_name, verify_name = false);

    // ALPN protocol names.
    probe(13, "server", "localhost", server_alpn = .[long_protocol, "h2"], client_alpn = .["x", long_protocol]);
    probe(14, "server", "localhost", server_alpn = .["h2"], client_alpn = .["H2"]);
    probe(15, "server", "localhost", server_alpn = .["http/1.1", "h2"], client_alpn = .["h2", "http/1.1"]);
    probe(16, "server", "localhost", server_alpn = .["a"], client_alpn = .[protocol_with_zero]);
}

failed_handshakes_send_the_alert_the_rfc_names :: () {
    Io.io_run(run_probes);
    defer free_probes();

    // RFC 8446 section 6.2 (RFC 5246 section 7.2.2 for TLS 1.2): certificate_expired, bad_certificate
    // and unknown_ca; the client's verify flags are mbedTLS's X509_BADCERT_EXPIRED, _CN_MISMATCH and
    // _NOT_TRUSTED (1, 4, 8).
    expect_equal(probes[0].kind, Tls.Tls_Error_Kind.VERIFY);
    expect_equal(probes[0].server_alert, 45);
    expect_equal(probes[0].flags, 1);
    expect_equal(probes[1].server_alert, 42);
    expect_equal(probes[1].flags, 4);
    expect_equal(probes[2].server_alert, 48);
    expect_equal(probes[2].flags, 8);

    // RFC 7301 section 3.2: no common protocol is a no_application_protocol alert, in both versions.
    for 3..4 {
        expect_equal(probes[it].kind, Tls.Tls_Error_Kind.HANDSHAKE, tprint("probe %", it));
        expect_equal(probes[it].client_alert, 120, tprint("probe %", it));
        expect(has(probes[it].text, "no_application_protocol"), probes[it].text);
    }

    // RFC 8446 section 4.2.1: a server that cannot use the client's versions says protocol_version.
    expect_equal(probes[5].kind, Tls.Tls_Error_Kind.HANDSHAKE);
    expect_equal(probes[5].client_alert, 70);
} @test

// RFC 6066 section 3: the server name is a host name in ASCII "without a trailing dot", and literal
// IPv4 and IPv6 addresses are not permitted in it. A client without a name sends no extension.
server_name_follows_rfc_6066 :: () {
    Io.io_run(run_probes);
    defer free_probes();

    // The checks still pass for the address (it is in the certificate's iPAddress entries) and for
    // the name with the dot of a fully qualified name.
    for 6..8 expect_equal(probes[it].kind, Tls.Tls_Error_Kind.NONE, tprint("probe %: %", it, probes[it].text));

    expect_equal(probes[6].sni, "", "an IPv4 address is not sent");
    expect_equal(probes[7].sni, "", "an IPv6 address is not sent");
    expect_equal(probes[8].sni, "localhost", "no trailing dot");
    expect_equal(probes[9].sni, "");
    expect_equal(probes[10].sni, "LocalHost");

    // The longest name a host name can be (RFC 1035: 253 characters) arrives whole.
    expect_equal(probes[11].kind, Tls.Tls_Error_Kind.NONE);
    expect_equal(probes[11].sni, long_name);

    // One that cannot be sent is refused, not cut.
    expect_equal(probes[12].kind, Tls.Tls_Error_Kind.CONFIG);
} @test

// RFC 7301 section 3.1: a protocol name is 1 to 255 bytes of opaque data, the server picks one of
// the client's, and names are compared byte by byte.
alpn_names_follow_rfc_7301 :: () {
    Io.io_run(run_probes);
    defer free_probes();

    expect_equal(probes[13].kind, Tls.Tls_Error_Kind.NONE, probes[13].text);
    expect_equal(probes[13].alpn, long_protocol);
    expect_equal(probes[13].server_alpn, long_protocol);

    expect_equal(probes[14].kind, Tls.Tls_Error_Kind.HANDSHAKE, "H2 is not h2");
    expect_equal(probes[14].client_alert, 120);

    expect_equal(probes[15].kind, Tls.Tls_Error_Kind.NONE);
    expect_equal(probes[15].alpn, probes[15].server_alpn, "both sides name the same protocol");
    expect(probes[15].alpn == "h2" || probes[15].alpn == "http/1.1", probes[15].alpn);

    // The library takes protocol names as C strings, so a name with a zero byte in it cannot be
    // sent whole: the config is refused, rather than offering "a" for "a\0b".
    expect_equal(probes[16].kind, Tls.Tls_Error_Kind.CONFIG, "a name with a zero byte");
} @test
