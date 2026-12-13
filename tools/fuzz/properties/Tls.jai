Io :: #import "Extensions/Io";
// The test-only certificates and keys of the module's tests (`SERVER_PEM`, `SERVER_KEY`, ...).
#load "../../../stdlib/Extensions/Tls/tests/fixtures/certs.jai";

// One DER element: tag, length (short or long form) and content.
der_element :: (tag: u8, content: [] u8) -> [] u8 {
    out: [..] u8;
    out.allocator = temp;
    array_add(*out, tag);

    if content.count < 128 array_add(*out, cast(u8) content.count);
    else if content.count < 256 {
        array_add(*out, 0x81);
        array_add(*out, cast(u8) content.count);
    } else {
        array_add(*out, 0x82);
        array_add(*out, cast(u8) (content.count >> 8));
        array_add(*out, cast,trunc(u8) content.count);
    }

    array_add(*out, ..content);

    return out;
}

der_join :: (parts: ..[] u8) -> [] u8 {
    out: [..] u8;
    out.allocator = temp;
    for parts array_add(*out, ..it);

    return out;
}

// A certificate shaped like the real thing: a subject with a common name and a subject alternative name with a DNS and an IP entry.
der_certificate :: (dns: string, common_name: string) -> [] u8 {
    oid_cn := u8.[0x06, 0x03, 0x55, 0x04, 0x03];
    oid_san := u8.[0x06, 0x03, 0x55, 0x1D, 0x11];
    ip := u8.[10, 0, 0, 1];

    name := der_element(0x30, der_join(oid_cn, der_element(0x0C, cast([] u8) common_name)));
    subject := der_element(0x30, der_element(0x31, name));
    general := der_join(der_element(0x82, cast([] u8) dns), der_element(0x87, ip));
    san := der_element(0x30, der_join(oid_san, der_element(0x04, der_element(0x30, general))));
    // [3] { SEQUENCE OF Extension }, and `san` is already one Extension.
    extensions := der_element(0xA3, der_element(0x30, san));

    empty := der_element(0x30, .[]);
    tbs := der_element(0x30, der_join(der_element(0xA0, u8.[0x02, 0x01, 0x02]), u8.[0x02, 0x01, 0x01], empty, empty, empty, subject, empty, extensions));

    return der_element(0x30, der_join(tbs, empty, u8.[0x03, 0x02, 0x00, 0x00]));
}

// Certificates with damaged bytes and lengths: the reader says no, or returns names that lie inside the input.
fuzz_tls_certificate_names :: (r: *Rng) {
    dns := ifx chance(r, 2) then "host.example" else gen(r, string);
    common := ifx chance(r, 2) then "cn.example" else gen(r, string);

    clean := der_certificate(dns, common);
    names: Target.Certificate_Names;

    ok := Target.certificate_names(clean, *names);

    assert(ok, "a well-formed certificate reads");
    assert(names.dns.count == 1 && names.dns[0] == dns, "the DNS name is read");
    assert(names.addresses.count == 1 && names.addresses[0].count == 4, "the IP address is read");
    Target.free_certificate_names(*names);

    damaged: [..] u8;
    damaged.allocator = temp;
    array_add(*damaged, ..clean);

    for 0..below(r, 4) {
        if damaged.count == 0 break;

        at := below(r, damaged.count);
        what := below(r, 4);

        if what == 0 damaged[at] ^= cast(u8) (1 << cast(u8) below(r, 8));
        else if what == 1 damaged[at] = gen(r, u8);
        else if what == 2 array_ordered_remove_by_index(*damaged, at);
        else damaged.count = at;
    }

    ok = Target.certificate_names(damaged, *names);

    if ok {
        low := cast(u64) damaged.data;
        high := low + cast(u64) damaged.count;

        for names.dns assert(it.count == 0 || (cast(u64) it.data >= low && cast(u64) it.data + cast(u64) it.count <= high), "a DNS name lies inside the input");
        for names.addresses assert(it.count == 0 || (cast(u64) it.data >= low && cast(u64) it.data + cast(u64) it.count <= high), "an address lies inside the input");
    }

    Target.free_certificate_names(*names);
}

// Arbitrary bytes are not certificates, and say so.
fuzz_tls_arbitrary_der :: (r: *Rng) {
    input := gen(r, string);
    names: Target.Certificate_Names;

    Target.certificate_names(.{ input.count, input.data }, *names);
    Target.free_certificate_names(*names);
}

// The peer of a handshake: `reply` is read in pieces of at most `piece` bytes, then the stream
// ends. What the local end writes is kept in `sent`.
Tls_Peer :: struct {
    reply: [] u8;
    at: s64;
    piece: s64;
    sent: [..] u8;
    server: bool;
    error: Target.Tls_Error;
}

tls_peer_read :: (data: *void, buffer: [] u8) -> s64, Io.Io_Error {
    peer := cast(*Tls_Peer) data;
    count := min(buffer.count, peer.reply.count - peer.at, peer.piece);

    if count <= 0 return 0, .NONE;

    memcpy(buffer.data, peer.reply.data + peer.at, count);
    peer.at += count;

    return count, .NONE;
}

tls_peer_write :: (data: *void, bytes: [] u8) -> s64, Io.Io_Error {
    peer := cast(*Tls_Peer) data;
    array_add(*peer.sent, ..bytes);
    return bytes.count, .NONE;
}

TLS_CONTENT_TYPES :: u8.[20, 21, 22, 23];

// Records shaped like the real thing (a content type, a TLS 1.0-1.3 version, a length and that
// many bytes), some with damaged headers, or plain bytes.
tls_random_records :: (r: *Rng) -> [] u8 {
    if chance(r, 4) return cast([] u8) gen(r, string);

    out: [..] u8;
    out.allocator = temp;

    for 0..below(r, 5) {
        body := gen(r, string);
        length := ifx chance(r, 8) then cast(int) gen(r, u16) else body.count;

        array_add(*out, ifx chance(r, 8) then gen(r, u8) else TLS_CONTENT_TYPES[below(r, TLS_CONTENT_TYPES.count)]);
        array_add(*out, 3);
        array_add(*out, ifx chance(r, 8) then gen(r, u8) else cast(u8) (1 + below(r, 4)));
        array_add(*out, cast(u8) (length >> 8));
        array_add(*out, cast,trunc(u8) length);
        array_add(*out, ..cast([] u8) body);
    }

    return out;
}

tls_handshake :: (peer: *Tls_Peer) {
    config: Target.Tls_Config;
    config.verify = false;

    if peer.server {
        config.certificate_chain_pem = SERVER_PEM;
        config.private_key_pem = SERVER_KEY;
    }

    error := Target.tls_config_init(*config);

    assert(error.kind == .NONE, "the test config is accepted");
    defer Target.tls_config_free(*config);
    reader := Io.Reader.{ data = peer, read_proc = tls_peer_read };
    writer := Io.Writer.{ data = peer, write_proc = tls_peer_write };
    stream: *Target.Tls_Stream;

    if peer.server stream, peer.error = Target.tls_accept(*config, reader, writer);
    else stream, peer.error = Target.tls_connect(*config, reader, writer, "localhost");

    if stream Target.close(stream, now = true);
}

// A handshake whose peer sends damaged or made-up records, in any split, as the client and as the
// server: it ends with an error instead of crashing or waiting, and everything it sent is whole
// records of a known content type and a TLS version, each within the protocol's size limit.
fuzz_tls_damaged_records :: (r: *Rng) {
    peer: Tls_Peer;
    peer.reply = tls_random_records(r);
    peer.piece = 1 + below(r, 64);
    peer.server = chance(r, 2);
    defer array_free(peer.sent);

    Io.io_run(tls_handshake, *peer);

    assert(peer.error.kind != .NONE, "made-up records do not complete a handshake");
    if !peer.server assert(peer.sent.count > 5 && peer.sent[0] == 22, "the client opens with a handshake record");

    at := 0;
    while at < peer.sent.count {
        assert(peer.sent.count - at >= 5, "a sent record has its whole header");
        type := peer.sent[at];
        length := ((cast(int) peer.sent[at + 3]) << 8) | cast(int) peer.sent[at + 4];

        assert(array_find(TLS_CONTENT_TYPES, type), "a sent record has a known content type");
        assert(peer.sent[at + 1] == 3 && peer.sent[at + 2] >= 1 && peer.sent[at + 2] <= 4, "a sent record is TLS");
        assert(length <= 16384 + 256, "a sent record is within the size limit");
        at += 5 + length;
        assert(at <= peer.sent.count, "a sent record is whole");
    }
}
