#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// One DER element. `content` is the payload and `encoded` the whole element, header included.
//
// Both strings point into the input that was read.
Asn_Element :: struct {
    using tag: Asn_Tag;
    content: string;
    encoded: string;
}

#scope_export
// Reads one element from the front of `s` and advances `s` past it.
//
// Fails, with a logged error and a failed assertion, on a bad tag, a bad length, or a length longer than the
// input that is left.
der_read_element :: (s: *string) -> bool, Asn_Element {
    start := s.*;
    tag_ok, tag := der_read_tag(s);

    if !tag_ok return false, .{};

    length_ok, length := der_read_length(s);
    if !length_ok return false, .{};

    if length > cast(u64) s.count {
        der_fail("ASN.1 value content exceeds input");
        return false, .{};
    }

    element: Asn_Element;
    element.tag = tag;
    element.content = .{ cast(s64) length, s.data };
    s.data += length;
    s.count -= cast(s64) length;
    element.encoded = .{ start.count - s.count, start.data };

    return true, element;
}
