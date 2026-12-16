// test: skip_on(.WASM, reason = "needs the Process module, which has no wasm target")
// A Java keystore with one private-key entry is the magic 0xfeedfeed, version 2, the entry, and a SHA-1 trailer over the
// password (as UTF-16BE), the text "Mighty Aphrodite" and everything before the trailer. The store here is assembled byte
// by byte from that layout, so reading it checks the reader against the format and not against the writer.
#import "Basic";
T :: #import "internal/android-toolchain";

put32 :: (b: *String_Builder, value: u32) {
    for 0..3 append(b, cast,trunc(u8) (value >> ((3 - it) * 8)));
}

put16 :: (b: *String_Builder, value: u16) {
    append(b, cast,trunc(u8) (value >> 8));
    append(b, cast,trunc(u8) value);
}

store_with :: (password: string, key: string, certificate: string) -> string {
    body: String_Builder;

    put32(*body, 0xfeedfeed);
    put32(*body, 2);
    put32(*body, 1);
    put32(*body, 1);
    put16(*body, 5);
    append(*body, "alias");
    for 0..7 append(*body, cast(u8) 0);

    put32(*body, cast(u32) key.count);
    append(*body, key);
    put32(*body, 1);
    put16(*body, 5);
    append(*body, "X.509");
    put32(*body, cast(u32) certificate.count);
    append(*body, certificate);
    content := builder_to_string(*body);

    wide: String_Builder;

    for password {
        append(*wide, cast(u8) 0);
        append(*wide, it);
    }

    append(*wide, "Mighty Aphrodite");
    append(*wide, content);
    digest := T.sha1(builder_to_string(*wide));

    out: String_Builder;

    append(*out, content);
    append(*out, digest.data, 20);

    return builder_to_string(*out);
}

main :: () {
    store := store_with("changeit", "encrypted-key-info", "certificate-der");

    print("store bytes %\n", store.count);

    ok, certificate, key := T.keystore_parse(store, "changeit");

    assert(ok);
    assert(certificate == "certificate-der" && key == "encrypted-key-info");

    // SHA-1 of "abc" is a9993e36 4706816a ba3e2571 7850c26c 9cd0d89d (FIPS 180-4).
    digest := T.sha1("abc");

    assert(digest[0] == 0xa9 && digest[1] == 0x99 && digest[19] == 0x9d);
    print("ok\n");
}

//= stdout
//| store bytes 103
//| ok
