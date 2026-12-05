#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Returns the SubjectPublicKeyInfo SEQUENCE of a DER X.509 certificate.
//
// Walks the certificate structure to the key field without decoding other fields. The certificate version,
// when present, must be 1, 2 or 3. Returns an empty value, after logging an error that also fails an
// assertion, when the structure is not as expected. The signature, validity dates and extensions are not
// checked.
x509_get_subject_public_key_info :: (certificate_data: string) -> ASN1_Value {
    encoded := certificate_data;
    valid, certificate := x509_field(*encoded, .SEQUENCE);

    if !valid return .{};

    fields := certificate.content;
    valid_body, body := x509_field(*fields, .SEQUENCE);

    if !valid_body return .{};

    fields = body.content;
    if !x509_skip_version(*fields) return .{};

    // Skip serial, signature algorithm, issuer, validity and subject structurally.
    // Serials can exceed s64; extracting the key must not decode them as integers.
    for expected: ASN1_Universal_Type.[.INTEGER, .SEQUENCE, .SEQUENCE, .SEQUENCE, .SEQUENCE] {
        valid_field := x509_field(*fields, expected);
        if !valid_field return .{};
    }

    valid_key, key := x509_field(*fields, .SEQUENCE);
    if !valid_key return .{};

    return key;
}

#scope_module
// Checks that `certificate_data` is exactly one DER X.509 certificate, as an APK signer's certificate must be.
//
// The certificate must be a SEQUENCE of the to-be-signed part, a signature algorithm and a BIT STRING, with
// nothing after it. The to-be-signed part must hold, in order, an optional version (1, 2 or 3), the serial,
// the same signature algorithm as the outer one, the issuer, a validity of two times, the subject and the
// public key, then only the optional `[1]`, `[2]` and `[3]` fields in that order. Returns `false` after
// logging an error that also fails an assertion otherwise. The signature, the dates and the extensions'
// contents are not checked: an APK signer's certificate may be self-signed and expired.
x509_check_certificate :: (certificate_data: string) -> bool {
    encoded := certificate_data;
    valid, certificate := x509_field(*encoded, .SEQUENCE);

    if !valid return false;

    if encoded.count != 0 {
        wire_failure("unexpected bytes after the X.509 certificate");
        return false;
    }

    parts := certificate.content;
    valid_body, body := x509_field(*parts, .SEQUENCE);

    if !valid_body return false;

    valid_algorithm, algorithm := x509_field(*parts, .SEQUENCE);
    if !valid_algorithm return false;

    valid_signature := x509_field(*parts, .BIT_STRING);
    if !valid_signature return false;

    if parts.count != 0 {
        wire_failure("unexpected field after the X.509 certificate signature");
        return false;
    }

    fields := body.content;
    if !x509_skip_version(*fields) return false;

    valid_serial := x509_field(*fields, .INTEGER);
    if !valid_serial return false;

    valid_inner, inner := x509_field(*fields, .SEQUENCE);
    if !valid_inner return false;

    if inner.value_data != algorithm.value_data {
        wire_failure("X.509 certificate names two signature algorithms");
        return false;
    }

    valid_issuer := x509_field(*fields, .SEQUENCE);
    if !valid_issuer return false;

    valid_validity, validity := x509_field(*fields, .SEQUENCE);
    if !valid_validity return false;

    times := validity.content;

    for 1..2 {
        valid_time, time := parse_wire_value(*times);
        if !valid_time return false;

        if time.class != .UNIVERSAL || (time.universal_type != .UTC_TIME && time.universal_type != .GENERALIZED_TIME) {
            wire_failure("unexpected X.509 certificate validity time");
            return false;
        }
    }

    if times.count != 0 {
        wire_failure("unexpected X.509 certificate validity field");
        return false;
    }

    for expected: ASN1_Universal_Type.[.SEQUENCE, .SEQUENCE] {
        valid_field := x509_field(*fields, expected);
        if !valid_field return false;
    }

    // issuerUniqueID [1], subjectUniqueID [2] and extensions [3], each at most once and in that order.
    last: u8;

    while fields.count > 0 {
        valid_extra, extra := parse_wire_value(*fields);
        if !valid_extra return false;

        if extra.class != .CONTEXT_SPECIFIC || extra.number < 1 || extra.number > 3 || extra.number <= last {
            wire_failure("unexpected X.509 certificate field after the public key");
            return false;
        }

        last = extra.number;
    }

    return true;
}

// Skips the version at the front of the to-be-signed fields, which is `[0] EXPLICIT` with a default, unlike the
// mandatory serial field after it. Only versions 1, 2 and 3 are accepted.
x509_skip_version :: (fields: *string) -> bool {
    if fields.count == 0 || fields.data[0] != 0xa0 return true;

    valid_version, version := parse_wire_value(fields);
    if !valid_version return false;

    version_content := version.content;
    valid_number, number := x509_field(*version_content, .INTEGER);

    if !valid_number return false;

    if version_content.count != 0 || number.content.count != 1 || number.content[0] > 2 {
        wire_failure("unsupported X.509 certificate version");
        return false;
    }

    return true;
}

x509_field :: (cursor: *string, expected: ASN1_Universal_Type) -> bool, ASN1_Value {
    valid, value := parse_wire_value(cursor);
    if !valid return false, .{};

    if value.class != .UNIVERSAL || value.universal_type != expected ||
       (expected == .SEQUENCE && value.length_value != .CONSTRUCTED) {
        wire_failure("unexpected X.509 certificate field");
        return false, .{};
    }

    return true, value;
}
