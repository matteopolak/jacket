// Is an ASN.1 object identifier as up to 12 numeric arcs in `parts`, `parts_count` of them used.
ASN1_Object_Identifier :: struct {
    MAX_SUBIDENTIFIERS :: 12;
    parts: [MAX_SUBIDENTIFIERS] u64;
    parts_count := 0;
}

// The magic number at the start of a Java keystore file.
JKS_MAGIC: u32 : 0xfeedfeed;

// `JKS_MAGIC` as it reads when the bytes are taken in little-endian order.
JKS_MAGIC_LITTLE_ENDIAN :: #run -> u32 {
    return 0xfeedfeed;
}

// The object identifier of the encryption that Java keystores use.
OID_SUN_JKS_ENCRYPTION :: ASN1_Object_Identifier.{ parts_count = 11, parts = .[1, 3, 6, 1, 4, 1, 42, 2, 17, 1, 1, 0] };

// Returns whether `a` and `b` are identical, comparing all bytes of both values, including unused arcs.
asn1_oid_equals :: (a: ASN1_Object_Identifier, b: ASN1_Object_Identifier) -> bool {
    left := cast(*u8) *a;
    right := cast(*u8) *b;

    for index: 0..size_of(ASN1_Object_Identifier) - 1 {
        if left[index] != right[index] return false;
    }

    return true;
}
