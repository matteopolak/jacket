#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Parses the JKS keystore in `data` and returns its certificate and its encrypted private key.
//
// The store must have version 1 or 2 and exactly one private-key entry. A certificate chain needs version 2,
// and every chain element must be X.509. The trailing SHA-1 digest is checked before returning; it covers the
// store's bytes and `password` (ASCII only), and every byte is compared. On success the result is `true`, the
// last certificate of the chain (empty for an empty chain) and the encrypted key info, all pointing into
// `data`. Failure returns `false` and empty strings. Malformed data, a wrong password and unsupported stores
// also log an error and fail an assertion. The alias and the timestamp are read past and not used.
keystore_parse :: (data: string, password: string) -> bool, certificate: string, encrypted_private_key_info: string {
    DIGEST_BYTES :: 20;

    if data.count < 32 {
        keystore_fail("JKS input is shorter than header and integrity digest");
        return false, "", "";
    }

    password_ok, password_utf16 := keystore_utf16_password(password);
    if !password_ok return false, "", "";

    defer wipe_and_free(password_utf16);

    // Everything before the trailing digest.
    body := string.{ data.count - DIGEST_BYTES, data.data };
    cursor := body;
    magic_ok, magic := keystore_uint(*cursor, 4);

    if !magic_ok return false, "", "";

    version_ok, version := keystore_uint(*cursor, 4);
    if !version_ok return false, "", "";

    entries_ok, entry_count := keystore_uint(*cursor, 4);
    if !entries_ok return false, "", "";

    if magic != KEYSTORE_MAGIC_WORD || (version != 1 && version != 2) || entry_count != 1 {
        keystore_fail("JKS requires supported magic/version and one private-key entry");
        return false, "", "";
    }

    tag_ok, entry_tag := keystore_uint(*cursor, 4);
    if !tag_ok return false, "", "";

    if entry_tag != 1 {
        keystore_fail("JKS entry is not a private key");
        return false, "", "";
    }

    alias_ok := keystore_sized(*cursor, 2);
    if !alias_ok return false, "", "";

    timestamp_ok := keystore_take(*cursor, 8);
    if !timestamp_ok return false, "", "";

    key_ok, encrypted_key := keystore_sized(*cursor, 4);
    if !key_ok return false, "", "";

    chain_ok, chain_length := keystore_uint(*cursor, 4);
    if !chain_ok return false, "", "";

    if chain_length > 0x7fffffff || (chain_length > 0 && version != 2) {
        keystore_fail("JKS certificate chains require version 2 and a nonnegative count");
        return false, "", "";
    }

    leaf: string;

    for 0..cast(s64) chain_length - 1 {
        type_ok, certificate_type := keystore_sized(*cursor, 2);
        if !type_ok return false, "", "";

        if certificate_type != "X.509" {
            keystore_fail("JKS certificate encoding must be X.509");
            return false, "", "";
        }

        certificate_ok: bool;
        certificate_ok, leaf = keystore_sized(*cursor, 4);
        if !certificate_ok return false, "", "";
    }

    if cursor.count != 0 {
        keystore_fail("JKS trailing data before integrity digest");
        return false, "", "";
    }

    // The digest covers the UTF-16 password, a fixed phrase, then the body.
    keyed_prefix := concat_alloc(password_utf16, "Mighty Aphrodite");

    defer wipe_and_free(keyed_prefix);
    computed := keystore_sha1_of(keyed_prefix, body);
    stored := string.{ 20, data.data + body.count };

    if !digests_equal(string.{ 20, computed.data }, stored) {
        keystore_fail("JKS store integrity/password mismatch");
        return false, "", "";
    }

    return true, leaf, encrypted_key;
}

#scope_export
// Logs `message` as an error and fails an assertion.
keystore_fail :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

// Converts an ASCII password to the UTF-16BE bytes the keystore format hashes. The caller wipes and frees the
// result. Non-ASCII input fails with a logged error and a failed assertion.
keystore_utf16_password :: (password: string) -> bool, string {
    if password.count < 0 || password.count > 0x3fffffffffffffff {
        keystore_fail("JKS password length overflow");
        return false, "";
    }

    for byte: password {
        if byte > 127 {
            keystore_fail("JKS password conversion supports ASCII only");
            return false, "";
        }
    }

    wide := alloc_string(password.count * 2);

    for index: 0..password.count - 1 {
        wide.data[2 * index] = 0;
        wide.data[2 * index + 1] = password[index];
    }

    return true, wide;
}

// Returns the SHA-1 of `head` followed by `tail`.
keystore_sha1_of :: (head: string, tail: string) -> [20] u8 {
    joined := concat_alloc(head, tail);
    defer wipe_and_free(joined);
    return sha1(joined);
}

// Zeroes `secret` and frees it.
wipe_and_free :: (secret: string) {
    if secret.count > 0 memset(secret.data, 0, secret.count);
    free(secret);
}

// Compares two digests over every byte, so the time taken does not depend on where they differ.
digests_equal :: (a: string, b: string) -> bool {
    if a.count != b.count return false;
    difference: u8;
    for index: 0..a.count - 1 difference |= a[index] ^ b[index];
    return difference == 0;
}

// Splits `count` bytes off the front of `cursor`. Too little input, or a negative count, fails with a logged
// error and a failed assertion.
keystore_take :: (cursor: *string, count: s64) -> bool, string {
    if count < 0 || cursor.count < count {
        keystore_fail("truncated or negative JKS field");
        return false, "";
    }

    head := string.{ count, cursor.data };

    cursor.data += count;
    cursor.count -= count;

    return true, head;
}

// Reads a big-endian unsigned integer of `width` bytes from the front of `cursor`.
keystore_uint :: (cursor: *string, width: s64) -> bool, u64 {
    ok, bytes := keystore_take(cursor, width);
    if !ok return false, 0;

    value: u64;
    for byte: bytes value = (value << 8) | byte;

    return true, value;
}

// Reads a field whose big-endian length of `width` bytes comes first. Lengths above 0x7fffffff are refused.
keystore_sized :: (cursor: *string, width: s64) -> bool, string {
    ok, length := keystore_uint(cursor, width);
    if !ok return false, "";

    if length > 0x7fffffff {
        keystore_fail("negative JKS length");
        return false, "";
    }

    return keystore_take(cursor, cast(s64) length);
}

// Returns `head` and `tail` joined in a new allocation. Lengths that overflow fail with a logged error and a
// failed assertion.
concat_alloc :: (head: string, tail: string) -> string {
    if head.count < 0 || tail.count < 0 || head.count > 0x7fffffffffffffff - tail.count {
        keystore_fail("JKS hash input length overflow");
        return "";
    }

    joined := alloc_string(head.count + tail.count);
    if head.count > 0 memcpy(joined.data, head.data, head.count);
    if tail.count > 0 memcpy(joined.data + head.count, tail.data, tail.count);

    return joined;
}
