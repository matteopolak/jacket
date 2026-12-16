// HMAC against RFC 4231 (SHA-2) and RFC 2202 (MD5, SHA-1) test cases, HKDF against RFC 5869, and the constant-time `equal`.
#import "Basic";
#import "Extensions/Digest";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

expect_hex :: (actual: string, expected: string, what: string, loc := #caller_location) {
    if actual == expected return;

    print("FAIL (line %): % gave % and not %\n", loc.line_number, what, actual, expected);
    failures += 1;
}

hex_of :: (bytes: [] u8) -> string {
    digits :: "0123456789abcdef";

    text := NewArray(bytes.count * 2, u8, initialize = false);

    for bytes {
        text[it_index * 2] = digits[it >> 4];
        text[it_index * 2 + 1] = digits[it & 15];
    }

    return string.{ text.count, text.data };
}

repeated :: (byte: u8, count: int) -> [] u8 {
    bytes := NewArray(count, u8, initialize = false);

    for 0..count - 1 bytes[it] = byte;

    return bytes;
}

counting :: (first: int, count: int) -> [] u8 {
    bytes := NewArray(count, u8, initialize = false);

    for 0..count - 1 bytes[it] = cast,trunc(u8) (first + it);

    return bytes;
}

// The four RFC 4231 results of one case, as hex.
check_case :: (key: $K, data: $T, sha224: string, sha256: string, sha384: string, sha512: string, label: string) {
    expect_hex(to_hex(hmac(.SHA224, key, data)), sha224, tprint("HMAC-SHA-224 %", label));
    expect_hex(to_hex(hmac(.SHA256, key, data)), sha256, tprint("HMAC-SHA-256 %", label));
    expect_hex(to_hex(hmac(.SHA384, key, data)), sha384, tprint("HMAC-SHA-384 %", label));
    expect_hex(to_hex(hmac(.SHA512, key, data)), sha512, tprint("HMAC-SHA-512 %", label));
}

hmac_cases :: () {
    key := repeated(0x0b, 20);

    check_case(key, "Hi There", "896fb1128abbdf196832107cd49df33f47b4b1169912ba4f53684b22", "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7", "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6", "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854", "case 1");
    array_free(key);

    check_case("Jefe", "what do ya want for nothing?", "a30e01098bc6dbbf45690f3a7e9e6d0f8bbea2a39e6148008fd05e44", "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843", "af45d2e376484031617f78d2b58a6b1b9c7ef464f5a01b47e42ec3736322445e8e2240ca5e69e2c78b3239ecfab21649", "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737", "case 2");

    key = repeated(0xaa, 20);
    data := repeated(0xdd, 50);

    check_case(key, data, "7fb3cb3588c6c1f6ffa9694d7d6ad2649365b0c1f65d69d1ec8333ea", "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe", "88062608d3e6ad8a0aa2ace014c8a86f0aa635d947ac9febe83ef4e55966144b2a5ab39dc13814b94e3ab6e101a34f27", "fa73b0089d56a284efb0f0756c890be9b1b5dbdd8ee81a3655f83e33b2279d39bf3e848279a722c806b485a47e67c807b946a337bee8942674278859e13292fb", "case 3");
    array_free(key);
    array_free(data);

    key = counting(1, 25);
    data = repeated(0xcd, 50);
    check_case(key, data, "6c11506874013cac6a2abc1bb382627cec6a90d86efc012de7afec5a", "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b", "3e8a69b7783c25851933ab6290af6ca77a9981480850009cc5577c6e1f573b4e6801dd23c4a7d679ccf8a386c674cffb", "b0ba465637458c6990e5a8c5f61d4af7e576d97ff94b872de76f8050361ee3dba91ca5c11aa25eb4d679275cc5788063a5f19741120c4f2de2adebeb10a298dd", "case 4");
    array_free(key);
    array_free(data);

    // A key longer than the block is hashed first.
    key = repeated(0xaa, 131);
    check_case(key, "Test Using Larger Than Block-Size Key - Hash Key First", "95e9a0db962095adaebe9b2d6f0dbce2d499f112f2d2b7273fa6870e", "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54", "4ece084485813e9088d2c63a041bc5b44f9ef1012a2b588f3cd11f05033ac4c60c2ef6ab4030fe8296248df163f44952", "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f3526b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598", "case 6");
    check_case(key, "This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.", "3a854166ac5d9f023f54d517d0b39dbd946770db9c2b95c9f6f565d1", "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2", "6617178e941f020d351e2f254e8fd32c602420feb0b8fb9adccebb82461e99c5a678cc31e799176d3860e6110c46523e", "e37b6a775dc87dbaa4dfa9f96e5e3ffddebd71f8867289865df5a32d20cdc944b6022cac3c4982b10d5eeb55c3e4de15134676fb6de0446065c97440fa8c6a58", "case 7");
    array_free(key);

    // The legacy algorithms, which protocols still use, and strings as keys and data.
    expect_hex(to_hex(hmac(.MD5, "Jefe", "what do ya want for nothing?")), "750c783e6ab0b503eaa86e310a5db738", "HMAC-MD5");
    expect_hex(to_hex(hmac(.SHA1, "Jefe", "what do ya want for nothing?")), "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79", "HMAC-SHA-1");

    // An empty key and empty data are valid.
    expect(to_hex(hmac(.SHA256, "", "")).count == 64, "HMAC of nothing");
}

hkdf_cases :: () {
    ikm := repeated(0x0b, 22);
    salt := counting(0, 13);
    info := counting(0xf0, 10);
    okm: [42] u8;

    expect(hkdf(.SHA256, ikm, salt, info, okm), "RFC 5869 case 1");
    expect_hex(hex_of(okm), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865", "HKDF case 1");
    expect_hex(to_hex(hkdf_extract(.SHA256, ikm, salt)), "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5", "HKDF extract case 1");
    array_free(salt);
    array_free(info);

    // Case 2: inputs longer than a block and an output of three blocks.
    array_free(ikm);
    ikm = counting(0, 80);
    salt = counting(0x60, 80);
    info = counting(0xb0, 80);
    long: [82] u8;

    expect(hkdf(.SHA256, ikm, salt, info, long), "RFC 5869 case 2");
    expect_hex(hex_of(long), "b11e398dc80327a1c8e7f78c596a49344f012eda2d4efad8a050cc4c19afa97c59045a99cac7827271cb41c65e590e09da3275600c2f09b8367793a9aca3db71cc30c58179ec3e87c14c01d5c1f3434f1d87", "HKDF case 2");
    array_free(ikm);
    array_free(salt);
    array_free(info);

    // Case 3: no salt and no info. The salt defaults to zeros.
    ikm = repeated(0x0b, 22);
    plain: [42] u8;

    expect(hkdf(.SHA256, ikm, "", "", plain), "RFC 5869 case 3");
    expect_hex(hex_of(plain), "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8", "HKDF case 3");

    // The longest output is 255 digests; one byte more is refused and writes nothing.
    most := NewArray(255 * 32, u8);
    too_long := NewArray(255 * 32 + 1, u8);

    expect(hkdf(.SHA256, ikm, "", "", most), "the longest output");
    expect(!hkdf(.SHA256, ikm, "", "", too_long), "an output past 255 digests");
    expect(too_long[0] == 0 && too_long[too_long.count - 1] == 0, "a refused call writes nothing");
    array_free(most);
    array_free(too_long);

    // A shorter output is the start of a longer one.
    short: [10] u8;

    expect(hkdf(.SHA256, ikm, "", "", short), "a short output");
    expect_hex(hex_of(short), "8da4e775a563c18f715f", "HKDF prefix");
    array_free(ikm);

    // SHA-1 (RFC 5869 case 4) and SHA-512.
    ikm = repeated(0x0b, 11);
    salt = counting(0, 13);
    info = counting(0xf0, 10);
    sha1_okm: [42] u8;

    expect(hkdf(.SHA1, ikm, salt, info, sha1_okm), "RFC 5869 case 4");
    expect_hex(hex_of(sha1_okm), "085a01ea1b10f36933068b56efa5ad81a4f14b822f5b091568a9cdd4f155fda2c22e422478d305f3f896", "HKDF-SHA-1");
    array_free(ikm);

    ikm = repeated(0x0b, 22);
    sha512_okm: [64] u8;

    expect(hkdf(.SHA512, ikm, salt, info, sha512_okm), "HKDF-SHA-512");
    expect_hex(hex_of(sha512_okm), "832390086cda71fb47625bb5ceb168e4c8e26a1a16ed34d9fc7fe92c1481579338da362cb8d9f925d7cbcce0dff7098769cf15959867d571c1715450cb530137", "HKDF-SHA-512");
    array_free(ikm);
    array_free(salt);
    array_free(info);
}

equal_cases :: () {
    a := digest(.SHA256, "abc");
    b := digest(.SHA256, "abc");
    c := digest(.SHA256, "abd");

    expect(equal(a, b), "equal results");
    expect(!equal(a, c), "different results");

    // One flipped bit in any byte is seen, first or last.
    for 0..a.bytes.count - 1 {
        d := a;
        d.bytes[it] ^= 0x01;
        expect(!equal(a, d), tprint("a difference in byte %", it));
    }

    expect(equal("secret", "secret"), "equal strings");
    expect(!equal("secret", "secreT"), "different strings");
    expect(!equal("secret", "secrets"), "strings of different lengths");
    expect(equal("", ""), "empty strings");

    x := counting(0, 100);
    y := counting(0, 100);

    defer array_free(x);
    defer array_free(y);

    expect(equal(x, y), "equal bytes");
    y[99] += 1;
    expect(!equal(x, y), "different bytes");
    expect(!equal(x, ([] u8).{ 99, y.data }), "bytes of different lengths");
}

main :: () {
    hmac_cases();
    hkdf_cases();
    equal_cases();

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
