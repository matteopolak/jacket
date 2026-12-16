// test: skip_on(.WASM, reason = "needs the Process module, which has no wasm target")
// DER values are read as tag, length and content. The vectors are from X.690 and RFC 5280: the OID of
// sha256WithRSAEncryption and a SEQUENCE of two small INTEGERs.
#import "Basic";
T :: #import "internal/android-toolchain";

main :: () {
    // Short and long length forms.
    for input: string.["\x05", "\x81\x80", "\x82\x01\x00"] {
        cursor := input;
        ok, length := T.der_read_length(*cursor);
        print("length from % bytes: %\n", input.count, length);
        assert(ok && cursor.count == 0);
    }

    cursor := "\x82\x01\x00";
    _, length := T.der_read_length(*cursor);

    assert(length == 256);

    // SEQUENCE { INTEGER 5, INTEGER 7 } followed by one more byte.
    der := "\x30\x06\x02\x01\x05\x02\x01\x07\xff";

    cursor = der;
    ok, value := T.der_read_element(*cursor);

    print("sequence: content %, whole %, left %\n", value.content.count, value.encoded.count, cursor.count);
    assert(ok);
    assert(value.universal_type == .SEQUENCE && value.form == .CONSTRUCTED && value.class == .UNIVERSAL);
    assert(value.content.count == 6 && value.encoded.count == 8 && cursor.count == 1);

    inner := value.content;
    first_ok, first := T.der_read_element(*inner);

    assert(first_ok && first.universal_type == .INTEGER && first.content == "\x05");
    second_ok, second := T.der_read_element(*inner);

    assert(second_ok && second.content == "\x07" && inner.count == 0);

    // 1.2.840.113549.1.1.11
    oid := T.der_decode_oid("\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b");

    print("oid arcs: %\n", oid.parts_count);
    assert(oid.parts_count == 7);
    expected := u64.[1, 2, 840, 113549, 1, 1, 11];
    for expected assert(oid.parts[it_index] == it);

    print("ok\n");
}

//= stdout
//| length from 1 bytes: 5
//| length from 2 bytes: 128
//| length from 3 bytes: 256
//| sequence: content 6, whole 8, left 1
//| oid arcs: 7
//| ok
