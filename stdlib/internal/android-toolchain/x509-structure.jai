#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Returns the SubjectPublicKeyInfo element of a DER X.509 certificate.
//
// Only the structure up to the key is walked; serial numbers are skipped, never decoded, since they can exceed
// 64 bits. A version, when present, must be 1, 2 or 3. When the structure is not as expected the result is
// empty, after a logged error and a failed assertion.
x509_public_key_info :: (certificate_data: string) -> Asn_Element {
    rest := certificate_data;
    cert_ok, certificate := x509_expect(*rest, .SEQUENCE);

    if !cert_ok return .{};

    certificate_fields := certificate.content;
    tbs_ok, tbs := x509_expect(*certificate_fields, .SEQUENCE);

    if !tbs_ok return .{};

    fields := tbs.content;
    if !x509_skip_optional_version(*fields) return .{};

    // serial, signature algorithm, issuer, validity, subject
    for expected: Asn_Universal.[.INTEGER, .SEQUENCE, .SEQUENCE, .SEQUENCE, .SEQUENCE] {
        field_ok := x509_expect(*fields, expected);
        if !field_ok return .{};
    }

    key_ok, key := x509_expect(*fields, .SEQUENCE);
    if !key_ok return .{};

    return key;
}

#scope_export
// Checks that `certificate_data` is exactly one DER X.509 certificate of the shape an APK signer needs.
//
// The outer SEQUENCE holds the to-be-signed part, a signature algorithm and a BIT STRING, with nothing after
// it. The to-be-signed part holds, in order: an optional version (1, 2 or 3), the serial, the same algorithm
// as the outer one, the issuer, a validity of two times, the subject and the public key. Only the optional
// fields `[1]`, `[2]` and `[3]` may follow, in that order and at most once each. A violation returns `false`
// after a logged error and a failed assertion. The signature, the dates and the extension contents are not
// checked, so self-signed and expired certificates pass.
x509_validate_signer_certificate :: (certificate_data: string) -> bool {
    rest := certificate_data;
    cert_ok, certificate := x509_expect(*rest, .SEQUENCE);

    if !cert_ok return false;

    if rest.count != 0 {
        der_fail("unexpected bytes after the X.509 certificate");
        return false;
    }

    outer := certificate.content;
    tbs_ok, tbs := x509_expect(*outer, .SEQUENCE);

    if !tbs_ok return false;

    outer_algorithm_ok, outer_algorithm := x509_expect(*outer, .SEQUENCE);
    if !outer_algorithm_ok return false;

    signature_ok := x509_expect(*outer, .BIT_STRING);
    if !signature_ok return false;

    if outer.count != 0 {
        der_fail("unexpected field after the X.509 certificate signature");
        return false;
    }

    fields := tbs.content;
    if !x509_skip_optional_version(*fields) return false;

    serial_ok := x509_expect(*fields, .INTEGER);
    if !serial_ok return false;

    inner_algorithm_ok, inner_algorithm := x509_expect(*fields, .SEQUENCE);
    if !inner_algorithm_ok return false;

    if inner_algorithm.encoded != outer_algorithm.encoded {
        der_fail("X.509 certificate names two signature algorithms");
        return false;
    }

    issuer_ok := x509_expect(*fields, .SEQUENCE);
    if !issuer_ok return false;

    validity_ok, validity := x509_expect(*fields, .SEQUENCE);
    if !validity_ok return false;

    times := validity.content;

    for 1..2 {
        time_ok, time := der_read_element(*times);
        if !time_ok return false;

        if time.class != .UNIVERSAL || (time.universal_type != .UTC_TIME && time.universal_type != .GENERALIZED_TIME) {
            der_fail("unexpected X.509 certificate validity time");
            return false;
        }
    }

    if times.count != 0 {
        der_fail("unexpected X.509 certificate validity field");
        return false;
    }

    // subject and public key
    for expected: Asn_Universal.[.SEQUENCE, .SEQUENCE] {
        field_ok := x509_expect(*fields, expected);
        if !field_ok return false;
    }

    // issuerUniqueID [1], subjectUniqueID [2], extensions [3]
    previous_number: u8;

    while fields.count > 0 {
        trailer_ok, trailer := der_read_element(*fields);
        if !trailer_ok return false;

        if trailer.class != .CONTEXT_SPECIFIC || trailer.number < 1 || trailer.number > 3 || trailer.number <= previous_number {
            der_fail("unexpected X.509 certificate field after the public key");
            return false;
        }

        previous_number = trailer.number;
    }

    return true;
}

// Skips the optional `[0]` version element at the front of `fields`. Versions 1, 2 and 3 are accepted.
x509_skip_optional_version :: (fields: *string) -> bool {
    if fields.count == 0 || fields.data[0] != 0xa0 return true;

    wrapper_ok, wrapper := der_read_element(fields);
    if !wrapper_ok return false;

    inside := wrapper.content;
    number_ok, number := x509_expect(*inside, .INTEGER);

    if !number_ok return false;

    if inside.count != 0 || number.content.count != 1 || number.content[0] > 2 {
        der_fail("unsupported X.509 certificate version");
        return false;
    }

    return true;
}

// Reads one element from `cursor` and checks that it is a universal element of type `expected`. A SEQUENCE
// must also be constructed.
x509_expect :: (cursor: *string, expected: Asn_Universal) -> bool, Asn_Element {
    ok, element := der_read_element(cursor);
    if !ok return false, .{};

    if element.class != .UNIVERSAL || element.universal_type != expected ||
       (expected == .SEQUENCE && element.form != .CONSTRUCTED) {
        der_fail("unexpected X.509 certificate field");
        return false, .{};
    }

    return true, element;
}
