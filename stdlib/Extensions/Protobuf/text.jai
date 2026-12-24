// The protobuf text format of generated messages, printed and parsed without a runtime schema.
// Like the JSON mapping, the code for a message is generated from its Jai type when a program
// first uses it, so a schema pays nothing for text until then.

// How to_text prints and from_text parses.
Text_Options :: struct {
    // Print on one line, fields separated by a space, instead of one field per line indented by
    // two spaces.
    single_line := false;
    // Print the unknown fields a message kept, by field number: varints as numbers, fixed-width
    // values as hex, and length-delimited values as a message when the bytes parse as one,
    // else as a string. The parser does not read them back.
    print_unknown_fields := false;
    // Skip fields and extensions the message doesn't have instead of failing. A name the
    // schema reserved is always skipped.
    ignore_unknown_fields := false;
    // Nesting of messages below the top-level one. Printing expands no Any past it.
    max_depth: s64 = 100;
    // The types a google.protobuf.Any may hold, written as `[type.googleapis.com/full.Name] { }`:
    // a schema module's `proto_text_registry`, or several joined into one array. An Any whose
    // type isn't listed prints as its `type_url` and `value` fields, and doesn't parse in the
    // expanded form.
    registry: [] Text_Type;
}

// One message type of an Any registry: its full .proto name and its text codec.
Text_Type :: struct {
    name: string;
    run: Text_Any_Proc;
}

// Writes `[url] { fields }` for the message in `bytes` (with `out`, after `first`'s field
// position), or reads `{ fields }` into the encoded bytes `result` (with `input`).
Text_Any_Proc :: #type (out: *Text_Out, first: *bool, input: *Text_In, bytes: [] u8, url: string, result: *[] u8) -> bool;

// The text codec of one message type, for Any. Generated schemas list one per message in
// `proto_text_registry`.
Text_Any :: struct(T: Type) {
    run :: (out: *Text_Out, first: *bool, input: *Text_In, bytes: [] u8, url: string, result: *[] u8) -> bool {
        if out {
            value, error := decode(T, bytes);

            defer T.proto_free(*value);

            if error.kind != .NONE return false;

            text_write_block(out, first, tprint("[%]", url), *value);

            return true;
        }

        value: T;
        saved := input.pr;
        blocks: *Storage_Block;

        input.pr = Reader.{ bytes = saved.bytes, pos = saved.pos, storage = *blocks };
        ok := text_read_block(input, *value);

        input.pr = saved;
        keep_blocks(*value, blocks);

        if ok {
            encoded, error := encode(value);

            if error.kind != .NONE {
                ok = text_fail(input, .BAD_VALUE, "an Any's message doesn't encode");
            } else result.* = encoded;
        }

        T.proto_free(*value);

        return ok;
    }
}

// The state of a running to_text, for Any codecs.
Text_Out :: struct {
    b: *String_Builder;
    options: Text_Options;
    depth: s64;
    chain: Message_Chain;
}

// The state of a running from_text, for Any codecs.
Text_In :: struct {
    text: string;
    pos: s64;
    depth: s64;
    pr: Reader;
    options: Text_Options;
    error: Protobuf_Error;
}

// The text format of a generated message, allocated with context.allocator. Every field that
// is set is printed in declaration order, then extensions.
//
// ```
// text := Proto.to_text(message, .{ single_line = true });
// defer free(text);
// ```
to_text :: (value: $T, options := Text_Options.{}) -> string {
    builder: String_Builder;

    write_text(*builder, value, options);

    return builder_to_string(*builder);
}

// Appends the text format of a message to a builder. A message that contains itself is printed once: the field
// that leads back to it is left out, and the first one found is logged.
write_text :: (builder: *String_Builder, value: $T, options := Text_Options.{}) {
    o := Text_Out.{ b = builder, options = options };
    v := value;
    first := true;

    text_write_fields(*o, *v, *first);
}

// Decodes a message from its text format. A failure releases everything and returns a zero
// value; the error's `message` says what was wrong, `offset` where in the text and `path`
// which field.
//
// ```
// value, error := Proto.from_text(Message, "name: 'x' tags: [1, 2]");
// defer Proto.free_protobuf(*value);
// ```
from_text :: ($T: Type, text: string, options := Text_Options.{}) -> T, Protobuf_Error {
    value: T;
    error := merge_text(*value, text, options);
    if error.kind != .NONE T.proto_free(*value);
    return value, error;
}

// Merges text format into a message: present scalars replace, repeated fields append,
// messages merge and map keys replace. A field that appears twice in the text, other than a
// repeated field or a map, fails with `.DUPLICATE_FIELD`. On failure the merged prefix stays
// owned by value.
merge_text :: (value: *$T, text: string, options := Text_Options.{}) -> Protobuf_Error {
    i := Text_In.{ text = text, options = options };
    blocks := blocks_of(value);

    defer keep_blocks(value, blocks);

    i.pr = Reader.{ bytes = .{ text.count, text.data }, storage = *blocks };

    if !text_read_message(*i, value, 0) return i.error;

    #if T.proto_has_required {
        context.protobuf_chain = .{};

        r := Reader.{ options = .{ max_depth = 2147483647 } };
        if !T.proto_check(value, *r) return r.error;
    }

    return .{};
}

#scope_module

// ---- writing ----

text_start :: (o: *Text_Out, first: *bool) {
    if o.options.single_line {
        if !first.* append(o.b, " ");
    } else for 1..o.depth append(o.b, "  ");

    first.* = false;
}

text_end :: inline (o: *Text_Out) {
    if !o.options.single_line append(o.b, "\n");
}

// `name {`, then the fields of the message one level in, then `}`.
text_write_block :: (o: *Text_Out, first: *bool, name: string, v: *$T) {
    link := Message_Link.{ address = v, type = T };
    cyclic := o.chain.cyclic;

    if !follow_message(*o.chain, *link) {
        if !cyclic log_error("Extensions/Protobuf: a message of type % contains itself; the field % is left out where it does", T, name);
        return;
    }

    defer o.chain.top = link.above;

    text_start(o, first);
    append(o.b, name);
    append(o.b, " {");

    if !o.options.single_line append(o.b, "\n");

    o.depth += 1;

    inner := false;

    text_write_fields(o, v, *inner);

    o.depth -= 1;

    if o.options.single_line append(o.b, " }");
    else {
        for 1..o.depth append(o.b, "  ");
        append(o.b, "}\n");
    }
}

text_write_fields :: (o: *Text_Out, v: *$T, first: *bool) {
    #insert -> string {
        return text_writer_code(T);
    };
}

// One field: skipped when absent (or default, for implicit presence), else one line per
// value. A message prints under its group name when it has one.
text_put :: (o: *Text_Out, first: *bool, value: *$T, name: string, group: string, $flags: Json_Flags, names: [] string) {
    info :: #run type_info(T);

    #if #run json_is_optional(type_info(T)) {
        if !value.has return;
        text_one(o, first, name, *value.value, flags, names);
    } else #if info.type == .POINTER {
        if !value.* return;
        text_write_block(o, first, ifx group.count then group else name, value.*);
    } else #if info.type == .ARRAY && (cast(*Type_Info_Array) info).array_type == .RESIZABLE {
        for *value.* text_one(o, first, ifx group.count then group else name, it, flags, names);
    } else {
        #if !(flags & .FORCE) {
            #if info.type != .STRUCT if json_is_default(value.*) return;
        }

        text_one(o, first, ifx group.count then group else name, value, flags, names);
    }
}

// A value that is certainly printed: `name: scalar` or `name { message }`.
text_one :: (o: *Text_Out, first: *bool, name: string, value: *$T, $flags: Json_Flags, names: [] string) {
    info :: #run type_info(T);

    #if info.type == .POINTER {
        if value.* text_write_block(o, first, name, value.*);
        else {
            empty: type_of(value.*.*);
            text_write_block(o, first, name, *empty);
        }
    } else #if info.type == .STRUCT text_write_block(o, first, name, value);
    else {
        text_start(o, first);
        append(o.b, name);
        append(o.b, ": ");
        text_scalar(o, value, flags, names);
        text_end(o);
    }
}

text_scalar :: (o: *Text_Out, value: *$T, $flags: Json_Flags, names: [] string) {
    info :: #run type_info(T);

    #if T == bool append(o.b, ifx value.* then "true" else "false");
    else #if T == s32 || T == u32 || T == s64 || T == u64 print(o.b, "%", value.*);
    else #if T == float32 || T == float64 text_write_float(o, value.*);
    else #if T == string text_write_quoted(o.b, cast([] u8) value.*, true);
    else #if T == [] u8 text_write_quoted(o.b, value.*, false);
    else #if info.type == .ENUM {
        number := cast(s64) value.*;
        name, found := enum_json_name(T, number, names);

        if found append(o.b, name);
        else print(o.b, "%", number);
    }
}

text_write_float :: (o: *Text_Out, x: $T) {
    if x != x append(o.b, "nan");
    else if x > JSON_FLOAT_MAX append(o.b, "inf");
    else if x < -JSON_FLOAT_MAX append(o.b, "-inf");
    else {
        w: Json.Json_Writer;
        w.builder = o.b;

        #if T == float32 Json.json_write_float32(*w, x);
        else Json.json_write_float64(*w, x);
    }
}

// A quoted literal. Valid UTF-8 prints as it is when `utf8` is set (a string field); every other
// byte outside printable ASCII prints as a three-digit octal escape.
text_write_quoted :: (b: *String_Builder, bytes: [] u8, utf8: bool) {
    append(b, "\"");

    i := 0;

    while i < bytes.count {
        c := bytes[i];

        if c == #char "\"" append(b, "\\\"");
        else if c == #char "\\" append(b, "\\\\");
        else if c == #char "\n" append(b, "\\n");
        else if c == #char "\r" append(b, "\\r");
        else if c == #char "\t" append(b, "\\t");
        else if c >= 32 && c < 127 append(b, c);
        else {
            if utf8 && c >= 128 {
                n := text_utf8_length(bytes, i);

                if n > 0 {
                    append(b, string.{ n, bytes.data + i });
                    i += n;
                    continue;
                }
            }

            append(b, "\\");
            append(b, #char "0" + (c >> 6));
            append(b, #char "0" + ((c >> 3) & 7));
            append(b, #char "0" + (c & 7));
        }

        i += 1;
    }

    append(b, "\"");
}

// The length of the valid UTF-8 sequence that starts at `at`, or 0.
text_utf8_length :: (bytes: [] u8, at: s64) -> s64 {
    c := bytes[at];
    left := bytes.count - at;

    cont :: (b: u8) -> bool {
        return b >= 0x80 && b <= 0xbf;
    };

    if c >= 0xc2 && c <= 0xdf {
        if left >= 2 && cont(bytes[at + 1]) return 2;
    } else if c >= 0xe0 && c <= 0xef {
        if left >= 3 && cont(bytes[at + 1]) && cont(bytes[at + 2]) {
            b := bytes[at + 1];
            if c == 0xe0 && b < 0xa0 return 0;
            if c == 0xed && b > 0x9f return 0;
            return 3;
        }
    } else if c >= 0xf0 && c <= 0xf4 {
        if left >= 4 && cont(bytes[at + 1]) && cont(bytes[at + 2]) && cont(bytes[at + 3]) {
            b := bytes[at + 1];
            if c == 0xf0 && b < 0x90 return 0;
            if c == 0xf4 && b > 0x8f return 0;
            return 4;
        }
    }

    return 0;
}

// A map field: one `name { key: k value: v }` per entry, in the map's own order.
text_put_map :: (o: *Text_Out, first: *bool, map: *$M, name: string, $flags: Json_Flags, names: [] string) {
    #if #run json_map_mode(type_info(M)) == .ARRAY {
        for *map.* text_put_entry(o, first, name, *it.key, *it.value, flags, names);
    } else for item, k: map.* {
        key := k;
        copy := item;
        text_put_entry(o, first, name, *key, *copy, flags, names);
    }
}

text_put_entry :: (o: *Text_Out, first: *bool, name: string, key: *$K, value: *$V, $flags: Json_Flags, names: [] string) {
    text_start(o, first);
    append(o.b, name);
    append(o.b, " {");

    if !o.options.single_line append(o.b, "\n");

    o.depth += 1;

    inner := false;

    text_one(o, *inner, "key", key, 0, .[]);
    text_one(o, *inner, "value", value, flags, names);

    o.depth -= 1;

    if o.options.single_line append(o.b, " }");
    else {
        for 1..o.depth append(o.b, "  ");
        append(o.b, "}\n");
    }
}

// A set extension, printed as `[full.name]: value` or `[full.name] { }`.
text_put_extension :: (o: *Text_Out, first: *bool, v: *$E, extension: Extension(E, $T, $kind), name: string) {
    value, found := get(v, extension);
    if !found return;

    #if kind == .MESSAGE || kind == .GROUP defer free_message(*value);

    text_one(o, first, name, *value, json_extension_flags(kind), .[]);
}

text_put_extension :: (o: *Text_Out, first: *bool, v: *$E, extension: Repeated_Extension(E, $T, $kind), name: string) {
    values := get(v, extension);

    defer {
        #if kind == .MESSAGE || kind == .GROUP for *values T.proto_free(it);
        array_free(values);
    }

    for *values text_one(o, first, name, it, json_extension_flags(kind), .[]);
}

// An Any with a known type prints expanded; anything else prints as its two fields, as does one
// that would expand past max_depth, where the parser would reject it.
text_put_any :: (o: *Text_Out, first: *bool, v: *$T) -> bool {
    if !v.type_url.count && !v.value.count return false;
    if o.depth >= o.options.max_depth return false;
    if !text_url_ok(v.type_url) return false;

    type := text_find_type(*o.options, v.type_url);
    if !type return false;

    return type.run(o, first, null, v.value, v.type_url, null);
}

text_find_type :: (options: *Text_Options, url: string) -> *Text_Type {
    name := url;
    slash := find_index_from_right(url, #char "/");

    if slash >= 0 name = slice(url, slash + 1, url.count - slash - 1);

    for *options.registry if it.name == name return it;

    return null;
}

// Whether a type URL can be written between brackets and read back.
text_url_ok :: (url: string) -> bool {
    slash := find_index_from_right(url, #char "/");
    if slash <= 0 return false;

    for url if !text_url_char(it) return false;

    return text_valid_type_name(slice(url, slash + 1, url.count - slash - 1)) && text_valid_prefix(slice(url, 0, slash + 1));
}

// ---- unknown fields ----

// Prints `bytes`, wire-format fields, as `number: value`, skipping the field numbers `known`.
text_put_unknown :: (o: *Text_Out, first: *bool, bytes: [] u8, known: [] s64, depth: s64 = 0) {
    pos := 0;

    while pos < bytes.count {
        tag, after, ok := text_varint(bytes, pos);
        if !ok return;

        number := cast(s64) (tag >> 3);
        wire := tag & 7;
        end := text_wire_extent(bytes, after, wire, depth);

        if end < 0 return;

        if array_find(known, number) {
            pos = end;
            continue;
        }

        name := tprint("%", number);

        if wire == 0 {
            value, _, _ := text_varint(bytes, after);

            text_start(o, first);
            print(o.b, "%: %", name, value);
            text_end(o);
        } else if wire == 1 {
            text_start(o, first);
            append(o.b, name);
            append(o.b, ": 0x");
            text_hex(o.b, bytes, after, 8);
            text_end(o);
        } else if wire == 5 {
            text_start(o, first);
            append(o.b, name);
            append(o.b, ": 0x");
            text_hex(o.b, bytes, after, 4);
            text_end(o);
        } else if wire == 2 {
            length, start, _ := text_varint(bytes, after);
            payload: [] u8 = .{ cast(s64) length, bytes.data + start };

            if payload.count && text_wire_valid(payload, depth + 1) text_put_unknown_block(o, first, name, payload, depth + 1);
            else {
                text_start(o, first);
                append(o.b, name);
                append(o.b, ": ");
                text_write_quoted(o.b, payload, false);
                text_end(o);
            }
        } else if wire == 3 {
            // The group's fields end where its end tag begins.
            inner := after;

            while true {
                t, next, _ := text_varint(bytes, inner);
                if t & 7 == 4 break;
                inner = text_wire_extent(bytes, next, t & 7, depth + 1);
            }

            text_put_unknown_block(o, first, name, .{ inner - after, bytes.data + after }, depth + 1);
        }

        pos = end;
    }
}

text_put_unknown_block :: (o: *Text_Out, first: *bool, name: string, payload: [] u8, depth: s64) {
    text_start(o, first);
    append(o.b, name);
    append(o.b, " {");

    if !o.options.single_line append(o.b, "\n");

    o.depth += 1;

    inner := false;

    text_put_unknown(o, *inner, payload, .[], depth);

    o.depth -= 1;

    if o.options.single_line append(o.b, " }");
    else {
        for 1..o.depth append(o.b, "  ");
        append(o.b, "}\n");
    }
}

text_hex :: (b: *String_Builder, bytes: [] u8, at: s64, count: s64) {
    digits :: "0123456789abcdef";

    for k: 0..count - 1 {
        c := bytes[at + count - 1 - k];

        append(b, digits[c >> 4]);
        append(b, digits[c & 15]);
    }
}

// A varint at `at`: its value, the position after it, and whether it was complete.
text_varint :: (bytes: [] u8, at: s64) -> u64, s64, bool {
    value: u64;
    pos := at;

    for 0..9 {
        if pos >= bytes.count return 0, pos, false;

        c := bytes[pos];

        pos += 1;
        value |= (cast(u64) (c & 0x7f)) << cast(u64) (7 * it);

        if !(c & 0x80) return value, pos, true;
    }

    return 0, pos, false;
}

// Where the value of a field with wire type `wire` ends when it starts at `at`, or -1 when the
// bytes aren't a complete value. A group ends after its end tag.
text_wire_extent :: (bytes: [] u8, at: s64, wire: u64, depth: s64) -> s64 {
    if depth > 100 return -1;

    if wire == 0 {
        _, after, ok := text_varint(bytes, at);
        return ifx ok then after else -1;
    }

    if wire == 1 return ifx at + 8 <= bytes.count then at + 8 else -1;
    if wire == 5 return ifx at + 4 <= bytes.count then at + 4 else -1;

    if wire == 2 {
        length, after, ok := text_varint(bytes, at);
        if !ok || length > cast(u64) (bytes.count - after) return -1;
        return after + cast(s64) length;
    }

    if wire == 3 {
        pos := at;

        while pos < bytes.count {
            tag, after, ok := text_varint(bytes, pos);
            if !ok return -1;
            if tag & 7 == 4 return after;

            pos = text_wire_extent(bytes, after, tag & 7, depth + 1);
            if pos < 0 return -1;
        }
    }

    return -1;
}

// Whether `bytes` is a sequence of complete wire-format fields.
text_wire_valid :: (bytes: [] u8, depth: s64) -> bool {
    pos := 0;

    while pos < bytes.count {
        tag, after, ok := text_varint(bytes, pos);
        if !ok || tag >> 3 == 0 return false;

        pos = text_wire_extent(bytes, after, tag & 7, depth);
        if pos < 0 return false;
    }

    return true;
}

// ---- reading ----

text_fail_at :: (i: *Text_In, kind: Protobuf_Error_Kind, message: string, offset: s64) -> bool {
    if i.error.kind == .NONE i.error = .{ kind = kind, offset = offset, message = copy_string(message,, temp) };
    return false;
}

text_fail :: (i: *Text_In, kind: Protobuf_Error_Kind, message: string) -> bool {
    return text_fail_at(i, kind, message, i.pos);
}

// Adds a field name to a failed parse's path, innermost first.
text_path :: (i: *Text_In, name: string, index: s64 = -1) -> bool {
    prefix := name;
    if index >= 0 prefix = tprint("%[%]", name, index);

    old := i.error.path;

    if !old.count i.error.path = copy_string(prefix,, temp);
    else if old[0] == #char "[" i.error.path = tprint("%%", prefix, old);
    else i.error.path = tprint("%.%", prefix, old);

    return false;
}

// Skips whitespace and `#` comments.
text_skip :: (i: *Text_In) {
    while i.pos < i.text.count {
        c := i.text[i.pos];

        if c == #char "#" {
            while i.pos < i.text.count && i.text[i.pos] != #char "\n" i.pos += 1;
        } else if c == 32 || (c >= 9 && c <= 13) i.pos += 1;
        else break;
    }
}

// The next character after whitespace, or 0 at the end.
text_peek :: (i: *Text_In) -> u8 {
    text_skip(i);
    if i.pos >= i.text.count return 0;
    return i.text[i.pos];
}

text_is_digit :: inline (c: u8) -> bool {
    return c >= #char "0" && c <= #char "9";
}

text_is_letter :: inline (c: u8) -> bool {
    return (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z");
}

text_is_ident_start :: inline (c: u8) -> bool {
    return text_is_letter(c) || c == #char "_";
}

text_hex_value :: (c: u8) -> s64 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;
    return -1;
}

// A field name after whitespace. A number in its place is an unknown field printed by number, which the
// text format can't read back.
text_read_field_name :: (i: *Text_In) -> string, bool {
    if text_is_digit(text_peek(i)) return "", text_fail(i, .UNKNOWN_FIELD, "a field number where a name belongs; unknown fields print by number but can't be read back");

    return text_read_ident(i);
}

// An identifier after whitespace.
text_read_ident :: (i: *Text_In) -> string, bool {
    if !text_is_ident_start(text_peek(i)) return "", text_fail(i, .BAD_TEXT, "expected a name");

    start := i.pos;

    while i.pos < i.text.count && (text_is_ident_start(i.text[i.pos]) || text_is_digit(i.text[i.pos])) i.pos += 1;

    return slice(i.text, start, i.pos - start), true;
}

// The optional `,` or `;` after a field.
text_separator :: (i: *Text_In) {
    c := text_peek(i);
    if c == #char "," || c == #char ";" i.pos += 1;
}

text_url_char :: (c: u8) -> bool {
    if text_is_letter(c) || text_is_digit(c) return true;

    for "._~!$&'()*+,;=/%-" if it == c return true;

    return false;
}

// Dotted identifiers, as in `proto.package.Name`.
text_valid_type_name :: (name: string) -> bool {
    if !name.count return false;

    start := true;

    for name {
        if start {
            if !text_is_ident_start(it) return false;
            start = false;
        } else if it == #char "." start = true;
        else if !text_is_ident_start(it) && !text_is_digit(it) return false;
    }

    return !start;
}

// A type URL's prefix, up to and including its last `/`: not empty, not rooted, and every `%`
// followed by two hex digits.
text_valid_prefix :: (prefix: string) -> bool {
    if prefix.count < 2 || prefix[0] == #char "/" return false;

    for prefix if it == #char "%" {
        if it_index + 2 >= prefix.count || text_hex_value(prefix[it_index + 1]) < 0 || text_hex_value(prefix[it_index + 2]) < 0 return false;
    }

    return true;
}

// `[name]` with the whitespace and comments inside it removed.
text_read_bracket :: (i: *Text_In) -> string, bool {
    start := i.pos;

    i.pos += 1;

    b: String_Builder;
    b.allocator = temp;

    while true {
        text_skip(i);

        if i.pos >= i.text.count return "", text_fail_at(i, .BAD_TEXT, "an extension or Any type name isn't closed", start);

        c := i.text[i.pos];

        if c == #char "]" {
            i.pos += 1;
            break;
        }

        if !text_url_char(c) return "", text_fail(i, .BAD_TEXT, "a character that can't be in an extension or Any type name");

        append(*b, c);
        i.pos += 1;
    }

    name := builder_to_string(*b,, temp);
    slash := find_index_from_right(name, #char "/");

    if slash >= 0 {
        if !text_valid_prefix(slice(name, 0, slash + 1)) return "", text_fail_at(i, .BAD_TEXT, "an Any type URL needs a prefix that doesn't start with `/` and has valid percent escapes", start);
        if !text_valid_type_name(slice(name, slash + 1, name.count - slash - 1)) return "", text_fail_at(i, .BAD_TEXT, "an Any type URL doesn't end in a type name", start);
    } else if !text_valid_type_name(name) return "", text_fail_at(i, .BAD_TEXT, "an extension name isn't a dotted name", start);

    return name, true;
}

text_seen :: inline (i: *Text_In, seen: *u64, bit: s64, key: string) -> bool {
    mask := (cast(u64) 1) << cast(u64) (bit & 63);

    if seen[bit >> 6] & mask {
        text_fail(i, .DUPLICATE_FIELD, tprint("`%` is specified more than once", key));
        return false;
    }

    seen[bit >> 6] |= mask;

    return true;
}

// After a field's name: `:`, required for a scalar and optional before a message.
text_colon :: (i: *Text_In, required: bool) -> bool {
    if text_peek(i) == #char ":" {
        i.pos += 1;
        return true;
    }

    if required return text_fail(i, .BAD_TEXT, "expected `:` after the field name");

    return true;
}

// Whether the value of a field of type T is a message (which may leave out the `:`).
text_is_message :: ($T: Type) -> bool {
    info :: #run type_info(T);

    #if info.type == .POINTER return true;
    else #if info.type == .STRUCT return !json_is_optional(info);
    else return false;
}

text_read_message :: (i: *Text_In, v: *$T, closer: u8) -> bool {
    #insert -> string {
        return text_reader_code(T);
    };
}

// `{ fields }` or `< fields >`, after an optional `:` that the caller has taken.
text_read_block :: (i: *Text_In, v: *$T) -> bool {
    c := text_peek(i);

    if c == #char "{" {
        i.pos += 1;
        return text_read_message(i, v, #char "}");
    }

    if c == #char "<" {
        i.pos += 1;
        return text_read_message(i, v, #char ">");
    }

    return text_fail(i, .BAD_TEXT, "expected `{` or `<`");
}

// A singular, optional or repeated field, after its name.
text_get :: (i: *Text_In, value: *$T, $flags: Json_Flags, names: [] string, seen: *u64, bit: s64, key: string) -> bool {
    info :: #run type_info(T);

    #if #run json_is_optional(type_info(T)) {
        if !text_colon(i, true) return false;
        if !text_seen(i, seen, bit, key) return false;

        V :: type_of(value.value);
        item: V;

        if !text_read_item(i, *item, flags, names) return false;

        if value.has release_scalar(*i.pr, *value.value, json_scalar_kind(V));

        value.value = item;
        value.has = true;
    } else #if info.type == .ARRAY && (cast(*Type_Info_Array) info).array_type == .RESIZABLE {
        return text_get_list(i, value, flags, names);
    } else #if info.type == .POINTER {
        if !text_colon(i, false) return false;
        if !text_seen(i, seen, bit, key) return false;

        return text_read_item(i, value, flags, names);
    } else {
        if !text_colon(i, !text_is_message(T)) return false;
        if !text_seen(i, seen, bit, key) return false;

        item: T;

        if !text_read_item(i, *item, flags, names) return false;

        release_scalar(*i.pr, value, json_scalar_kind(T));
        value.* = item;
    }

    return true;
}

// The value of a repeated field: one element, or `[a, b]`.
text_get_list :: (i: *Text_In, values: *[..] $E, $flags: Json_Flags, names: [] string) -> bool {
    if !text_colon(i, !text_is_message(E)) return false;

    if text_peek(i) != #char "[" return text_read_element(i, values, flags, names);

    i.pos += 1;

    if text_peek(i) == #char "]" {
        i.pos += 1;
        return true;
    }

    while true {
        if !text_read_element(i, values, flags, names) {
            if i.error.kind != .NONE i.error.path = tprint("[%]%", values.count, ifx i.error.path.count then tprint(".%", i.error.path) else "");
            return false;
        }

        c := text_peek(i);

        i.pos += 1;

        if c == #char "]" return true;

        if c != #char "," {
            i.pos -= 1;
            return text_fail(i, .BAD_TEXT, "expected `,` or `]` in a list");
        }
    }

    return true;
}

text_read_element :: (i: *Text_In, values: *[..] $E, $flags: Json_Flags, names: [] string) -> bool {
    item: E;

    if !text_read_item(i, *item, flags, names) {
        #if type_info(E).type == .STRUCT release_entry(*i.pr, *item);
        return false;
    }

    append_decoded(*i.pr, values, item);

    return true;
}

// A member of a oneof; two members are a duplicate.
text_get_case :: (i: *Text_In, variant: *$V, member: *$M, $index: s64, seen: *u64, bit: s64, key: string, $flags: Json_Flags, names: [] string) -> bool {
    if !text_colon(i, !text_is_message(M)) return false;
    if !text_seen(i, seen, bit, key) return false;

    item: M;

    #if type_info(M).type == .POINTER if cast(s64) variant.which == index item = member.*;

    if !text_read_item(i, *item, flags, names) {
        #if type_info(M).type == .POINTER if cast(s64) variant.which != index && item {
            release_field(*i.pr, *item, .MESSAGE);
        }

        return false;
    }

    #if type_info(M).type == .POINTER {
        if cast(s64) variant.which == index {
            member.* = item;
            return true;
        }
    }

    release_oneof(*i.pr, variant);
    variant.which = cast(type_of(variant.which)) index;
    member.* = item;

    return true;
}

// A map field, after its name: one entry or a list of entries. E is the message's Entry_Codec
// and O its owner.
text_get_map :: (i: *Text_In, map: *$M, $E: Type, $O: Type, $flags: Json_Flags, names: [] string) -> bool {
    if !text_colon(i, false) return false;

    if text_peek(i) != #char "[" return text_read_entry(i, map, E, O, flags, names);

    i.pos += 1;

    if text_peek(i) == #char "]" {
        i.pos += 1;
        return true;
    }

    while true {
        if !text_read_entry(i, map, E, O, flags, names) return false;

        c := text_peek(i);

        i.pos += 1;

        if c == #char "]" return true;

        if c != #char "," {
            i.pos -= 1;
            return text_fail(i, .BAD_TEXT, "expected `,` or `]` in a list");
        }
    }

    return true;
}

text_read_entry :: (i: *Text_In, map: *$M, $E: Type, $O: Type, $flags: Json_Flags, names: [] string) -> bool {
    MODE :: #run json_map_mode(type_info(M));
    c := text_peek(i);
    closer: u8;

    if c == #char "{" closer = #char "}";
    else if c == #char "<" closer = #char ">";
    else return text_fail(i, .BAD_TEXT, "expected `{` or `<`");

    i.pos += 1;

    k: E.K;
    v: E.V = #run entry_default(E.V);
    have_key := false;
    have_value := false;

    // A message value belongs to the map once the entry is complete; a failure before that drops
    // it, and with it any map it holds, which decode storage doesn't.
    stored := false;

    #if type_info(E.V).type == .POINTER defer if !stored && v release_field(*i.pr, *v, .MESSAGE);

    while true {
        c = text_peek(i);

        if i.pos >= i.text.count return text_fail(i, .BAD_TEXT, "a map entry is missing its closing bracket");

        if c == closer {
            i.pos += 1;
            break;
        }

        start := i.pos;
        name, ok := text_read_ident(i);

        if !ok return false;

        if name == "key" {
            if have_key return text_fail_at(i, .DUPLICATE_FIELD, "`key` is specified more than once", start);
            have_key = true;
            if !text_colon(i, true) || !text_read_item(i, *k, 0, .[]) return text_path(i, "key");
        } else if name == "value" {
            if have_value return text_fail_at(i, .DUPLICATE_FIELD, "`value` is specified more than once", start);

            have_value = true;

            if !text_colon(i, !text_is_message(E.V)) || !text_read_item(i, *v, flags, names) return text_path(i, "value");
        } else return text_fail_at(i, .UNKNOWN_FIELD, tprint("a map entry has no field `%`", name), start);

        text_separator(i);
    }

    #if E.value_kind == .MESSAGE if !v v = new_message(*i.pr, type_of(v.*));

    stored = true;

    #if MODE == .ARRAY array_add(map, .{ k, v });
    else #if MODE == .CUSTOM O.proto_map_insert(map, k, v);
    else {
        #if MODE == .HASH_MAP p := proto_maps.find(map, k);
        else p := proto_tables.table_find_pointer(map, k);

        if p {
            release_field(*i.pr, p, E.value_kind);
            p.* = v;
        } else {
            #if MODE == .HASH_MAP proto_maps.insert(map, k, v);
            else proto_tables.table_set(map, k, v);
        }
    }

    return true;
}

// An extension's value, after its name. A message value is encoded into the extendee's unknown
// fields, so it must have its required fields.
text_get_extension :: (i: *Text_In, v: *$E, extension: Extension(E, $T, $kind), seen: *u64, bit: s64, key: string) -> bool {
    if !text_colon(i, kind != .MESSAGE && kind != .GROUP) return false;
    if !text_seen(i, seen, bit, key) return false;

    item: T;

    #if kind == .MESSAGE || kind == .GROUP defer release_entry(*i.pr, *item);
    else #if kind == .STRING || kind == .RAW_STRING || kind == .BYTES defer release_scalar(*i.pr, *item, kind);

    if !text_read_item(i, *item, json_extension_flags(kind), .[]) return false;

    error := set(v, extension, item);
    if error.kind == .NONE return true;

    return text_fail(i, .BAD_VALUE, "the extension's message doesn't encode");
}

text_get_extension :: (i: *Text_In, v: *$E, extension: Repeated_Extension(E, $T, $kind), seen: *u64, bit: s64, key: string) -> bool {
    if !text_colon(i, kind != .MESSAGE && kind != .GROUP) return false;

    if text_peek(i) != #char "[" return text_add_extension(i, v, extension);

    i.pos += 1;

    if text_peek(i) == #char "]" {
        i.pos += 1;
        return true;
    }

    while true {
        if !text_add_extension(i, v, extension) return false;

        c := text_peek(i);

        i.pos += 1;

        if c == #char "]" return true;

        if c != #char "," {
            i.pos -= 1;
            return text_fail(i, .BAD_TEXT, "expected `,` or `]` in a list");
        }
    }

    return true;
}

// Reads one element of a repeated extension and appends it.
text_add_extension :: (i: *Text_In, v: *$E, extension: Repeated_Extension(E, $T, $kind)) -> bool {
    item: T;

    #if kind == .MESSAGE || kind == .GROUP defer release_entry(*i.pr, *item);
    else #if kind == .STRING || kind == .RAW_STRING || kind == .BYTES defer release_scalar(*i.pr, *item, kind);

    if !text_read_item(i, *item, json_extension_flags(kind), .[]) return false;

    error := add(v, extension, item);
    if error.kind == .NONE return true;

    return text_fail(i, .BAD_VALUE, "the extension's message doesn't encode");
}

// An Any written `[url] { message }`: the message is read as the registered type and stored
// encoded.
text_read_any :: (i: *Text_In, v: *$T, url: string, at: s64, seen: *u64, url_bit: s64, value_bit: s64) -> bool {
    if !text_seen(i, seen, url_bit, "type_url") || !text_seen(i, seen, value_bit, "value") return false;

    type := text_find_type(*i.options, url);
    if !type return text_fail_at(i, .UNKNOWN_TYPE, tprint("`%` isn't in the registry", url), at);

    if !text_colon(i, false) return false;

    bytes: [] u8;
    if !type.run(null, null, i, .{}, url, *bytes) return false;

    release_scalar(*i.pr, *v.type_url, .STRING);
    release_scalar(*i.pr, *v.value, .BYTES);

    i.pr.pos = at;
    v.type_url = text_keep(i, cast([] u8) url);
    v.value = bytes;

    return true;
}

// Copies bytes into the decode storage.
text_keep :: (i: *Text_In, bytes: [] u8) -> string {
    if !bytes.count return "";

    stored := payload_bytes(*i.pr, bytes.count);

    memcpy(stored.data, bytes.data, bytes.count);

    return .{ stored.count, stored.data };
}

// ---- skipping ----

// The value of a field the message doesn't have, after its name: a scalar, a message, or a
// list of either.
text_skip_field :: (i: *Text_In) -> bool {
    colon := text_peek(i) == #char ":";

    if colon i.pos += 1;

    c := text_peek(i);

    if c == #char "[" {
        i.pos += 1;

        if text_peek(i) == #char "]" {
            i.pos += 1;
            return true;
        }

        while true {
            if !text_skip_value(i) return false;

            c = text_peek(i);
            i.pos += 1;

            if c == #char "]" return true;
            if c != #char "," return text_fail(i, .BAD_TEXT, "expected `,` or `]` in a list");
        }
    }

    if c == #char "{" || c == #char "<" return text_skip_value(i);
    if !colon return text_fail(i, .BAD_TEXT, "expected `:` after the field name");

    return text_skip_value(i);
}

text_skip_value :: (i: *Text_In) -> bool {
    c := text_peek(i);

    if c == #char "{" || c == #char "<" {
        closer: u8 = ifx c == #char "{" then #char "}" else #char ">";

        if i.depth > i.options.max_depth return text_fail(i, .TOO_DEEP, "messages are nested too deeply");

        i.depth += 1;
        defer i.depth -= 1;
        i.pos += 1;

        while true {
            c = text_peek(i);

            if i.pos >= i.text.count return text_fail(i, .BAD_TEXT, "a message is missing its closing bracket");

            if c == closer {
                i.pos += 1;
                return true;
            }

            ok: bool;

            if c == #char "[" _, ok = text_read_bracket(i);
            else _, ok = text_read_ident(i);

            if !ok return false;

            if !text_skip_field(i) return false;

            text_separator(i);
        }
    }

    if c == #char "\"" || c == #char "'" {
        _, ok := text_read_literals(i);
        return ok;
    }

    if c == #char "-" {
        i.pos += 1;
        c = text_peek(i);
    }

    if text_is_ident_start(c) {
        _, ok := text_read_ident(i);
        return ok;
    }

    if text_is_digit(c) || c == #char "." {
        text_read_number(i);
        return true;
    }

    return text_fail(i, .BAD_TEXT, "expected a value");
}

// ---- values ----

// One value of a field, element or map value, after any `:`.
text_read_item :: (i: *Text_In, out: *$T, $flags: Json_Flags, names: [] string) -> bool {
    info :: #run type_info(T);

    #if T == bool return text_read_bool(i, out);
    else #if T == s32 || T == s64 || T == u32 || T == u64 return text_read_integer(i, out);
    else #if T == float32 || T == float64 return text_read_float(i, out);
    else #if T == string {
        start := i.pos;
        bytes, ok := text_read_literals(i);

        if !ok return false;

        #if !(flags & .RAW) {
            if !Utf8.is_valid(bytes) return text_fail_at(i, .BAD_UTF8, "a string holds invalid UTF-8", start);
        }

        i.pr.pos = start;
        out.* = text_keep(i, bytes);

        return true;
    } else #if T == [] u8 {
        start := i.pos;
        bytes, ok := text_read_literals(i);

        if !ok return false;

        i.pr.pos = start;
        kept := text_keep(i, bytes);

        out.* = .{ kept.count, kept.data };

        return true;
    } else #if info.type == .ENUM return text_read_enum(i, out, flags, names);
    else #if info.type == .POINTER {
        if !out.* out.* = new_message(*i.pr, type_of(out.*.*));
        else absorb_child(*i.pr, out.*);

        return text_read_block(i, out.*);
    } else return text_read_block(i, out);
}

text_read_bool :: (i: *Text_In, out: *bool) -> bool {
    c := text_peek(i);

    if text_is_ident_start(c) {
        start := i.pos;
        name, ok := text_read_ident(i);

        if !ok return false;

        if name == "true" || name == "True" || name == "t" out.* = true;
        else if name == "false" || name == "False" || name == "f" out.* = false;
        else return text_fail_at(i, .BAD_VALUE, tprint("`%` isn't a bool", name), start);

        return true;
    }

    if text_is_digit(c) {
        start := i.pos;
        token := text_read_number(i);

        if token == "0" out.* = false;
        else if token == "1" out.* = true;
        else return text_fail_at(i, .BAD_VALUE, tprint("`%` isn't a bool", token), start);

        return true;
    }

    return text_fail(i, .BAD_TEXT, "expected a bool");
}

// A number's characters, after whitespace: digits, letters, `.`, and a sign right after an exponent.
text_read_number :: (i: *Text_In) -> string {
    text_skip(i);

    start := i.pos;
    hex := i.pos + 1 < i.text.count && i.text[i.pos] == #char "0" && (i.text[i.pos + 1] == #char "x" || i.text[i.pos + 1] == #char "X");

    while i.pos < i.text.count {
        c := i.text[i.pos];

        if text_is_digit(c) || text_is_letter(c) || c == #char "." {
            i.pos += 1;
        } else if (c == #char "+" || c == #char "-") && !hex && i.pos > start && (i.text[i.pos - 1] == #char "e" || i.text[i.pos - 1] == #char "E") {
            i.pos += 1;
        } else break;
    }

    return slice(i.text, start, i.pos - start);
}

// A sign, possibly followed by whitespace, then the first character of a value.
text_read_sign :: (i: *Text_In) -> bool {
    if text_peek(i) != #char "-" return false;

    i.pos += 1;
    text_skip(i);

    return true;
}

// A decimal, `0x` hexadecimal or leading-`0` octal integer's magnitude.
text_parse_integer :: (token: string) -> u64, bool {
    base: u64 = 10;
    first := 0;

    if token.count > 1 && token[0] == #char "0" {
        if token[1] == #char "x" || token[1] == #char "X" {
            base = 16;
            first = 2;

            if token.count == 2 return 0, false;
        } else {
            base = 8;
            first = 1;
        }
    }

    magnitude: u64;

    for k: first..token.count - 1 {
        digit := text_hex_value(token[k]);

        if digit < 0 || cast(u64) digit >= base return 0, false;
        if magnitude > (0xffff_ffff_ffff_ffff - cast(u64) digit) / base return 0, false;

        magnitude = magnitude * base + cast(u64) digit;
    }

    return magnitude, true;
}

text_read_integer :: (i: *Text_In, out: *$T) -> bool {
    negative := text_read_sign(i);
    start := i.pos;

    if !text_is_digit(text_peek(i)) return text_fail(i, .BAD_TEXT, "expected an integer");

    token := text_read_number(i);
    magnitude, ok := text_parse_integer(token);

    if !ok || !json_store_integer(negative, magnitude, out) return text_fail_at(i, .BAD_VALUE, tprint("`%` isn't a %", token, T), start);

    return true;
}

text_read_float :: (i: *Text_In, out: *$T) -> bool {
    negative := text_read_sign(i);
    start := i.pos;
    c := text_peek(i);

    if text_is_ident_start(c) {
        name, ok := text_read_ident(i);
        if !ok return false;

        if text_equal_ignoring_case(name, "nan") out.* = cast(T) float_default(false, true);
        else if text_equal_ignoring_case(name, "inf") || text_equal_ignoring_case(name, "infinity") out.* = cast(T) float_default(negative, false);
        else return text_fail_at(i, .BAD_VALUE, tprint("`%` isn't a number", name), start);

        return true;
    }

    if !text_is_digit(c) && c != #char "." return text_fail(i, .BAD_TEXT, "expected a number");

    token := text_read_number(i);
    normal, ok := text_float_token(token, negative);

    if !ok return text_fail_at(i, .BAD_VALUE, tprint("`%` isn't a %", token, T), start);

    sub: Json.Json_Reader;

    Json.json_reader_init(*sub, normal);
    defer Json.json_reader_free(*sub);

    #if T == float32 ok = Json.json_read_float32(*sub, out);
    else ok = Json.json_read_float64(*sub, out);

    // The only way a checked number fails is by being beyond the largest value.
    if !ok out.* = cast(T) float_default(negative, false);

    return true;
}

text_equal_ignoring_case :: (a: string, lower: string) -> bool {
    if a.count != lower.count return false;

    for a {
        c := it;
        if c >= #char "A" && c <= #char "Z" c += 32;
        if c != lower[it_index] return false;
    }

    return true;
}

// A decimal float literal (`1`, `.5`, `1.`, `1e5`, `1.5f`) as a JSON number, with the sign and
// without the suffix. Hexadecimal and octal spellings aren't floats.
text_float_token :: (token: string, negative: bool) -> string, bool {
    pos := 0;
    count := token.count;

    if count && (token[count - 1] == #char "f" || token[count - 1] == #char "F") && count > 1 && !(count > 2 && (token[1] == #char "x" || token[1] == #char "X")) count -= 1;

    int_start := pos;

    while pos < count && text_is_digit(token[pos]) pos += 1;

    int_end := pos;
    frac_start := pos;
    frac_end := pos;

    if pos < count && token[pos] == #char "." {
        pos += 1;
        frac_start = pos;

        while pos < count && text_is_digit(token[pos]) pos += 1;

        frac_end = pos;
    }

    if int_end == int_start && frac_end == frac_start return "", false;

    // A leading zero before more digits is octal, and `1f` is a float but `0x1` and `012` aren't.
    if int_end - int_start > 1 && token[int_start] == #char "0" return "", false;

    exponent_negative := false;
    exponent: s64;
    has_exponent := false;

    if pos < count && (token[pos] == #char "e" || token[pos] == #char "E") {
        has_exponent = true;
        pos += 1;

        if pos < count && (token[pos] == #char "+" || token[pos] == #char "-") {
            exponent_negative = token[pos] == #char "-";
            pos += 1;
        }

        digits := pos;

        while pos < count && text_is_digit(token[pos]) {
            if exponent < 1000000 exponent = exponent * 10 + token[pos] - #char "0";
            pos += 1;
        }

        if pos == digits return "", false;
    }

    if pos != count return "", false;

    b: String_Builder;
    b.allocator = temp;

    if negative append(*b, "-");

    if int_end > int_start append(*b, slice(token, int_start, int_end - int_start));
    else append(*b, "0");

    append(*b, ".");

    if frac_end > frac_start append(*b, slice(token, frac_start, frac_end - frac_start));
    else append(*b, "0");

    if has_exponent {
        append(*b, ifx exponent_negative then "e-" else "e+");
        print(*b, "%", min(exponent, 1000000));
    }

    return builder_to_string(*b,, temp), true;
}

text_read_enum :: (i: *Text_In, out: *$T, $flags: Json_Flags, names: [] string) -> bool {
    c := text_peek(i);
    start := i.pos;

    if text_is_ident_start(c) {
        name, ok := text_read_ident(i);
        if !ok return false;

        if enum_from_json_name(T, name, names, out) return true;

        return text_fail_at(i, .BAD_VALUE, tprint("unknown enum value `%`", name), start);
    }

    if c != #char "-" && !text_is_digit(c) return text_fail(i, .BAD_TEXT, "expected an enum name or number");

    number: s32;
    if !text_read_integer(i, *number) return false;

    #if flags & .CLOSED {
        if !enum_known(cast(T) number) return text_fail_at(i, .BAD_VALUE, tprint("unknown enum value %", number), start);
    }

    out.* = cast(T) number;

    return true;
}

// One or more adjacent string literals, concatenated and unescaped. A single literal with no
// escapes is a view of the input; anything else lives in temporary storage.
text_read_literals :: (i: *Text_In) -> [] u8, bool {
    c := text_peek(i);

    if c != #char "\"" && c != #char "'" return .{}, text_fail(i, .BAD_TEXT, "expected a string");

    b: String_Builder;
    b.allocator = temp;

    // Until a literal needs the builder, the text so far is the view.
    view: [] u8;
    have_view := false;
    in_builder := false;

    while true {
        c = text_peek(i);
        if c != #char "\"" && c != #char "'" break;

        quote := c;
        start := i.pos + 1;

        i.pos = start;

        while i.pos < i.text.count && i.text[i.pos] != quote && i.text[i.pos] != #char "\\" && i.text[i.pos] != #char "\n" && i.text[i.pos] != 0 i.pos += 1;

        plain := i.pos < i.text.count && i.text[i.pos] == quote;
        piece: [] u8 = .{ i.pos - start, i.text.data + start };

        if plain {
            i.pos += 1;

            if !have_view && !in_builder {
                view = piece;
                have_view = true;
                continue;
            }
        }

        if !in_builder {
            if have_view append(*b, string.{ view.count, view.data });
            in_builder = true;
        }

        append(*b, string.{ piece.count, piece.data });

        if !plain && !text_read_escaped(i, *b, quote) return .{}, false;
    }

    if !in_builder return view, true;

    return cast([] u8) builder_to_string(*b,, temp), true;
}

// The rest of a literal from a character that needs attention, up to and including its closing
// quote.
text_read_escaped :: (i: *Text_In, b: *String_Builder, quote: u8) -> bool {
    while true {
        if i.pos >= i.text.count return text_fail(i, .BAD_TEXT, "a string isn't closed");

        c := i.text[i.pos];

        if c == quote {
            i.pos += 1;
            return true;
        }

        if c == #char "\n" || c == 0 return text_fail(i, .BAD_TEXT, "a string isn't closed on its line");

        if c != #char "\\" {
            append(b, c);
            i.pos += 1;
            continue;
        }

        at := i.pos;

        i.pos += 1;

        if i.pos >= i.text.count return text_fail(i, .BAD_TEXT, "a string isn't closed");

        e := i.text[i.pos];

        if e == #char "n" append(b, #char "\n");
        else if e == #char "r" append(b, #char "\r");
        else if e == #char "t" append(b, #char "\t");
        else if e == #char "a" append(b, 7);
        else if e == #char "b" append(b, 8);
        else if e == #char "f" append(b, 12);
        else if e == #char "v" append(b, 11);
        else if e == #char "\\" || e == #char "'" || e == #char "\"" || e == #char "?" append(b, e);
        else if e >= #char "0" && e <= #char "7" {
            value: s64;
            count := 0;

            while count < 3 && i.pos < i.text.count && i.text[i.pos] >= #char "0" && i.text[i.pos] <= #char "7" {
                value = value * 8 + i.text[i.pos] - #char "0";
                i.pos += 1;
                count += 1;
            }

            if value > 255 return text_fail_at(i, .BAD_VALUE, "an octal escape is beyond a byte", at);

            append(b, cast(u8) value);
            continue;
        } else if e == #char "x" || e == #char "X" {
            i.pos += 1;

            value: s64;
            count := 0;

            while count < 2 && i.pos < i.text.count && text_hex_value(i.text[i.pos]) >= 0 {
                value = value * 16 + text_hex_value(i.text[i.pos]);
                i.pos += 1;
                count += 1;
            }

            if !count return text_fail_at(i, .BAD_VALUE, "a hex escape has no digits", at);

            append(b, cast(u8) value);
            continue;
        } else if e == #char "u" || e == #char "U" {
            digits := ifx e == #char "u" then 4 else 8;
            value: s64;

            i.pos += 1;

            for 1..digits {
                if i.pos >= i.text.count || text_hex_value(i.text[i.pos]) < 0 return text_fail_at(i, .BAD_VALUE, "a unicode escape needs its full digits", at);

                value = value * 16 + text_hex_value(i.text[i.pos]);
                i.pos += 1;
            }

            if value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff) return text_fail_at(i, .BAD_VALUE, "a unicode escape isn't a code point", at);

            text_append_utf8(b, value);
            continue;
        } else return text_fail_at(i, .BAD_TEXT, "unknown escape in a string", at);

        i.pos += 1;
    }

    return true;
}

text_append_utf8 :: (b: *String_Builder, code: s64) {
    if code < 0x80 append(b, cast(u8) code);
    else if code < 0x800 {
        append(b, cast(u8) (0xc0 | (code >> 6)));
        append(b, cast(u8) (0x80 | (code & 63)));
    } else if code < 0x10000 {
        append(b, cast(u8) (0xe0 | (code >> 12)));
        append(b, cast(u8) (0x80 | ((code >> 6) & 63)));
        append(b, cast(u8) (0x80 | (code & 63)));
    } else {
        append(b, cast(u8) (0xf0 | (code >> 18)));
        append(b, cast(u8) (0x80 | ((code >> 12) & 63)));
        append(b, cast(u8) (0x80 | ((code >> 6) & 63)));
        append(b, cast(u8) (0x80 | (code & 63)));
    }
}

// ---- compile time: the code for one message ----

text_writer_code :: (T: Type) -> string {
    plan := json_plan(T);
    b: String_Builder;
    kind := json_well_known_of(type_info(T));

    if kind == .ANY append(*b, "if text_put_any(o, first, v) return;\n");

    for plan {
        proto := json_jai_literal(it.proto, false,, temp);
        group := json_jai_literal(it.group, false,, temp);

        if it.oneof.count {
            forced := ifx it.flags == "0" then "Json_Flags.FORCE" else tprint("% | .FORCE", it.flags);
            print(*b, "if cast(s64) v.%.which == % text_put(o, first, *v.%, %, %, %, %);\n", it.oneof, it.index, it.access, proto, group, forced, it.names);
        } else if it.is_map {
            print(*b, "text_put_map(o, first, *v.%, %, %, %);\n", it.access, proto, it.flags, it.names);
        } else {
            print(*b, "text_put(o, first, *v.%, %, %, %, %);\n", it.access, proto, group, it.flags, it.names);
        }
    }

    extensions := json_extensions(T);

    if extensions.count {
        append(*b, "if unknown_fields(v).count {\n");
        for extensions print(*b, "text_put_extension(o, first, v, T.%1, #run json_extension_key(T.%1.name, false));\n", it);
        append(*b, "}\n");
    }

    append(*b, "if o.options.print_unknown_fields && unknown_fields(v).count text_put_unknown(o, first, unknown_fields(v), .[");

    for extensions {
        if it_index append(*b, ", ");
        print(*b, "T.%.number", it);
    }

    append(*b, "]);\n");

    return builder_to_string(*b);
}

text_reader_code :: (T: Type) -> string {
    plan, oneof_count := json_plan(T);
    extensions := json_extensions(T);
    kind := json_well_known_of(type_info(T));
    b: String_Builder;
    words := (plan.count + oneof_count + extensions.count + 63) / 64;

    if !words words = 1;

    print(*b, "if i.depth > i.options.max_depth return text_fail(i, .TOO_DEEP, \"messages are nested too deeply\");\ni.depth += 1;\ndefer i.depth -= 1;\nseen: [%] u64;\n", words);
    append(*b, "while true {\ntext_skip(i);\nif i.pos >= i.text.count {\nif closer == 0 return true;\nreturn text_fail(i, .BAD_TEXT, \"a message is missing its closing bracket\");\n}\n");
    append(*b, "c := i.text[i.pos];\nif closer != 0 && c == closer {\ni.pos += 1;\nreturn true;\n}\nfield := -1;\nstart := i.pos;\nkey: string;\nok := true;\n");

    // A bracketed name is an extension, or for an Any a type URL.
    append(*b, "if c == #char \"[\" {\nkey, ok = text_read_bracket(i);\nif !ok return false;\n");

    if kind == .ANY {
        type_url := -1;
        value := -1;

        for plan {
            if it.proto == "type_url" type_url = it_index;
            if it.proto == "value" value = it_index;
        }

        print(*b, "if find_index_from_left(key, #char \"/\") >= 0 {\nif !text_read_any(i, v, key, start, seen.data, %, %) return false;\ntext_separator(i);\ncontinue;\n}\n", type_url, value);
    }

    for extensions {
        bit := plan.count + oneof_count + it_index;
        print(*b, "if key == T.%1.name {\nif !text_get_extension(i, v, T.%1, seen.data, %2, key) return text_path(i, key);\ntext_separator(i);\ncontinue;\n}\n", it, bit);
    }

    append(*b, "if i.options.ignore_unknown_fields {\nif !text_skip_field(i) return false;\ntext_separator(i);\ncontinue;\n}\nreturn text_fail_at(i, .UNKNOWN_FIELD, tprint(\"no extension named `%`\", key), start);\n}\n");
    append(*b, "key, ok = text_read_field_name(i);\nif !ok return false;\n");

    // Match by length, then by text: the field's name, or a group's type name.
    lengths: [..] s64;

    for plan {
        if !array_find(lengths, it.proto.count) array_add(*lengths, it.proto.count);
        if it.group.count && !array_find(lengths, it.group.count) array_add(*lengths, it.group.count);
    }

    if plan.count {
        append(*b, "if key.count == {\n");

        for length: lengths {
            print(*b, "case %;\n", length);
            word := "if";

            for plan {
                if it.proto.count == length {
                    print(*b, "% key == % field = %;\n", word, json_jai_literal(it.proto, false,, temp), it_index);
                    word = "else if";
                }

                if it.group.count == length && it.group != it.proto {
                    print(*b, "% key == % field = %;\n", word, json_jai_literal(it.group, false,, temp), it_index);
                    word = "else if";
                }
            }
        }

        append(*b, "}\n");
    }

    reserved := false;

    for info: (cast(*Type_Info_Struct) type_info(T)).members if info.name == "proto_reserved_names" && info.flags & .CONSTANT reserved = true;

    append(*b, "if field < 0 {\n");

    if reserved append(*b, "handled := false;\nfor T.proto_reserved_names if it == key {\nhandled = true;\nbreak;\n}\nif handled {\nif !text_skip_field(i) return false;\ntext_separator(i);\ncontinue;\n}\n");

    append(*b, "if i.options.ignore_unknown_fields {\nif !text_skip_field(i) return false;\ntext_separator(i);\ncontinue;\n}\n");
    append(*b, "return text_fail_at(i, .UNKNOWN_FIELD, tprint(\"no field named `%`\", key), start);\n}\nif field == {\n");

    oneofs: [..] string;

    for plan {
        print(*b, "case %;\n", it_index);

        if it.oneof.count {
            bit := array_find_index(oneofs, it.oneof);

            if bit < 0 {
                array_add(*oneofs, it.oneof);
                bit = oneofs.count - 1;
            }

            print(*b, "ok = text_get_case(i, *v.%, *v.%, %, seen.data, %, key, %, %);\n", it.oneof, it.access, it.index, plan.count + bit, it.flags, it.names);
        } else if it.is_map {
            print(*b, "ok = text_get_map(i, *v.%, T.%, T, %, %);\n", it.access, it.entry, it.flags, it.names);
        } else {
            print(*b, "ok = text_get(i, *v.%, %, %, seen.data, %, key);\n", it.access, it.flags, it.names, it_index);
        }

        print(*b, "if !ok return text_path(i, %);\n", json_jai_literal(it.proto, false,, temp));
    }

    append(*b, "}\ntext_separator(i);\n}\nreturn true;\n");

    return builder_to_string(*b);
}
