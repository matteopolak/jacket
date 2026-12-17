// test: skip_on(.WASM, reason = "needs the mbedTLS bindings, which have no wasm layout")
// The keyed-digest declarations of the generated mbedTLS bindings (`internal/bindings/mbedtls`) against the published vectors:
// HMAC-SHA-256 of RFC 4231 (test case 2), HKDF-SHA-256 of RFC 5869 (test case 1), and the constant-time comparison.
#import "Basic";
#import "Extensions/Testing";
Mbedtls :: #import "internal/bindings/mbedtls";

hex_of :: (bytes: [] u8) -> string {
    DIGITS :: "0123456789abcdef";

    builder: String_Builder;
    builder.allocator = temp;

    for bytes {
        append(*builder, DIGITS[it >> 4]);
        append(*builder, DIGITS[it & 15]);
    }

    return builder_to_string(*builder,, temp);
}

hmac_sha256_matches_rfc_4231 :: () {
    require_equal(Mbedtls.jai_tls_init(), 0);

    key := "Jefe";
    data := "what do ya want for nothing?";
    out: [32] u8;

    info := Mbedtls.mbedtls_md_info_from_type(.SHA256);

    require(info != null);
    expect_equal(Mbedtls.mbedtls_md_get_size(info), 32);
    expect_equal(Mbedtls.mbedtls_md_hmac(info, key.data, cast(u64) key.count, data.data, cast(u64) data.count, out.data), 0);
    expect_equal(hex_of(out), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
} @test

hkdf_sha256_matches_rfc_5869 :: () {
    require_equal(Mbedtls.jai_tls_init(), 0);

    ikm: [22] u8;
    salt: [13] u8;
    info: [10] u8;

    for *ikm it.* = 0x0b;
    for *salt it.* = cast(u8) it_index;
    for *info it.* = cast(u8) (0xf0 + it_index);

    md := Mbedtls.mbedtls_md_info_from_type(.SHA256);

    require(md != null);

    prk: [32] u8;
    okm: [42] u8;

    expect_equal(Mbedtls.mbedtls_hkdf_extract(md, salt.data, salt.count, ikm.data, ikm.count, prk.data), 0);
    expect_equal(hex_of(prk), "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5");

    expect_equal(Mbedtls.mbedtls_hkdf(md, salt.data, salt.count, ikm.data, ikm.count, info.data, info.count, okm.data, okm.count), 0);
    expect_equal(hex_of(okm), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865");
} @test

constant_time_compare_tells_equal_from_different :: () {
    a := "0123456789abcdef";
    b := "0123456789abcdef";
    c := "0123456789abcdeg";

    expect_equal(Mbedtls.mbedtls_ct_memcmp(a.data, b.data, cast(u64) a.count), 0);
    expect(Mbedtls.mbedtls_ct_memcmp(a.data, c.data, cast(u64) a.count) != 0);
    expect_equal(Mbedtls.mbedtls_ct_memcmp(a.data, c.data, 15), 0);
} @test
