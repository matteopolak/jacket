// Run by tools/bindings/recipe_tests.py for each tested version of the `mbedtls` recipe.

#import "Basic";
#import "Extensions/Bindings/MbedTLS";

main :: () {
    // Starts the library, its random numbers and, on Windows, the glue's mutexes.
    assert(jai_tls_init() == 0);

    // SHA-256 of "abc", from FIPS 180-2.
    digest: [32] u8;
    text := "abc";
    sha256 := mbedtls_md_info_from_type(.SHA256);

    assert(mbedtls_md(sha256, text.data, xx text.count, digest.data) == 0);
    assert(digest[0] == 0xba && digest[1] == 0x78 && digest[31] == 0xad);

    // A key that spells out the parameters of P-256 instead of naming the curve, which the recipe's patch is for. The
    // length of PEM text counts its ending zero.
    pem := tprint("%\0", CURVE_WRITTEN_OUT);
    key: mbedtls_pk_context;

    mbedtls_pk_init(*key);
    assert(mbedtls_pk_parse_public_key(*key, pem.data, xx pem.count) == 0);
    assert(mbedtls_pk_get_bitlen(*key) == 256);
    mbedtls_pk_free(*key);

    status: s32;
    config := jai_tls_conf_new(1, .TLS1_2, .TLS1_3, *status);

    assert(config != null && status == 0);
    jai_tls_conf_free(config);

    print("ok\n");
}

// Made with `openssl ecparam -name prime256v1 -genkey -noout | openssl ec -pubout -param_enc explicit`.
CURVE_WRITTEN_OUT :: #string END
-----BEGIN PUBLIC KEY-----
MIIBSzCCAQMGByqGSM49AgEwgfcCAQEwLAYHKoZIzj0BAQIhAP////8AAAABAAAA
AAAAAAAAAAAA////////////////MFsEIP////8AAAABAAAAAAAAAAAAAAAA////
///////////8BCBaxjXYqjqT57PrvVV2mIa8ZR0GsMxTsPY7zjw+J9JgSwMVAMSd
NgiG5wSTamZ44ROdJreBn36QBEEEaxfR8uEsQkf4vOblY6RA8ncDfYEt6zOg9KE5
RdiYwpZP40Li/hp/m47n60p8D54WK84zV2sxXs7LtkBoN79R9QIhAP////8AAAAA
//////////+85vqtpxeehPO5ysL8YyVRAgEBA0IABKabvnTeDMGc934yQzzwdelx
mY5my97+26ytXmkk3DYJlyVEqpXG4EECIeQ3lwCV6TrWS3XPGoEo98BXbWsbXXw=
-----END PUBLIC KEY-----
END
