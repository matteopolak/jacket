// PBKDF2 against RFC 6070 (SHA-1), RFC 7914 (SHA-256) and results of Python's `hashlib.pbkdf2_hmac` for the other
// algorithms, long keys and outputs of several blocks.
#import "Basic";
#import "Extensions/Digest";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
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

pbkdf2_case :: ($A: Algorithm, password: string, salt: string, iterations: int, length: int, expected: string, loc := #caller_location) {
    output := NewArray(length, u8, initialize = false);

    defer array_free(output);

    ok := pbkdf2_hmac(A, password, salt, iterations, output);
    text := hex_of(output);

    defer free(text.data);

    if !ok || text != expected {
        print("FAIL (line %): pbkdf2_hmac(%, %, %) gave % and not %\n", loc.line_number, A, password, iterations, text, expected);
        failures += 1;
    }
}

known_answers :: () {
    pbkdf2_case(.SHA1, "password", "salt", 1, 20, "0c60c80f961f0e71f3a9b524af6012062fe037a6");
    pbkdf2_case(.SHA1, "password", "salt", 2, 20, "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
    pbkdf2_case(.SHA1, "password", "salt", 4096, 20, "4b007901b765489abead49d926f721d065a429c1");
    pbkdf2_case(.SHA1, "passwordPASSWORDpassword", "saltSALTsaltSALTsaltSALTsaltSALTsalt", 4096, 25, "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038");
    pbkdf2_case(.SHA256, "passwd", "salt", 1, 64, "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783");
    pbkdf2_case(.SHA256, "Password", "NaCl", 80000, 64, "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d");
    pbkdf2_case(.SHA256, "password", "salt", 1, 32, "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
    pbkdf2_case(.SHA256, "password", "salt", 4096, 32, "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a");
    pbkdf2_case(.SHA256, "", "", 1, 32, "f7ce0b653d2d72a4108cf5abe912ffdd777616dbbb27a70e8204f3ae2d0f6fad");
    pbkdf2_case(.SHA256, "kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk", "salt", 3, 40, "219c68bb88f1010f4a763b7c8fd58639c2280baf6820814c6d404891fcd85c3d19af9f11e8544f70");
    pbkdf2_case(.SHA256, "password", "salt", 4, 1, "cd");
    pbkdf2_case(.SHA384, "password", "salt", 3, 70, "1bfb451b6087e5d24eeffb57d7284448da95b581d35a1887d9a6e756af559b1fb4798a4529502f87cdf71f435d66d25e344483fb1f24ab37be82ed35c43762d01520cd6457ab");
    pbkdf2_case(.SHA512, "password", "salt", 1, 64, "867f70cf1ade02cff3752599a3a53dc4af34c7a669815ae5d513554e1c8cf252c02d470a285a0501bad999bfe943c08f050235d7d68b1da55e63f73b60a57fce");
    pbkdf2_case(.SHA512, "password", "salt", 2, 100, "e1d9c16aa681708a45f5c7c4e215ceb66e011a2e9f0040713f18aefdb866d53cf76cab2868a39b9f7840edce4fef5a82be67335c77a6068e04112754f27ccf4e473e311ad827b68945f4e2dddb204c78e40e2495141e411cd272d020640d673cd34aa29f");
    pbkdf2_case(.SHA512, "pppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppppp", "salt", 2, 64, "0557029baeb4ba610258820dbe91999b7103d70c89ce171e5c96a67b39ccb7bc3e0ed797739f27961a528528ca31c0b53541d8d2ee71338d8a91c18a337c240e");
    pbkdf2_case(.MD5, "password", "salt", 5, 16, "f544b11e986b964cb26493a77147bd17");
    pbkdf2_case(.SHA224, "password", "salt", 4096, 28, "218c453bf90635bd0a21a75d172703ff6108ef603f65bb821aedade1");
}

refusals :: () {
    key: [32] u8;

    for 0..31 key[it] = 0xAA;

    expect(!pbkdf2_hmac(.SHA256, "password", "salt", 0, key), "no iterations is refused");
    expect(!pbkdf2_hmac(.SHA256, "password", "salt", -1, key), "negative iterations are refused");
    expect(key[0] == 0xAA && key[31] == 0xAA, "a refused call writes nothing");

    none: [] u8;

    expect(pbkdf2_hmac(.SHA256, "password", "salt", 1, none), "empty output is fine");

    bytes := NewArray(3, u8, initialize = false);

    defer array_free(bytes);

    expect(pbkdf2_hmac(.SHA256, cast([] u8) "password", cast([] u8) "salt", 1, bytes), "[] u8 password and salt");
    hex := hex_of(bytes);

    defer free(hex);

    expect(hex == "120fb6", "[] u8 inputs give the string result");
}

main :: () {
    known_answers();
    refusals();

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
