#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Is one parsed DER value: its tag, the content bytes, and the whole encoding including tag and length.
//
// The strings point into the parsed data.
ASN1_Value :: struct {
    using tag: ASN1_Tag;
    content: string;
    value_data: string;
}

#scope_export
parse_wire_value :: (s: *string) -> bool, ASN1_Value {
    start := s.*;
    valid_tag, tag := parse_wire_tag(s);

    if !valid_tag return false, .{};

    valid_length, length := parse_wire_length(s);
    if !valid_length return false, .{};

    if length > cast(u64) s.count {
        wire_failure("ASN.1 value content exceeds input");
        return false, .{};
    }

    value: ASN1_Value;
    value.tag = tag;
    value.content = .{ cast(s64) length, s.data };
    s.data += length;
    s.count -= cast(s64) length;
    value.value_data = .{ start.count - s.count, start.data };

    return true, value;
}
