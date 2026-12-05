#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Parses the binary XML in `m.raw_data` into `m`. Returns false for malformed input and for features the reader
// does not support (styled strings, more than one root element, unknown chunk types). On failure `m` may be
// half filled; the caller frees it with [Tc_deinit].
parse_binary_manifest :: (m: *Tc_Android_Manifest_Binary) -> bool {
    bytes := m.raw_data;
    if bytes.count < 8 || !bytes.data return false;
    if xml_u16(bytes.data) != CHUNK_DOCUMENT || xml_u16(bytes.data + 2) != 8 || xml_u32(bytes.data + 4) != bytes.count return false;

    walk: Manifest_Walk;

    defer array_free(walk.open_elements);
    defer array_free(walk.open_namespaces);

    at: s64 = 8;
    while at < bytes.count {
        if bytes.count - at < 8 return false;

        chunk := bytes.data + at;
        kind := xml_u16(chunk);
        header_size := cast(s64) xml_u16(chunk + 2);
        size := cast(s64) xml_u32(chunk + 4);

        if header_size < 8 || size < header_size || size > bytes.count - at || size % 4 != 0 return false;

        if kind == CHUNK_STRING_POOL {
            if walk.saw_pool || header_size < 28 return false;

            walk.saw_pool = true;
            if !parse_string_pool(m, chunk, header_size, size) return false;
        } else if kind == CHUNK_RESOURCE_IDS {
            if !walk.saw_pool || m.resource_ids.data || header_size != 8 || (size - header_size) / 4 > m.string_pool.count return false;

            count := (size - 8) / 4;

            m.resource_ids = .{ count, cast(*u32) alloc(count * 4) };
            if count > 0 && !m.resource_ids.data return false;
            for i: 0..count - 1 m.resource_ids[i] = xml_u32(chunk + 8 + i * 4);
        } else {
            if !walk.saw_pool || header_size < 16 return false;

            body := chunk + header_size;
            body_size := size - header_size;

            if kind == CHUNK_NAMESPACE_START || kind == CHUNK_NAMESPACE_END {
                if !parse_namespace_chunk(m, *walk, kind, body, body_size) return false;
            } else if kind == CHUNK_ELEMENT_START || kind == CHUNK_ELEMENT_END {
                if !parse_element_chunk(m, *walk, kind, body, body_size) return false;
            } else if kind == CHUNK_TEXT {
                if body_size < 12 || !pool_ref_ok(m, xml_u32(body)) return false;
            } else return false;
        }

        at += size;
    }

    return walk.saw_pool && walk.roots == 1 && walk.open_elements.count == 0 && walk.open_namespaces.count == 0;
}

// Counts the UTF-16 code units that the UTF-8 text `s` needs. Returns false and 0 when `s` is not well-formed
// UTF-8 (bad lead byte, truncated or overlong sequence, surrogate or value above U+10FFFF).
utf16_unit_count :: (s: string) -> bool, u32 {
    pos: s64;
    units: u32;

    while pos < s.count {
        lead := s[pos];
        if lead < 0x80 {
            pos += 1;
            units += 1;
            continue;
        }

        length := 0;
        code: u32;
        smallest: u32;

        if lead >= 0xc2 && lead <= 0xdf {
            length = 2;
            code = lead & 31;
            smallest = 0x80;
        } else if lead >= 0xe0 && lead <= 0xef {
            length = 3;
            code = lead & 15;
            smallest = 0x800;
        } else if lead >= 0xf0 && lead <= 0xf4 {
            length = 4;
            code = lead & 7;
            smallest = 0x10000;
        } else return false, 0;

        if length > s.count - pos return false, 0;

        for i: 1..length - 1 {
            next := s[pos + i];
            if next < 0x80 || next > 0xbf return false, 0;
            code = (code << 6) | (next & 63);
        }

        if code < smallest || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff) return false, 0;

        units += ifx code >= 0x10000 then cast(u32) 2 else 1;
        pos += length;
    }

    return true, units;
}

#scope_file

// What the chunk loop tracks across chunks.
Manifest_Walk :: struct {
    saw_pool: bool;
    // Top-level elements seen so far; a manifest has exactly one.
    roots: int;
    // Start tags still waiting for their end tag, as name | namespace << 32.
    open_elements: [..] u64;
    // Namespace declarations still open, as prefix | uri << 32.
    open_namespaces: [..] u64;
}

xml_u16 :: (p: *u8) -> u16 {
    return (cast(u16) p[0]) | ((cast(u16) p[1]) << 8);
}

xml_u32 :: (p: *u8) -> u32 {
    return (cast(u32) xml_u16(p)) | ((cast(u32) xml_u16(p + 2)) << 16);
}

// True when `index` names a string in the pool, or equals NO_STRING and `optional` is set.
pool_ref_ok :: (m: *Tc_Android_Manifest_Binary, index: u32, optional := false) -> bool {
    return (optional && index == NO_STRING) || index < m.string_pool.count;
}

// Reads the string pool chunk at `chunk` (`header_size` bytes of header, `size` bytes in all) into `m.string_pool`.
parse_string_pool :: (m: *Tc_Android_Manifest_Binary, chunk: *u8, header_size: s64, size: s64) -> bool {
    count := cast(s64) xml_u32(chunk + 8);
    style_count := cast(s64) xml_u32(chunk + 12);
    strings_start := cast(s64) xml_u32(chunk + 20);
    strings_end := cast(s64) xml_u32(chunk + 24);

    if count > (size - header_size) / 4 || style_count > (size - header_size - count * 4) / 4 return false;
    if strings_start < header_size + (count + style_count) * 4 || strings_start > size return false;
    if strings_end == 0 strings_end = size;
    if strings_end < strings_start || strings_end > size return false;
    // Styled text is not supported.
    if style_count != 0 return false;

    storage := cast(*string) alloc(count * size_of(string));
    if count > 0 && !storage return false;

    m.string_pool = .{ count, storage };
    memset(m.string_pool.data, 0, count * size_of(string));

    is_utf8 := (xml_u32(chunk + 16) & 0x100) != 0;

    for i: 0..count - 1 {
        offset := cast(s64) xml_u32(chunk + header_size + i * 4);
        if offset >= strings_end - strings_start return false;

        text: String_Builder;

        defer free_buffers(*text);

        decoded: bool;
        if is_utf8 decoded = decode_utf8_string(*text, chunk, strings_start + offset, strings_end);
        else decoded = decode_utf16_string(*text, chunk, strings_start + offset, strings_end);
        if !decoded return false;

        m.string_pool[i] = builder_to_string(*text);
    }

    return true;
}

// Appends the pool string stored as UTF-8 at `chunk + at`, validating its recorded lengths.
decode_utf8_string :: (text: *String_Builder, chunk: *u8, at: s64, limit: s64) -> bool {
    pos := at;
    valid: bool;
    units: s64;
    length: s64;

    units, pos, valid = read_pool_length(chunk, pos, limit, true);
    if !valid return false;

    length, pos, valid = read_pool_length(chunk, pos, limit, true);
    if !valid || length >= limit - pos || chunk[pos + length] != 0 return false;

    well_formed, actual_units := utf16_unit_count(string.{ length, chunk + pos });
    if !well_formed || actual_units != units return false;

    append(text, chunk + pos, length);

    return true;
}

// Appends the pool string stored as UTF-16 at `chunk + at`, re-encoded as UTF-8.
decode_utf16_string :: (text: *String_Builder, chunk: *u8, at: s64, limit: s64) -> bool {
    length, pos, valid := read_pool_length(chunk, at, limit, false);
    if !valid || limit - pos < 2 || length > (limit - pos - 2) / 2 return false;

    j: s64;
    while j < length {
        code := cast(u32) xml_u16(chunk + pos + j * 2);
        if code >= 0xd800 && code <= 0xdbff {
            if j + 1 >= length return false;

            low := cast(u32) xml_u16(chunk + pos + (j + 1) * 2);
            if low < 0xdc00 || low > 0xdfff return false;

            code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
            j += 1;
        } else if code >= 0xdc00 && code <= 0xdfff return false;

        append_utf8(text, code);
        j += 1;
    }

    return xml_u16(chunk + pos + length * 2) == 0;
}

// Reads a string length that takes one unit, or two when the top bit of the first is set. A unit is a byte
// for UTF-8 and a 16-bit value otherwise. Returns the length, the position after it, and whether it fit
// before `limit`.
read_pool_length :: (chunk: *u8, pos_in: s64, limit: s64, utf8: bool) -> s64, s64, bool {
    pos := pos_in;
    unit: s64 = ifx utf8 then 1 else 2;

    if limit - pos < unit return 0, pos, false;

    value := cast(s64) chunk[pos];
    if !utf8 value = xml_u16(chunk + pos);

    pos += unit;
    long_flag: s64 = ifx utf8 then 0x80 else 0x8000;
    if (value & long_flag) != 0 {
        if limit - pos < unit return 0, pos, false;

        low_part := cast(s64) chunk[pos];
        if !utf8 low_part = xml_u16(chunk + pos);

        value = ((value & (long_flag - 1)) * long_flag * 2) + low_part;
        pos += unit;
    }

    return value, pos, true;
}

// Appends the UTF-8 encoding of the code point `code` to `text`.
append_utf8 :: (text: *String_Builder, code: u32) {
    bytes: [4] u8;
    length := 1;

    if code < 0x80 bytes[0] = cast(u8) code;
    else {
        if code < 0x800 {
            length = 2;
            bytes[0] = cast(u8) (0xc0 | (code >> 6));
        } else if code < 0x10000 {
            length = 3;
            bytes[0] = cast(u8) (0xe0 | (code >> 12));
        } else {
            length = 4;
            bytes[0] = cast(u8) (0xf0 | (code >> 18));
        }

        for i: 1..length - 1 bytes[i] = cast(u8) (0x80 | ((code >> ((length - i - 1) * 6)) & 0x3f));
    }

    append(text, *bytes[0], length);
}

// Handles a namespace start or end chunk whose body is `body`.
parse_namespace_chunk :: (m: *Tc_Android_Manifest_Binary, walk: *Manifest_Walk, kind: u16, body: *u8, body_size: s64) -> bool {
    if body_size < 8 || !pool_ref_ok(m, xml_u32(body)) || !pool_ref_ok(m, xml_u32(body + 4)) return false;

    key := (cast(u64) xml_u32(body)) | ((cast(u64) xml_u32(body + 4)) << 32);

    if kind == CHUNK_NAMESPACE_START {
        array_add(*walk.open_namespaces, key);
        uri := m.string_pool[xml_u32(body + 4)];
        if uri == ANDROID_NAMESPACE_URI m.android_namespace = .{ m.string_pool[xml_u32(body)], uri };
        return true;
    }

    if walk.open_namespaces.count == 0 || walk.open_namespaces[walk.open_namespaces.count - 1] != key return false;

    walk.open_namespaces.count -= 1;

    return true;
}

// Handles an element start or end chunk whose body is `body`, and appends the element to `m.elements`.
parse_element_chunk :: (m: *Tc_Android_Manifest_Binary, walk: *Manifest_Walk, kind: u16, body: *u8, body_size: s64) -> bool {
    if body_size < 8 || !pool_ref_ok(m, xml_u32(body), true) || !pool_ref_ok(m, xml_u32(body + 4)) return false;

    name := xml_u32(body + 4);
    key := (cast(u64) name) | ((cast(u64) xml_u32(body)) << 32);
    element: Tc_Android_Manifest_Binary.Xml_Element;
    element.name = m.string_pool[name];

    if kind == CHUNK_ELEMENT_START {
        if walk.open_elements.count == 0 walk.roots += 1;

        array_add(*walk.open_elements, key);
        if body_size < 20 return false;

        first := cast(s64) xml_u16(body + 8);
        stride := cast(s64) xml_u16(body + 10);
        count := cast(s64) xml_u16(body + 12);

        if first < 20 || stride < 20 || first > body_size || count > (body_size - first) / stride return false;
        // The id, class and style attribute indexes may not point past the attribute list.
        for k: 0..2 if xml_u16(body + 14 + k * 2) > count return false;

        element.attributes = .{ count, cast(*Xml_Attribute) alloc(count * size_of(Xml_Attribute)) };
        if count > 0 && !element.attributes.data return false;

        for i: 0..count - 1 {
            at := body + first + i * stride;
            attribute := Xml_Attribute.{ .{ xml_u32(at) }, .{ xml_u32(at + 4) }, .{ xml_u32(at + 8) }, .{ xml_u16(at + 12), at[14], at[15], xml_u32(at + 16) } };
            value := attribute.typedValue;

            refs_ok := pool_ref_ok(m, attribute.ns.index, true) && pool_ref_ok(m, attribute.name.index) && pool_ref_ok(m, attribute.rawValue.index, true);
            value_ok := value.size == 8 && value.unused == 0 && (value.kind != VALUE_STRING || pool_ref_ok(m, value.data));

            if !refs_ok || !value_ok {
                free(element.attributes.data);
                return false;
            }

            element.attributes[i] = attribute;
        }
    } else {
        element.kind = .END;
        if walk.open_elements.count == 0 || walk.open_elements[walk.open_elements.count - 1] != key return false;
        walk.open_elements.count -= 1;
    }

    array_add(*m.elements, element);

    return true;
}
