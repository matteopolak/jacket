// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// `certificate_names` on certificates assembled byte by byte (X.509 as in RFC 5280, section 4.1 and
// 4.2.1.6, DER as in ITU-T X.690): every kind of general name, the string types of a common name,
// long-form lengths, an old version 1 certificate, and certificates cut short. The signature and
// the key inside are placeholders: the function only reads names.
#import "Basic";
#import "Extensions/Testing";
Tls_Names :: #import "Extensions/Tls";

// Not named `Tls`: the test programs of this folder are built as one, and host-names.jai has that name.
// DER building. Everything lives in temporary storage: the tests switch to it, so nothing leaks.
tlv :: (tag: u8, parts: ..[] u8) -> [] u8 {
    length := 0;

    for parts length += it.count;

    out: [..] u8;

    array_add(*out, tag);

    if length < 0x80 {
        array_add(*out, cast(u8) length);
    } else if length < 0x100 {
        array_add(*out, 0x81);
        array_add(*out, cast(u8) length);
    } else {
        array_add(*out, 0x82);
        array_add(*out, cast(u8) (length >> 8));
        array_add(*out, cast(u8) (length & 0xff));
    }

    for parts for byte: it array_add(*out, byte);

    return out;
}

join_bytes :: (parts: ..[] u8) -> [] u8 {
    out: [..] u8;

    for parts for byte: it array_add(*out, byte);

    return out;
}

bytes_of :: (value: string) -> [] u8 {
    return .{ value.count, value.data };
}

// AttributeTypeAndValue for the attribute type `id` (the OID's content bytes).
attribute :: (id: [] u8, tag: u8, value: [] u8) -> [] u8 {
    return tlv(0x30, tlv(0x06, id), tlv(tag, value));
}

CN :: u8.[0x55, 0x04, 0x03];
ORGANIZATION :: u8.[0x55, 0x04, 0x0a];

// A name of single-valued relative distinguished names.
name_of :: (attributes: ..[] u8) -> [] u8 {
    out: [..] u8;

    for attributes for byte: tlv(0x31, it) array_add(*out, byte);

    return tlv(0x30, out);
}

extension :: (id: [] u8, critical: bool, value: [] u8) -> [] u8 {
    if critical return tlv(0x30, tlv(0x06, id), tlv(0x01, u8.[0xff]), tlv(0x04, value));

    return tlv(0x30, tlv(0x06, id), tlv(0x04, value));
}

SAN_ID :: u8.[0x55, 0x1d, 0x11];
BASIC_CONSTRAINTS_ID :: u8.[0x55, 0x1d, 0x13];

alternative_names :: (critical: bool, entries: ..[] u8) -> [] u8 {
    return extension(SAN_ID, critical, tlv(0x30, ..entries));
}

certificate_of :: (subject: [] u8, extensions: [][] u8, version_3 := true) -> [] u8 {
    algorithm := tlv(0x30, tlv(0x06, u8.[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]));
    key_info := tlv(0x30, tlv(0x30, tlv(0x06, u8.[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01])), tlv(0x03, u8.[0x00, 0x04]));
    validity := tlv(0x30, tlv(0x17, bytes_of("200101000000Z")), tlv(0x17, bytes_of("210101000000Z")));

    fields: [..] u8;

    if version_3 for byte: tlv(0xa0, tlv(0x02, u8.[0x02])) array_add(*fields, byte);

    for byte: join_bytes(tlv(0x02, u8.[0x01]), algorithm, name_of(), validity, subject, key_info) array_add(*fields, byte);

    if extensions.count > 0 for byte: tlv(0xa3, tlv(0x30, ..extensions)) array_add(*fields, byte);

    return tlv(0x30, tlv(0x30, fields), algorithm, tlv(0x03, u8.[0x00]));
}

names_of :: (der: [] u8, names: *Tls_Names.Certificate_Names) -> bool {
    return Tls_Names.certificate_names(der, names);
}

// RFC 5280, 4.2.1.6: only dNSName ([2]) and iPAddress ([7]) entries are names a host is matched
// against; the other kinds are skipped, and an iPAddress of any length but 4 (IPv4) and 16 (IPv6,
// RFC 5280 section 4.2.1.6) is not an address.
general_names_by_kind :: () {
    context.allocator = temp;

    der := certificate_of(name_of(), .[
        alternative_names(false,
            tlv(0x82, bytes_of("first.test")),
            tlv(0x81, bytes_of("someone@mail.test")),
            tlv(0x86, bytes_of("https://uri.test/")),
            tlv(0x82, bytes_of("second.test")),
            tlv(0x87, u8.[192, 0, 2, 1]),
            tlv(0x87, u8.[0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
            tlv(0xa4, name_of(attribute(CN, 0x0c, bytes_of("directory.test")))),
            tlv(0x87, u8.[1, 2, 3, 4, 5]),
            tlv(0x87, u8.[192, 0, 2, 0, 255, 255, 255, 0]),
            tlv(0x80, join_bytes(tlv(0x06, u8.[0x2a, 0x03]), tlv(0xa0, tlv(0x0c, bytes_of("other"))))),
            tlv(0x82, bytes_of("third.test"))),
    ]);

    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    expect_equal(names.dns, string.["first.test", "second.test", "third.test"]);
    require_equal(names.addresses.count, 2);
    expect_equal(names.addresses[0].count, 4);
    expect_equal(names.addresses[0][3], 1);
    expect_equal(names.addresses[1].count, 16);
    expect_equal(names.addresses[1][0], 0x20);
    expect_equal(names.addresses[1][15], 1);
    expect(!names.has_common_name);
} @test

// The extension may be marked critical, may follow other extensions and may be followed by more.
alternative_names_among_other_extensions :: () {
    context.allocator = temp;

    for critical: bool.[false, true] {
        der := certificate_of(name_of(), .[
            extension(BASIC_CONSTRAINTS_ID, true, tlv(0x30)),
            alternative_names(critical, tlv(0x82, bytes_of("a.test"))),
            extension(u8.[0x55, 0x1d, 0x0f], true, tlv(0x03, u8.[0x05, 0xa0])),
        ]);

        names: Tls_Names.Certificate_Names;

        require(names_of(der, *names));
        expect_equal(names.dns, string.["a.test"], tprint("critical %", critical));
    }
} @test

// A version 1 certificate has no [0] version and no extensions: only the common name.
version_one_certificate :: () {
    context.allocator = temp;

    der := certificate_of(name_of(attribute(CN, 0x0c, bytes_of("old.test"))), .[], false);

    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    expect(names.has_common_name && names.common_name == "old.test" && !names.common_name_unreadable);
    expect_equal(names.dns.count, 0);
    expect_equal(names.addresses.count, 0);
} @test

// The string types a common name can have (RFC 5280, appendix A.1: UTF8String 12, PrintableString
// 19, TeletexString 20, IA5String 22) are read; a BMPString (30) or UniversalString (28) is not.
common_name_string_types :: () {
    context.allocator = temp;

    for tag: u8.[0x0c, 0x13, 0x14, 0x16] {
        der := certificate_of(name_of(attribute(CN, tag, bytes_of("tagged.test"))), .[]);
        names: Tls_Names.Certificate_Names;

        require(names_of(der, *names));
        expect(names.has_common_name && names.common_name == "tagged.test" && !names.common_name_unreadable, tprint("tag %", tag));
    }

    for tag: u8.[0x1e, 0x1c, 0x04, 0x02] {
        der := certificate_of(name_of(attribute(CN, tag, u8.[0x61, 0x62, 0x63, 0x64])), .[]);
        names: Tls_Names.Certificate_Names;

        require(names_of(der, *names));
        expect(names.has_common_name && names.common_name_unreadable && names.common_name == "", tprint("tag % must be unreadable", tag));
    }
} @test

// A zero byte inside the common name makes it unreadable, so a name like "www.victim.test\0.evil.test"
// (the null prefix attack, Marlinspike, Black Hat 2009) is never taken for "www.victim.test".
common_name_with_a_zero_byte :: () {
    context.allocator = temp;

    der := certificate_of(name_of(attribute(CN, 0x0c, bytes_of("www.victim.test\0.evil.test"))), .[]);
    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    expect(names.has_common_name && names.common_name_unreadable && names.common_name == "");
} @test

// The first common name wins, also when its attribute shares a set with another attribute.
which_common_name :: () {
    context.allocator = temp;

    names: Tls_Names.Certificate_Names;

    der := certificate_of(name_of(attribute(ORGANIZATION, 0x0c, bytes_of("Org")), attribute(CN, 0x0c, bytes_of("first.test")), attribute(CN, 0x0c, bytes_of("second.test"))), .[]);

    require(names_of(der, *names));
    expect_equal(names.common_name, "first.test");

    // One relative distinguished name with two attributes (a multi-valued RDN).
    multi := tlv(0x30, tlv(0x31, attribute(ORGANIZATION, 0x0c, bytes_of("Org")), attribute(CN, 0x0c, bytes_of("multi.test"))));

    der = certificate_of(multi, .[]);

    require(names_of(der, *names));
    expect_equal(names.common_name, "multi.test");

    // No common name at all, and an empty subject.
    der = certificate_of(name_of(attribute(ORGANIZATION, 0x0c, bytes_of("Org"))), .[]);

    require(names_of(der, *names));
    expect(!names.has_common_name && names.common_name == "");

    der = certificate_of(name_of(), .[]);

    require(names_of(der, *names));
    expect(!names.has_common_name);
} @test

// Lengths that need the long form: a name of 200 bytes (one length byte after 0x81) and a list of
// more than 255 bytes (0x82, two length bytes), in order.
long_form_lengths :: () {
    context.allocator = temp;

    long: [..] u8;

    for 0..199 array_add(*long, cast(u8) ifx it == 3 || it == 100 then #char "." else #char "a");

    entries: [..][] u8;

    array_add(*entries, tlv(0x82, long));

    for 0..59 array_add(*entries, tlv(0x82, bytes_of(tprint("host-%.example.test", it))));

    der := certificate_of(name_of(), .[alternative_names(false, ..entries)]);

    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    require_equal(names.dns.count, 61);
    expect_equal(names.dns[0].count, 200);
    expect_equal(names.dns[0], string.{ long.count, long.data });
    expect_equal(names.dns[1], "host-0.example.test");
    expect_equal(names.dns[60], "host-59.example.test");
} @test

// A certificate cut anywhere is not a certificate; bytes after its end do no harm. Bytes that do not
// start a SEQUENCE are not one either, and a failed call leaves `names` reset.
truncated_and_foreign_input :: () {
    context.allocator = temp;

    der := certificate_of(name_of(attribute(CN, 0x0c, bytes_of("cut.test"))), .[alternative_names(false, tlv(0x82, bytes_of("cut.test")))]);

    names: Tls_Names.Certificate_Names;

    for 0..der.count - 1 {
        expect(!names_of(.{ it, der.data }, *names), tprint("a prefix of % bytes of %", it, der.count));
    }

    longer := join_bytes(der, u8.[1, 2, 3]);

    require(names_of(longer, *names));
    expect_equal(names.dns, string.["cut.test"]);

    expect(!names_of(.[], *names));
    expect(!names_of(.[0x31, 0x00], *names));
    expect(!names_of(.[0x30, 0x80, 0x00, 0x00], *names));
    expect(!names_of(.[0x30, 0x00], *names));
    expect(!names.has_common_name && names.dns.count == 0 && names.addresses.count == 0);
} @test

// An entry that claims more bytes than the list has ends the list: the entries before it count.
overlong_entry_ends_the_list :: () {
    context.allocator = temp;

    der := certificate_of(name_of(), .[alternative_names(false, tlv(0x82, bytes_of("kept.test")), u8.[0x82, 0x30, 0x61, 0x62])]);

    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    expect_equal(names.dns, string.["kept.test"]);
} @test

// An extension value that is not a SEQUENCE of general names is not read.
san_that_is_not_a_sequence :: () {
    context.allocator = temp;

    der := certificate_of(name_of(), .[extension(SAN_ID, false, tlv(0x31, tlv(0x82, bytes_of("set.test"))))]);

    names: Tls_Names.Certificate_Names;

    require(names_of(der, *names));
    expect_equal(names.dns.count, 0);
} @test
