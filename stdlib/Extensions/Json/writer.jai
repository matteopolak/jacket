// The run-time half of encoding: a writer over a String_Builder and the small procedures the
// generated encoders call. Internal except where module.jai exports it for `with=` handlers.

#scope_module

HEX_DIGITS :: "0123456789abcdef";
DIGIT_GROUP :: 10000;
GROUP_DIGITS :: 4;
MAX_U64_DIGITS :: 20;

// How many bytes of `text` starting at `at` form one well-formed UTF-8 sequence, or 0.
utf8_sequence_length :: inline (text: string, at: int) -> int {
    _, size := Text.decode(text, at);

    return size;
}

#scope_module

// Output without per-piece checks. `builder_reserve` returns a pointer to `n` writable bytes at
// the end of the builder (null when the builder cannot give that many in one piece, in which case
// the caller uses plain `append`); the caller writes at most `n` of them and then calls
// `builder_commit` with the number it wrote. This replaces the generic append's initialisation
// test, copy loop and segment loop for the short pieces a JSON document is made of.
builder_reserve :: inline (builder: *String_Builder, n: s64) -> *u8 {
    if builder.initialized {
        segment := get_current_buffer(builder);

        if segment.allocated - segment.count >= n return get_buffer_data(segment) + segment.count;
    }

    return builder_reserve_slow(builder, n);
}

builder_reserve_slow :: (builder: *String_Builder, n: s64) -> *u8 {
    available := ensure_contiguous_space_and_return_available_range(builder, n);

    if available.count < n return null;

    return available.data;
}

builder_commit :: inline (builder: *String_Builder, n: s64) {
    get_current_buffer(builder).count += n;
}

// Copies `n` bytes (not overlapping): runs up to 32 bytes with overlapping word moves, longer ones with memcpy.
copy_bytes :: inline (destination: *u8, source: *u8, n: s64) {
    if n >= 8 {
        if n <= 16 {
            head := (cast(*u64) source).*;
            tail := (cast(*u64) (source + n - 8)).*;

            (cast(*u64) destination).* = head;
            (cast(*u64) (destination + n - 8)).* = tail;
        } else if n <= 32 {
            head0 := (cast(*u64) source).*;
            head1 := (cast(*u64) (source + 8)).*;
            tail0 := (cast(*u64) (source + n - 16)).*;
            tail1 := (cast(*u64) (source + n - 8)).*;

            (cast(*u64) destination).* = head0;
            (cast(*u64) (destination + 8)).* = head1;
            (cast(*u64) (destination + n - 16)).* = tail0;
            (cast(*u64) (destination + n - 8)).* = tail1;
        } else {
            memcpy(destination, source, n);
        }
    } else if n >= 4 {
        head := (cast(*u32) source).*;
        tail := (cast(*u32) (source + n - 4)).*;

        (cast(*u32) destination).* = head;
        (cast(*u32) (destination + n - 4)).* = tail;
    } else if n >= 2 {
        head := (cast(*u16) source).*;
        tail := (cast(*u16) (source + n - 2)).*;

        (cast(*u16) destination).* = head;
        (cast(*u16) (destination + n - 2)).* = tail;
    } else if n == 1 {
        destination.* = source.*;
    }
}

// Appends a short piece of text, as `append` would.
put :: inline (builder: *String_Builder, text: string) {
    out := builder_reserve(builder, text.count);

    if out {
        copy_bytes(out, text.data, text.count);
        builder_commit(builder, text.count);
    } else {
        append(builder, text);
    }
}

put :: inline (builder: *String_Builder, byte: u8) {
    out := builder_reserve(builder, 1);

    if out {
        out.* = byte;
        builder_commit(builder, 1);
    } else {
        append(builder, byte);
    }
}

#scope_export

// Appends `text` as a JSON string with its quotes. Control characters, quotes and backslashes
// are escaped; bytes that are not valid UTF-8 become U+FFFD so the output is always valid JSON.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append_json_string(*builder, "say \"hi\"\n");
// assert(builder_to_string(*builder,, temp) == "\"say \\\"hi\\\"\\n\"");
// ```
append_json_string :: (builder: *String_Builder, text: string) #no_abc {
    // The opening quote is written when the first piece is (a string that needs no escaping,
    // the common case, is then one reservation: quote, bytes, quote).
    opened := false;
    start := 0;
    i := 0;
    scalar_until := 0;

    while i < text.count {
        if VECTOR_SCANS && i >= scalar_until {
            // Sixteen bytes at a time while none needs attention: below 0x20, a quote, a
            // backslash, or 0x80 and up (which may or may not be valid UTF-8). After a byte
            // of 0x80 or more the next sixteen bytes are handled one by one, since text with
            // many such bytes does not repay the vector tests.
            while i + 16 <= text.count {
                chunk := load(u8x16, text.data + i);
                special := to_bits(lt(chunk, 0x20) | eq(chunk, #char "\"") | eq(chunk, #char "\\"));
                high := to_bits(ge(chunk, 0x80));

                if (special | high) == 0 {
                    i += 16;

                    continue;
                }

                i += trailing_zeros(special | high);

                if high != 0 && trailing_zeros(high) < trailing_zeros(special) scalar_until = i + 16;

                break;
            }

            if i >= text.count break;
        }

        c := text[i];
        replacement := false;
        step := 1;

        if c >= 0x20 && c != #char "\"" && c != #char "\\" {
            if c < 0x80 {
                i += 1;

                continue;
            }

            step = utf8_sequence_length(text, i);

            if step > 0 {
                i += step;

                continue;
            }

            step = 1;
            replacement = true;
        }

        if !opened {
            put(builder, #char "\"");
            opened = true;
        }

        if i > start append(builder, slice(text, start, i - start));

        if replacement {
            append(builder, cast(u8) 0xef);
            append(builder, cast(u8) 0xbf);
            append(builder, cast(u8) 0xbd);
        } else if c == #char "\"" {
            append(builder, "\\\"");
        } else if c == #char "\\" {
            append(builder, "\\\\");
        } else if c == #char "\n" {
            append(builder, "\\n");
        } else if c == #char "\r" {
            append(builder, "\\r");
        } else if c == #char "\t" {
            append(builder, "\\t");
        } else if c == 8 {
            append(builder, "\\b");
        } else if c == FORM_FEED {
            append(builder, "\\f");
        } else {
            append(builder, "\\u00");
            append(builder, HEX_DIGITS[c >> 4]);
            append(builder, HEX_DIGITS[c & 15]);
        }

        i += step;
        start = i;
    }

    if !opened {
        // Nothing needed escaping.
        out := builder_reserve(builder, text.count + 2);

        if out {
            out[0] = #char "\"";
            copy_bytes(out + 1, text.data, text.count);
            out[text.count + 1] = #char "\"";
            builder_commit(builder, text.count + 2);

            return;
        }

        put(builder, #char "\"");
    }

    if text.count > start append(builder, slice(text, start, text.count - start));

    put(builder, #char "\"");
}

#scope_module

#scope_export

// Where an encoder writes: the builder, whether to indent, and the nesting depth. Set `builder`
// (and `pretty`) and pass it to [json_encode].
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_string(*w, "ok");
// assert(builder_to_string(*builder,, temp) == "\"ok\"");
// ```
Json_Writer :: struct {
    builder: *String_Builder;
    pretty: bool;
    depth: int;
    chain: *Json_Link; // the pointers, views and tables followed to reach the value being written
    cyclic: bool; // a value that reaches itself was found
    after_cycle: s32; // pointers, views and tables followed since then
    tree: bool; // building a `Json_Value` instead of text (see `to_json_value`)
    root: Json_Value; // in a tree, the finished value
    frames: *Inline_Stack(Build_Frame, BUILD_INLINE_FRAMES); // in a tree, the arrays and objects being built (kept by `to_json_value`, so a text writer stays small)
}

#scope_module

// One pointer, view or table being written. Each lives in the frame that follows it.
Json_Link :: struct {
    address: *void;
    type: Type;
    count: s64; // a view's elements: a shorter view of the same memory is another value
    above: *Json_Link;
    mark: *Json_Link; // the link at the highest power of two depth so far
    depth: s64;
}

// A value that reaches itself is followed forever unless stopped. Down a chain that does not end, the values repeat
// with some period, so comparing each link with one marked ancestor, moved at every power of two, finds it (Brent's
// method) at a constant cost per link, however long a list is. Once one is found, every link is compared with all
// those above it, so that each way back is cut where it closes. Densely linked values have more ways through them
// than can be written; `JSON_AFTER_CYCLE_LIMIT` ends those.
JSON_AFTER_CYCLE_LIMIT :: 100000;

// Returns true to follow `link`, after which the caller passes it to `json_unfollow`; or writes `null` and returns false.
json_follow :: (w: *Json_Writer, link: *Json_Link) -> bool {
    same :: (a: *Json_Link, b: *Json_Link) -> bool {
        return a.address == b.address && a.type == b.type && a.count == b.count;
    }

    above := w.chain;

    link.above = above;
    link.depth = ifx above then above.depth + 1 else 1;

    if w.cyclic {
        stop := w.after_cycle >= JSON_AFTER_CYCLE_LIMIT;
        ancestor := above;

        while ancestor && !stop {
            stop = same(ancestor, link);
            ancestor = ancestor.above;
        }

        if stop {
            json_write_null(w);
            return false;
        }

        w.after_cycle += 1;
    } else if above && same(above.mark, link) {
        w.cyclic = true;
        log_error("Extensions/Json: a value of type % reaches itself; null is written where it does", link.type);
        json_write_null(w);

        return false;
    }

    link.mark = ifx (link.depth & (link.depth - 1)) == 0 then link else above.mark;
    w.chain = link;

    return true;
}

json_unfollow :: (w: *Json_Writer, link: *Json_Link) {
    w.chain = link.above;
}

// An array or object being built in a tree, and the key of the member whose value comes next.
Build_Frame :: struct {
    value: Json_Value;
    key: string;
}

// How many frames a tree writer keeps inline. Documents nest a few levels, so encoding one
// allocates no frames; deeper ones spill to the heap.
BUILD_INLINE_FRAMES :: 16;

// The tree builder's half of the writer: each value the encoder writes becomes a `Json_Value`
// that is added to the array or object being built, or is the root.
tree_put :: (w: *Json_Writer, value: Json_Value) {
    if !w.frames.count {
        w.root = value;

        return;
    }

    frame := stack_top(w.frames);

    if frame.value.kind == .ARRAY {
        array_add(*frame.value.items, value);

        return;
    }

    member: Json_Member;

    member.key = frame.key;
    member.value = value;
    frame.key = "";
    array_add(*frame.value.members, member);
}

tree_begin :: (w: *Json_Writer, kind: Json_Kind) {
    frame: Build_Frame;

    frame.value.kind = kind;

    stack_push(w.frames, frame);
    w.depth += 1;
}

tree_end :: (w: *Json_Writer) {
    w.depth -= 1;

    frame := stack_pop(w.frames);

    tree_put(w, frame.value);
}

tree_set_key :: (w: *Json_Writer, key: string) {
    stack_top(w.frames).key = key;
}

// An owned copy of `text` as the encoder writes it: bytes that are not valid UTF-8 become U+FFFD.
tree_text :: (text: string) -> string {
    if !text.count return "";

    i := 0;

    while i < text.count {
        if text[i] < 0x80 {
            i += 1;

            continue;
        }

        step := utf8_sequence_length(text, i);

        if step == 0 break;

        i += step;
    }

    if i >= text.count return copy_string(text);

    builder: String_Builder;

    i = 0;

    while i < text.count {
        step := 1;

        if text[i] >= 0x80 step = utf8_sequence_length(text, i);

        if step == 0 {
            append(*builder, cast(u8) 0xef);
            append(*builder, cast(u8) 0xbf);
            append(*builder, cast(u8) 0xbd);
            step = 1;
        } else {
            append(*builder, slice(text, i, step));
        }

        i += step;
    }

    return builder_to_string(*builder);
}

// An owned copy of the string a quoted JSON literal spells, for the literals the generated
// encoders write (enum names, tags, keys).
tree_literal :: (quoted: string) -> string {
    if find_index_from_left(quoted, #char "\\") < 0 {
        if quoted.count <= 2 return "";

        return copy_string(slice(quoted, 1, quoted.count - 2));
    }

    r: Json_Reader;

    reader_init(*r, quoted, .{});
    defer reader_free(*r);

    text, ok := json_read_string(*r);

    if !ok {

        return "";
    }

    return text;
}

// The value raw text spells, read as `from_json` reads it, with no limit on nesting that the text
// itself does not set.
tree_raw :: (w: *Json_Writer, text: string) {
    r: Json_Reader;

    reader_init(*r, text, .{ max_depth = text.count });
    defer reader_free(*r);

    value: Json_Value;

    if json_read_value(*r, *value) {
        skip_whitespace(*r);

        if r.pos == r.text.count {
            tree_put(w, value);

            return;
        }
    }

    free_json(*value);
    log_error("Extensions/Json: json_write_raw was given text that is not one JSON value; null is written there");
    tree_put(w, json_null());
}

// A deep copy, owned by context.allocator.
tree_copy :: (value: *Json_Value) -> Json_Value {
    result: Json_Value;

    result.kind = value.kind;
    result.boolean = value.boolean;

    if value.kind == .STRING || value.kind == .NUMBER {
        if value.text.count result.text = copy_string(value.text);
    }

    for *item: value.items array_add(*result.items, tree_copy(item));

    for *member: value.members {
        copy: Json_Member;

        if member.key.count copy.key = copy_string(member.key);

        copy.value = tree_copy(*member.value);
        array_add(*result.members, copy);
    }

    return result;
}

tree_float :: (w: *Json_Writer, text: string) {
    if text == "null" {
        free(text);
        tree_put(w, json_null());

        return;
    }

    value: Json_Value;

    value.kind = .NUMBER;
    value.text = text;
    tree_put(w, value);
}

#scope_module

write_newline :: (w: *Json_Writer) {
    put(w.builder, #char "\n");

    for 1..w.depth put(w.builder, "  ");
}

DIGIT_PAIRS :: "00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";

// The decimal digits of `value`, ending just before `end`; returns where they start.
write_digits_backward :: inline (end: *u8, value: u64) -> *u8 {
    at := end;
    rest := value;

    // Two digits per step. DIGIT_PAIRS holds 200 bytes and `rest % 100` is below 100, so
    // `2 * pair + 1` is at most 199.
    while rest >= 100 {
        pair := cast(s64) (rest % 100);

        rest /= 100;
        at -= 2;
        at[0] = DIGIT_PAIRS.data[2 * pair];
        at[1] = DIGIT_PAIRS.data[2 * pair + 1];
    }

    if rest >= 10 {
        at -= 2;
        at[0] = DIGIT_PAIRS.data[2 * cast(s64) rest];
        at[1] = DIGIT_PAIRS.data[2 * cast(s64) rest + 1];
    } else {
        at -= 1;
        at[0] = cast,no_check(u8) rest + #char "0";
    }

    return at;
}

// How many decimal digits `value` has.
count_digits :: inline (value: u64) -> s64 {
    digits := 1;
    rest := value;

    while rest >= DIGIT_GROUP {
        rest /= DIGIT_GROUP;
        digits += GROUP_DIGITS;
    }

    if rest >= 1000 return digits + 3;
    if rest >= 100 return digits + 2;
    if rest >= 10 return digits + 1;

    return digits;
}

#scope_export

// Writes `null`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_null(*w);
// assert(builder_to_string(*builder,, temp) == "null");
// ```
json_write_null :: inline (w: *Json_Writer) {
    if w.tree {
        tree_put(w, json_null());

        return;
    }

    put(w.builder, "null");
}

// Writes `true` or `false`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_bool(*w, true);
// assert(builder_to_string(*builder,, temp) == "true");
// ```
json_write_bool :: inline (w: *Json_Writer, value: bool) {
    if w.tree {
        tree_put(w, json_bool(value));

        return;
    }

    put(w.builder, ifx value then "true" else "false");
}

// Writes an unsigned integer.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_uint(*w, 18446744073709551615);
// assert(builder_to_string(*builder,, temp) == "18446744073709551615");
// ```
json_write_uint :: (w: *Json_Writer, value: u64) {
    if w.tree {
        tree_put(w, json_uint(value));

        return;
    }

    out := builder_reserve(w.builder, MAX_U64_DIGITS);

    if !out {
        buffer: [MAX_U64_DIGITS] u8 = ---;
        start := write_digits_backward(buffer.data + MAX_U64_DIGITS, value);

        append(w.builder, start, buffer.data + MAX_U64_DIGITS - start);

        return;
    }

    digits := count_digits(value);

    write_digits_backward(out + digits, value);
    builder_commit(w.builder, digits);
}

// Writes a signed integer.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_int(*w, -42);
// assert(builder_to_string(*builder,, temp) == "-42");
// ```
json_write_int :: (w: *Json_Writer, value: s64) {
    if w.tree {
        tree_put(w, json_int(value));

        return;
    }

    if value >= 0 {
        json_write_uint(w, cast(u64) value);

        return;
    }

    magnitude := (~(cast,no_check(u64) value)) + 1;
    out := builder_reserve(w.builder, 21);

    if !out {
        put(w.builder, #char "-");
        json_write_uint(w, magnitude);

        return;
    }

    digits := count_digits(magnitude);

    out.* = #char "-";
    write_digits_backward(out + 1 + digits, magnitude);
    builder_commit(w.builder, digits + 1);
}

// Writes a float64; NaN and infinities have no JSON spelling and are written as `null`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_float64(*w, 1.5);
// assert(builder_to_string(*builder,, temp) == "1.5");
// ```
json_write_float64 :: (w: *Json_Writer, value: float64) {
    if w.tree {
        tree_put(w, json_float(value));

        return;
    }

    append_float64(w.builder, value);
}

// Writes a float32, like [json_write_float64].
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_float32(*w, 0.25);
// assert(builder_to_string(*builder,, temp) == "0.25");
// ```
json_write_float32 :: (w: *Json_Writer, value: float32) {
    if w.tree {
        builder: String_Builder;

        append_float32(*builder, value);
        tree_float(w, builder_to_string(*builder));

        return;
    }

    append_float32(w.builder, value);
}

// Writes a quoted, escaped string.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_string(*w, "a\tb");
// assert(builder_to_string(*builder,, temp) == "\"a\\tb\"");
// ```
json_write_string :: (w: *Json_Writer, value: string) {
    if w.tree {
        copy: Json_Value;

        copy.kind = .STRING;
        copy.text = tree_text(value);
        tree_put(w, copy);

        return;
    }

    append_json_string(w.builder, value);
}

// Appends text that is already JSON, as is. In a tree (`to_json_value`) the text becomes the value
// it spells; text that is not exactly one value becomes `null`, and an error is logged.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_write_raw(*w, "{\"already\":true}");
// assert(builder_to_string(*builder,, temp) == "{\"already\":true}");
// ```
json_write_raw :: (w: *Json_Writer, text: string) {
    if w.tree {
        tree_raw(w, text);

        return;
    }

    put(w.builder, text);
}

// `{`. Pair it with json_end_object and put a json_key before each member.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_object(*w);
// first := true;
// json_key_dynamic(*w, *first, "id");
// json_write_int(*w, 7);
// json_end_object(*w, first);
// assert(builder_to_string(*builder,, temp) == "{\"id\":7}");
// ```
json_begin_object :: inline (w: *Json_Writer) {
    if w.tree {
        tree_begin(w, .OBJECT);

        return;
    }

    put(w.builder, #char "{");
    w.depth += 1;
}

// `}`, on a line of its own when pretty-printing. `empty` is true when no member was written.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_object(*w);
// json_end_object(*w, true);
// assert(builder_to_string(*builder,, temp) == "{}");
// ```
json_end_object :: (w: *Json_Writer, empty: bool) {
    if w.tree {
        tree_end(w);

        return;
    }

    w.depth -= 1;

    if w.pretty && !empty write_newline(w);

    put(w.builder, #char "}");
}

// `[`. Pair it with [json_end_array] and call [json_item] before each element.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_array(*w);
// first := true;
// for 1..3 {
//     json_item(*w, *first);
//     json_write_int(*w, it);
// }
// json_end_array(*w, first);
// assert(builder_to_string(*builder,, temp) == "[1,2,3]");
// ```
json_begin_array :: inline (w: *Json_Writer) {
    if w.tree {
        tree_begin(w, .ARRAY);

        return;
    }

    put(w.builder, #char "[");
    w.depth += 1;
}

// `]`, on a line of its own when pretty-printing. `empty` is true when no element was written.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_array(*w);
// json_end_array(*w, true);
// assert(builder_to_string(*builder,, temp) == "[]");
// ```
json_end_array :: (w: *Json_Writer, empty: bool) {
    if w.tree {
        tree_end(w);

        return;
    }

    w.depth -= 1;

    if w.pretty && !empty write_newline(w);

    put(w.builder, #char "]");
}

// Starts a member: the separator, then the key. `quoted_key` is the key with its quotes and
// escapes already applied (the generated code does that at compile time).
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_object(*w);
// first := true;
// json_key(*w, *first, "\"id\"");
// json_write_int(*w, 1);
// json_key(*w, *first, "\"ok\"");
// json_write_bool(*w, true);
// json_end_object(*w, first);
// assert(builder_to_string(*builder,, temp) == "{\"id\":1,\"ok\":true}");
// ```
json_key :: (w: *Json_Writer, first: *bool, quoted_key: string) {
    if w.tree {
        first.* = false;
        tree_set_key(w, tree_literal(quoted_key));

        return;
    }

    if !first.* put(w.builder, #char ",");

    first.* = false;

    if w.pretty write_newline(w);

    put(w.builder, quoted_key);
    put(w.builder, ifx w.pretty then ": " else ":");
}

// json_key with the compact forms prebuilt at compile time: `first_form` is `"key":` and
// `next_form` is `,"key":`, so compact output costs one append.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_object(*w);
// first := true;
// json_key_fixed(*w, *first, "\"id\"", "\"id\":", ",\"id\":");
// json_write_int(*w, 1);
// json_end_object(*w, first);
// assert(builder_to_string(*builder,, temp) == "{\"id\":1}");
// ```
json_key_fixed :: inline (w: *Json_Writer, first: *bool, quoted_key: string, first_form: string, next_form: string) {
    if w.tree {
        first.* = false;
        tree_set_key(w, tree_literal(quoted_key));

        return;
    }

    if w.pretty {
        json_key(w, first, quoted_key);

        return;
    }

    put(w.builder, ifx first.* then first_form else next_form);

    first.* = false;
}

// A member whose key is only known at run time (a Hash_Table's).
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_object(*w);
// first := true;
// json_key_dynamic(*w, *first, "id");
// json_write_int(*w, 7);
// json_end_object(*w, first);
// assert(builder_to_string(*builder,, temp) == "{\"id\":7}");
// ```
json_key_dynamic :: (w: *Json_Writer, first: *bool, key: string) {
    if w.tree {
        first.* = false;
        tree_set_key(w, tree_text(key));

        return;
    }

    if !first.* put(w.builder, #char ",");

    first.* = false;

    if w.pretty write_newline(w);

    append_json_string(w.builder, key);
    put(w.builder, ifx w.pretty then ": " else ":");
}

// Starts an array element.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// json_begin_array(*w);
// first := true;
// for 1..3 {
//     json_item(*w, *first);
//     json_write_int(*w, it);
// }
// json_end_array(*w, first);
// assert(builder_to_string(*builder,, temp) == "[1,2,3]");
// ```
json_item :: inline (w: *Json_Writer, first: *bool) {
    if w.tree {
        first.* = false;

        return;
    }

    if !first.* put(w.builder, #char ",");

    first.* = false;

    if w.pretty write_newline(w);
}

// Writes a [Json_Value].
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// w: Json_Writer;
// w.builder = *builder;
// value, _ := from_json(Json_Value, "{\"a\": [1, null]}");
// defer free_json(*value);
// json_write_value(*w, *value);
// assert(builder_to_string(*builder,, temp) == "{\"a\":[1,null]}");
// ```
json_write_value :: (w: *Json_Writer, value: *Json_Value) {
    if w.tree {
        tree_put(w, tree_copy(value));

        return;
    }

    if value.kind == {
        case .NULL;
            json_write_null(w);
        case .BOOL;
            json_write_bool(w, value.boolean);
        case .NUMBER;
            put(w.builder, value.text);
        case .STRING;
            json_write_string(w, value.text);
        case .ARRAY;
            link := Json_Link.{ address = value.items.data, type = Json_Value, count = value.items.count };

            if !json_follow(w, *link) return;

            defer json_unfollow(w, *link);

            json_begin_array(w);

            first := true;

            for *item: value.items {
                json_item(w, *first);
                json_write_value(w, item);
            }

            json_end_array(w, first);
        case .OBJECT;
            link := Json_Link.{ address = value.members.data, type = Json_Value, count = value.members.count };

            if !json_follow(w, *link) return;

            defer json_unfollow(w, *link);

            json_begin_object(w);

            first := true;

            for *member: value.members {
                json_key_dynamic(w, *first, member.key);
                json_write_value(w, *member.value);
            }

            json_end_object(w, first);
    }
}
