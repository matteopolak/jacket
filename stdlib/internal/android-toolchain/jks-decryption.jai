#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Recovers the private key from the protected bytes of a keystore entry (the payload of the OCTET STRING).
//
// Layout: a 20-byte salt, the encrypted key, and a 20-byte SHA-1 check value. The keystream is built from
// SHA-1 blocks keyed with `password` (ASCII only): block 0 hashes the password and the salt, and each later
// block hashes the password and the block before it. The check value must equal the SHA-1 of the password and
// the recovered key. Returns `true` and the key, which the caller frees, or `false` and an empty string for
// input under 40 bytes or a failed check. A wrong password fails the check, which also logs an error and fails
// an assertion.
keystore_unseal_key :: (protected: string, password: string) -> bool, string {
    SALT_BYTES :: 20;
    CHECK_BYTES :: 20;

    if protected.count < SALT_BYTES + CHECK_BYTES {
        keystore_fail("JKS protected key requires salt and integrity digest");
        return false, "";
    }

    ok, password_utf16 := keystore_utf16_password(password);
    if !ok return false, "";

    defer wipe_and_free(password_utf16);

    key := alloc_string(protected.count - SALT_BYTES - CHECK_BYTES);
    salt := string.{ SALT_BYTES, protected.data };
    keystream := keystore_sha1_of(password_utf16, salt);
    done: s64;

    while done < key.count {
        take := key.count - done;
        if take > 20 take = 20;

        for index: 0..take - 1 {
            key.data[done + index] = protected.data[SALT_BYTES + done + index] ^ keystream[index];
        }

        done += take;
        if done < key.count keystream = keystore_sha1_of(password_utf16, .{ 20, keystream.data });
    }

    memset(keystream.data, 0, 20);
    computed := keystore_sha1_of(password_utf16, key);
    stored_check := string.{ CHECK_BYTES, protected.data + protected.count - CHECK_BYTES };
    check_ok := digests_equal(string.{ 20, computed.data }, stored_check);

    memset(computed.data, 0, 20);

    if !check_ok {
        wipe_and_free(key);
        keystore_fail("JKS private-key integrity/password mismatch");
        return false, "";
    }

    return true, key;
}

// Unwraps the EncryptedPrivateKeyInfo of a keystore entry into the PKCS#8 key bytes.
//
// The input is one DER SEQUENCE holding an algorithm identifier and an OCTET STRING, with nothing after it.
// The algorithm must be the keystore's own key protector (OID_KEY_PROTECTOR) with absent or NULL parameters;
// nothing else is supported. The OCTET STRING goes to [keystore_unseal_key]. Returns `true` and the key, which
// the caller frees (and should zero first), or `false` and an empty string. Malformed input also logs an error
// and fails an assertion.
keystore_decrypt_key_info :: (encrypted_key_info: string, password: string) -> bool, private_key_info: string {
    rest := encrypted_key_info;
    ok, outer := der_read_element(*rest);

    if !ok return false, "";

    if !der_is(outer, 16, .CONSTRUCTED) || rest.count != 0 {
        keystore_fail("JKS encrypted key must be one complete ASN.1 SEQUENCE");
        return false, "";
    }

    rest = outer.content;
    algorithm_ok, algorithm := der_read_element(*rest);
    if !algorithm_ok return false, "";

    if !der_is(algorithm, 16, .CONSTRUCTED) {
        keystore_fail("JKS algorithm identifier must be a SEQUENCE");
        return false, "";
    }

    algorithm_fields := algorithm.content;
    oid_ok, oid_element := der_read_element(*algorithm_fields);

    if !oid_ok return false, "";

    if !der_is(oid_element, 6, .PRIMITIVE) {
        keystore_fail("JKS algorithm identifier requires an OID");
        return false, "";
    }

    oid := der_decode_oid(oid_element.content);
    if oid.parts_count != OID_KEY_PROTECTOR.parts_count {
        keystore_fail("unsupported JKS key-protection algorithm");
        return false, "";
    }

    for index: 0..oid.parts_count - 1 {
        if oid.parts[index] != OID_KEY_PROTECTOR.parts[index] {
            keystore_fail("unsupported JKS key-protection algorithm");
            return false, "";
        }
    }

    // The parameters may be left out or be a NULL.
    if algorithm_fields.count > 0 {
        null_ok, null_element := der_read_element(*algorithm_fields);
        if !null_ok return false, "";

        if !der_is(null_element, 5, .PRIMITIVE) || null_element.content.count != 0 || algorithm_fields.count != 0 {
            keystore_fail("unsupported JKS algorithm parameters");
            return false, "";
        }
    }

    payload_ok, payload := der_read_element(*rest);
    if !payload_ok return false, "";

    if !der_is(payload, 4, .PRIMITIVE) || rest.count != 0 {
        keystore_fail("JKS encrypted key requires a final OCTET STRING");
        return false, "";
    }

    return keystore_unseal_key(payload.content, password);
}

#scope_export
// Tells whether `element` is a universal element with tag number `number` and the given form.
der_is :: (element: Asn_Element, number: u8, form: Asn_Form) -> bool {
    return element.class == .UNIVERSAL && element.number == number && element.form == form;
}
