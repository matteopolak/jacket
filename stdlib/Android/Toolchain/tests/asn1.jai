// DER values are read as tag, length and content. The vectors are from X.690 and RFC 5280: the OID of
// sha256WithRSAEncryption and a SEQUENCE of two small INTEGERs.
#import "Basic";
T :: #import "internal/android-toolchain";

main :: () {
    // Short and long length forms.
    for input: string.["\x05", "\x81\x80", "\x82\x01\x00"] {
        cursor := input;
        ok, length := T.parse_wire_length(*cursor);
        print("length from % bytes: %\n", input.count, length);
        assert(ok && cursor.count == 0);
    }

    cursor := "\x82\x01\x00";
    _, length := T.parse_wire_length(*cursor);

    assert(length == 256);

    // SEQUENCE { INTEGER 5, INTEGER 7 } followed by one more byte.
    der := "\x30\x06\x02\x01\x05\x02\x01\x07\xff";

    cursor = der;
    ok, value := T.parse_wire_value(*cursor);

    print("sequence: content %, whole %, left %\n", value.content.count, value.value_data.count, cursor.count);
    assert(ok);
    assert(value.universal_type == .SEQUENCE && value.length_value == .CONSTRUCTED && value.class == .UNIVERSAL);
    assert(value.content.count == 6 && value.value_data.count == 8 && cursor.count == 1);

    inner := value.content;
    first_ok, first := T.parse_wire_value(*inner);

    assert(first_ok && first.universal_type == .INTEGER && first.content == "\x05");
    second_ok, second := T.parse_wire_value(*inner);

    assert(second_ok && second.content == "\x07" && inner.count == 0);

    // 1.2.840.113549.1.1.11
    oid := T.asn1_decode_object_identifier("\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b");

    print("oid arcs: %\n", oid.parts_count);
    assert(oid.parts_count == 7);
    expected := u64.[1, 2, 840, 113549, 1, 1, 11];
    for expected assert(oid.parts[it_index] == it);

    print("ok\n");
}
