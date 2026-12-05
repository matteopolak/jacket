#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// The class bits (the top two) of a DER identifier byte.
Asn_Tag_Class :: enum u8 {
    UNIVERSAL :: 0;
    APPLICATION :: 1;
    CONTEXT_SPECIFIC :: 2;
    PRIVATE :: 3;
}

// The constructed bit (bit 5) of a DER identifier byte.
Asn_Form :: enum u8 {
    PRIMITIVE :: 0;
    CONSTRUCTED :: 1;
}

// The universal tag numbers.
Asn_Universal :: enum u8 {
    RESERVED_FOR_ENCODING_RULES :: 0;
    BOOLEAN :: 1;
    INTEGER :: 2;
    BIT_STRING :: 3;
    OCTET_STRING :: 4;
    NULL :: 5;
    OBJECT_IDENTIFIER :: 6;
    OBJECT_DESCRIPTOR :: 7;
    REAL :: 9;
    ENUMERATED :: 10;
    EMBEDDED_PDV :: 11;
    UTF8_STRING :: 12;
    RELATIVE_OBJECT_IDENTIFIER :: 13;
    TIME :: 14;
    SEQUENCE :: 16;
    SET :: 17;
    NUMERIC_STRING :: 18;
    PRINTABLE_STRING :: 19;
    TELETEX_STRING :: 20;
    VIDEOTEX_STRING :: 21;
    IA5_STRING :: 22;
    UTC_TIME :: 23;
    GENERALIZED_TIME :: 24;
    GRAPHIC_STRING :: 25;
    VISIBLE_STRING :: 26;
    GENERAL_STRING :: 27;
    UNIVERSAL_STRING :: 28;
    BMP_STRING :: 30;
}

// A decoded DER identifier byte: tag number, constructed bit and class.
//
// `number` and `universal_type` are the same byte.
Asn_Tag :: struct {
    union {
        number: u8;
        universal_type: Asn_Universal;
    }
    form: Asn_Form;
    class: Asn_Tag_Class;
}

#scope_export
// Reads a one-byte identifier from the front of `s` and advances `s`.
//
// Only universal and context-specific classes are accepted. High tag numbers (31), the zero byte and the unused
// universal numbers 8, 15 and 29 are rejected with a logged error and a failed assertion.
der_read_tag :: (s: *string) -> bool, Asn_Tag {
    tag: Asn_Tag;

    if s.count < 1 {
        der_fail("missing ASN.1 tag");
        return false, tag;
    }

    first := s.data[0];
    number := first & 31;
    class_bits := first >> 6;

    if first == 0 || number == 31 || (class_bits != 0 && class_bits != 2) ||
       (class_bits == 0 && (number == 8 || number == 15 || number == 29)) {
        der_fail("unsupported ASN.1 identifier");
        return false, tag;
    }

    tag.number = cast(u8) number;
    tag.form = cast(Asn_Form) ((first >> 5) & 1);
    tag.class = cast(Asn_Tag_Class) (first >> 6);
    s.data += 1;
    s.count -= 1;

    return true, tag;
}

// Reads a definite DER length from the front of `s` and advances `s`.
//
// A length above 127 is a count byte followed by that many big-endian bytes, at most eight. The indefinite form
// and truncated input fail with a logged error and a failed assertion.
der_read_length :: (s: *string) -> bool, u64 {
    if s.count < 1 {
        der_fail("missing ASN.1 length");
        return false, 0;
    }

    first := s.data[0];
    if first < 128 {
        s.data += 1;
        s.count -= 1;
        return true, first;
    }

    byte_count: s64 = first & 127;
    if byte_count == 0 {
        der_fail("indefinite ASN.1 length is unsupported");
        return false, 0;
    }

    if byte_count > 8 || s.count - 1 < byte_count {
        der_fail("ASN.1 length is truncated or exceeds u64");
        return false, 0;
    }

    length: u64;
    for index: 1..byte_count length = (length << 8) | s.data[index];

    s.data += byte_count + 1;
    s.count -= byte_count + 1;

    return true, length;
}

// Logs `message` as an error and fails an assertion.
der_fail :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}
