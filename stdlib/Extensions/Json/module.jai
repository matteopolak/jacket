// JSON to and from your own types. [to_json] encodes a value and [from_json] decodes text into a
// type; both are generated from the type at compile time. When the shape is not known, decode
// into a [Json_Value] instead. Behaviour per field is set with `@Json(...)` notes.
//
// ```jai
// #import "Extensions/Json";
//
// User :: struct @Json(rename_all="camelCase") {
//     id: int;
//     display_name: string; // "displayName"
//     email: string; @Json(skip_serializing_if="empty")
//     tags: [..] string;
// }
//
// ada := User.{ id = 7, display_name = "Ada" };
// text := to_json(ada); // pretty: to_json(ada, pretty = true)
// user, error := from_json(User, text); // error.kind == .NONE on success
// value, value_error := from_json(Json_Value, text); // when the shape is unknown
// free_json(*user); // also for a Json_Value; a Json_Error owns nothing
// ```
//
// Credits: the attribute names and the encoding rules are modelled on serde and serde_json
// (MIT OR Apache-2.0, https://github.com/serde-rs/json).

// Why decoding failed.
//
// ```jai
// _, wrong_type := from_json(s64, "\"x\"");
// assert(wrong_type.kind == .TYPE);
// _, too_big := from_json(u8, "300");
// assert(too_big.kind == .OUT_OF_RANGE);
// ```
Json_Error_Kind :: enum u8 {
    NONE;
    SYNTAX; // not JSON
    TYPE; // valid JSON of the wrong shape: a string where a number belongs
    OUT_OF_RANGE; // a number that does not fit its type
    INVALID_VALUE; // an enum name or value the type does not have
    MISSING_FIELD;
    UNKNOWN_FIELD; // with deny_unknown_fields
    DUPLICATE_FIELD;
    LIMIT; // too deep, or too large
    READ; // the source of a stream failed before the document ended
    UNKNOWN_VARIANT; // a tag that names none of a Variant's cases
}

// Why decoding failed and where. `path` names the value inside the document (`tags[2]`,
// `address.zip`); `line` and `column` count from 1, the column in characters. An error owns
// nothing: `message` and `path` live in temporary storage until it is next reset, so there is
// nothing to free.
//
// ```jai
// _, error := from_json([] s64, "[1, 2");
// assert(error.kind == .SYNTAX && error.line == 1);
// ```
Json_Error :: struct {
    kind: Json_Error_Kind;
    message: string;
    offset: int; // byte offset in the text
    line: int;
    column: int;
    path: string;
}

// What a repeated key in an object does; see [Json_Options].
//
// ```jai
// Point :: struct {
//     x: int;
// }
//
// _, strict := from_json(Point, "{\"x\": 1, \"x\": 2}");
// assert(strict.kind == .DUPLICATE_FIELD);
//
// point, error := from_json(Point, "{\"x\": 1, \"x\": 2}", .{ duplicate_keys = .LAST });
// assert(error.kind == .NONE && point.x == 2);
// ```
Json_Duplicate_Keys :: enum u8 {
    ERROR; // a repeated key in an object is a .DUPLICATE_FIELD error
    LAST; // the last one wins (what Postgres jsonb keeps); the earlier value is released
}

// Limits and strictness for [from_json].
//
// ```jai
// Point :: struct {
//     x: int;
//     y: int;
// }
//
// options: Json_Options;
// options.deny_unknown_fields = true;
// _, error := from_json(Point, "{\"x\": 1, \"y\": 2, \"z\": 3}", options);
// assert(error.kind == .UNKNOWN_FIELD);
// ```
Json_Options :: struct {
    max_depth := 256; // nesting of arrays and objects
    max_size := 1 << 30; // bytes of text

    // Every struct denies unknown keys, as if it had `@Json(deny_unknown_fields)`. A struct's own
    // note still denies when this is false.
    deny_unknown_fields := false;

    // A missing field that is not optional keeps its declared initializer instead of failing
    // with .MISSING_FIELD.
    missing_fields_default := false;

    // What a repeated key in an object does. A Hash_Table already keeps the last value.
    duplicate_keys := Json_Duplicate_Keys.ERROR;

    // Strings without escapes (and the keys and numbers of a Json_Value) are slices of the input
    // text instead of copies; strings with escapes are still allocated from context.allocator.
    // The input must outlive the result, and the result must never be released with free
    // (nor may a failed decode free through a heap allocator): decode with context.allocator
    // set to an arena or `temp`, whose free does nothing, and reset that instead. Ignored by the
    // streaming from_json and by from_query/from_param, whose text does not outlive the call.
    borrow := false;

    // The scanning paths; `.AUTO` unless a test or benchmark compares them.
    scan := Json_Scan.AUTO;
}

// A field that distinguishes a key that is missing, a `null` and a value. As a struct member a
// missing key leaves `.MISSING` (never a missing-field error), `null` gives `.NULL` and any other
// value decodes into `value` and gives `.SET`. Encoding omits the key for `.MISSING`, writes
// `null` for `.NULL` and the value for `.SET`. Outside a struct member (the document, an array
// element) `.MISSING` encodes as `null`. free releases `value` when it is `.SET`.
//
// ```jai
// Patch :: struct {
//     nickname: Json_Field(string);
// }
//
// patch, _ := from_json(Patch, "{\"nickname\": null}");
// assert(patch.nickname.state == .NULL);
// ```
Json_Presence :: enum u8 {
    MISSING;
    NULL;
    SET;
}

// A member type for a field that may be absent: it holds a [Json_Presence] and the value.
//
// ```jai
// Patch :: struct {
//     name: Json_Field(string);
// }
//
// missing, _ := from_json(Patch, "{}");
// assert(missing.name.state == .MISSING);
//
// cleared, _ := from_json(Patch, "{\"name\": null}");
// assert(cleared.name.state == .NULL);
//
// renamed, _ := from_json(Patch, "{\"name\": \"Ada\"}");
// assert(renamed.name.state == .SET && renamed.name.value == "Ada");
// free_json(*renamed);
// ```
Json_Field :: struct(T: Type) {
    state: Json_Presence;
    value: T;
}

// Which scanning paths decoding takes. All of them give the same result for every text.
//
// ```jai
// numbers, error := from_json([] s64, "[1, 2, 3]", .{ scan = .SCALAR });
// assert(error.kind == .NONE && numbers.count == 3);
// free_json(*numbers);
// ```
Json_Scan :: enum u8 {
    AUTO; // vector string scans, and a structural index for texts of 256 bytes and more
    SCALAR; // byte-at-a-time scans, no index
    VECTOR; // vector string scans, no index
    INDEXED; // vector string scans and an index for every text, however short
}

// How the structural index fared since the program began.
//
// ```jai
// before := index_stats().parsed;
// numbers, _ := from_json([] s64, "[1, 2, 3]", .{ scan = .INDEXED });
// defer free_json(*numbers);
// assert(index_stats().parsed >= before);
// ```
Json_Index_Stats :: struct {
    parsed: int; // texts decoded with an index
    unindexable: int; // texts stage 1 declined (control characters in strings, bad UTF-8...)
    sparse: int; // large texts whose strings are too short or too escaped for the index to pay
    reparsed: int; // texts that failed with an index and were parsed again to get the error
}

// How many documents were indexed and how many were not. Texts parsed at compile time are not counted.
index_stats :: () -> Json_Index_Stats {
    return index_counters;
}

// The error's path in jsonpath form, as `jsonb_path_query` takes it: `$` for the document itself,
// `$.address.tags[2]`, and a key that is not a plain identifier quoted: `$."we ird"`. Allocated
// with the temporary allocator.
//
// ```jai
// Item :: struct {
//     tags: [..] string;
// }
//
// _, error := from_json(Item, "{\"tags\": [\"a\", 2]}");
// assert(json_path_text(error) == "$.tags[1]");
// ```
json_path_text :: (error: Json_Error) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    append(*builder, "$");

    path := error.path;
    i := 0;

    while i < path.count {
        c := path[i];

        if c == #char "[" {
            end := i;
            while end < path.count && path[end] != #char "]" end += 1;
            if end < path.count end += 1;

            append(*builder, slice(path, i, end - i));
            i = end;
        } else if c == #char "\"" {
            // A quoted key, already in JSON string form.
            end := i + 1;
            while end < path.count && path[end] != #char "\"" {
                if path[end] == #char "\\" end += 1;
                end += 1;
            }

            if end < path.count end += 1;

            append(*builder, ".");
            append(*builder, slice(path, i, end - i));
            i = end;
        } else if c == #char "." {
            i += 1;
        } else {
            end := i;
            while end < path.count && path[end] != #char "." && path[end] != #char "[" end += 1;

            key := slice(path, i, end - i);

            append(*builder, ".");

            if is_path_identifier(key) append(*builder, key);
            else append_json_string(*builder, key);

            i = end;
        }
    }

    return builder_to_string(*builder,, temp);
}

// The error as one line: `message at line 3, column 5 (tags[2])`.
//
// ```jai
// _, error := from_json(s64, "x");
// text := error_text(error);
// assert(text.count > 0);
// ```
error_text :: (error: Json_Error) -> string {
    if error.kind == .NONE return "no error";

    if error.path.count return tprint("% at line %, column % (%)", error.message, error.line, error.column, error.path);

    return tprint("% at line %, column %", error.message, error.line, error.column);
}

// Encodes `value`. Output is compact unless `pretty` (two-space indent). The result comes from
// context.allocator.
//
// - pretty: indents with two spaces and puts members on their own lines.
//
// A pointer, view or table that leads back to a value being written is written as `null`, and an error is logged.
// A value reached twice without such a way back is written twice.
//
// ```jai
// Point :: struct {
//     x: int;
//     y: int;
// }
//
// text := to_json(Point.{ 1, 2 });
// assert(text == "{\"x\":1,\"y\":2}");
// free(text);
// ```
to_json :: (value: $T, pretty := false) -> string {
    builder: String_Builder;
    write_json(*builder, value, pretty);

    return builder_to_string(*builder);
}

// Like [to_json], appending to a `String_Builder` instead of allocating a string.
//
// ```jai
// builder: String_Builder;
// write_json(*builder, s32.[1, 2, 3]);
// assert(builder_to_string(*builder,, temp) == "[1,2,3]");
// ```
write_json :: (builder: *String_Builder, value: $T, pretty := false) {
    w: Json_Writer;
    w.builder = builder;
    w.pretty = pretty;

    json_encode(*w, *value);
}

// Where a document comes from when it is not in memory yet: `fill` puts the next piece of text in
// `buffer` and returns how many bytes it wrote (0 at the end), and a non-empty string when the
// source failed (what went wrong). A count below zero or past the end of `buffer` is a failed
// source too. `data` is handed to it as it is. Json does not know what the
// pieces come from; `Io.read_json` makes one from an `Io.Reader`.
//
// ```jai,no_run
// fill :: (data: *void, buffer: [] u8) -> s64, string {
//     return 0, ""; // an empty source
// }
// ```
Json_Fill :: #type (data: *void, buffer: [] u8) -> s64, string;

// A document that arrives in pieces; see [Json_Fill].
//
// ```jai
// Chunks :: struct {
//     done: bool;
// }
//
// fill :: (data: *void, buffer: [] u8) -> s64, string {
//     chunks := cast(*Chunks) data;
//     if chunks.done return 0, "";
//     chunks.done = true;
//     text := "[1, 2]";
//     memcpy(buffer.data, text.data, text.count);
//     return text.count, "";
// }
//
// main :: () {
//     chunks: Chunks;
//     source := Json_Source.{ fill = fill, data = *chunks };
//     values, error := from_json([] s64, source);
//     assert(error.kind == .NONE && values.count == 2);
//     free_json(*values);
// }
// ```
Json_Source :: struct {
    data: *void;
    fill: Json_Fill;
}

// Decodes a `T` from a source in pieces. The pieces are gathered in one buffer (the decoder wants
// the whole document, and its strings are copied out of it, so the buffer is freed before this
// returns) and then decoded exactly as `from_json(T, text)` would, so a document split at any
// byte gives the same value or the same error. A source that fails gives a `.READ` error with
// the source's text; a document longer than `options.max_size` is a `.LIMIT` error and the rest
// is not read.
//
// ```jai
// Chunks :: struct {
//     parts: [] string;
//     next: int;
// }
//
// fill :: (data: *void, buffer: [] u8) -> s64, string {
//     chunks := cast(*Chunks) data;
//     if chunks.next >= chunks.parts.count return 0, "";
//     part := chunks.parts[chunks.next];
//     chunks.next += 1;
//     memcpy(buffer.data, part.data, part.count);
//     return part.count, "";
// }
//
// chunks := Chunks.{ parts = .["[1, ", "2, 3]"] };
// numbers, error := from_json([] s64, Json_Source.{ *chunks, fill });
// assert(error.kind == .NONE && numbers.count == 3);
// free_json(*numbers);
// ```
from_json :: ($T: Type, source: Json_Source, options := Json_Options.{}) -> T, Json_Error {
    empty: T;

    copying := options;
    copying.borrow = false;

    text: [..] u8;

    defer array_free(text);

    while true {
        if text.count == text.allocated array_reserve(*text, max(4096, text.count * 2));

        target: [] u8 = .{ text.allocated - text.count, text.data + text.count };
        count, failure := source.fill(source.data, target);

        if failure.count {
            return empty, Json_Error.{ kind = .READ, message = copy_string(failure,, temp), line = 1, column = 1 };
        }

        if count < 0 || count > target.count {
            return empty, Json_Error.{ kind = .READ, message = "the source returned an invalid count", line = 1, column = 1 };
        }

        if count == 0 break;

        text.count += count;

        if text.count > copying.max_size {
            message := tprint("the input is larger than the limit of % bytes", copying.max_size);

            return empty, Json_Error.{ kind = .LIMIT, message = message, offset = copying.max_size, line = 1, column = 1 };
        }
    }

    return from_json(T, string.{ text.count, text.data }, copying);
}

// Decodes `text` into a `T`. Strings, arrays, pointers and tables in the result are allocated
// from context.allocator; free releases them. After a failure everything the decoder
// allocated has been freed already and the returned value is a default `T`.
//
// - options: nesting and size limits, and whether unknown fields are an error.
//
// ```jai
// numbers, error := from_json([] s64, "[1, 2, 3]");
// assert(error.kind == .NONE && numbers.count == 3 && numbers[2] == 3);
// free_json(*numbers);
//
// _, error = from_json(s64, "\"one\"");
// assert(error.kind == .TYPE);
// ```
from_json :: ($T: Type, text: string, options := Json_Options.{}) -> T, Json_Error {
    empty: T;

    if text.count > options.max_size {
        r: Json_Reader;

        reader_init(*r, text, options);
        json_fail_at(*r, .LIMIT, tprint("the input is larger than the limit of % bytes", options.max_size), 0);
        defer reader_free(*r);

        return empty, finish_error(*r);
    }

    if options.scan == .INDEXED || (options.scan == .AUTO && text.count >= INDEX_MIN_SIZE) {
        // The fast attempt. If it fails for any reason the text is parsed again without the
        // index, so errors always come from the scalar reader.
        index: [..] u32;

        defer array_free(index);

        sparse_before := index_counters.sparse;
        indexed := build_index(text, *index);

        if !indexed && index_counters.sparse == sparse_before count_text(*index_counters.unindexable);

        if indexed {
            r: Json_Reader;

            reader_init(*r, text, options);
            defer reader_free(*r);

            r.index = index;
            r.indexed = true;

            result: T;

            if decode_document(*r, *result) {
                count_text(*index_counters.parsed);

                return result, .{};
            }

            // The scalar pass below reports the error again; this one's message is not kept.
            count_text(*index_counters.reparsed);
        }
    }

    r: Json_Reader;

    reader_init(*r, text, options);
    defer reader_free(*r);

    result: T;

    if !decode_document(*r, *result) return empty, finish_error(*r);

    return result, .{};
}

#scope_module

is_path_identifier :: (key: string) -> bool {
    if !key.count return false;

    for key {
        letter := (it >= #char "a" && it <= #char "z") || (it >= #char "A" && it <= #char "Z") || it == #char "_";

        if !letter && (it_index == 0 || it < #char "0" || it > #char "9") return false;
    }

    return true;
}

decode_document :: (r: *Json_Reader, out: *$T) -> bool {
    if !json_decode(r, out) return false;

    skip_whitespace(r);

    if r.pos < r.text.count {
        free_json(out);

        return json_fail(r, .SYNTAX, "unexpected data after the value");
    }

    return true;
}

#scope_export

// The key the field `member` of the struct `info` has in a document, after its `@Json(rename=...)`
// and the struct's `rename_all`. For code that names keys in other text, such as a query. Compile
// time only. The result is the field's name where the struct has no such field, and lives as long
// as `context.allocator`'s memory does.
//
// ```jai
// Json :: #import "Extensions/Json";
//
// Profile :: struct @Json(rename_all="camelCase") {
//     font_size: int;
// }
//
// KEY :: #run Json.json_member_key(cast(*Type_Info_Struct) type_info(Profile), "font_size");
// assert(KEY == "fontSize");
// ```
json_member_key :: (info: *Type_Info_Struct, member: string) -> string {
    plan := analyze_info(info, Json_Leaf, Json_Plan, HOOKS);

    for plan.leaves if !it.owner && it.member == member return it.key;

    return member;
}

// Releases what `from_json` allocated for a value of any type of yours: its strings, arrays,
// pointers (and what they point to), tables and nested values, all with `free`. The fields are
// reset, so a second call does nothing. A field that still holds its declared default (a
// document that omitted it) is not freed, so defaults such as `name := "guest"` are safe. Fields
// with a `with=` handler are left to the handler. Do not use it on values that were not decoded,
// as their strings may not have come from the allocator. It also releases a [Json_Value] and
// everything under it; a [Json_Error] owns nothing.
//
// ```jai
// names, _ := from_json([] string, "[\"a\", \"b\"]");
// free_json(*names);
// assert(names.count == 0);
//
// tree, _ := from_json(Json_Value, "[1, 2]");
// free_json(*tree);
// assert(tree.kind == .NULL);
// ```
free_json :: (value: *$T) {
    #assert T != Json_Error "a Json_Error owns nothing, so there is nothing to free";

    #if T == Json_Value {
        if value.kind == .STRING || value.kind == .NUMBER {
            if value.text.count free(value.text);
        }

        for *item: value.items free_json(item);

        array_free(value.items);

        for *member: value.members {
            if member.key.count free(member.key);

            free_json(*member.value);
        }

        array_free(value.members);

        value.* = .{};
    } else {
        defaults: T;

        free_json_fields(value, *defaults);
    }
}

// Writes the JSON of the value `value` points to to the writer `w`. This and [json_decode] are
// what `with=` handlers call for the parts they do not encode themselves.
//
// ```jai
// Price :: struct {
//     cents: s64; @Json(with="dollars")
//
//     dollars_encode :: (w: *Json_Writer, value: *s64) {
//         json_write_float64(w, cast(float64) value.* / 100.0);
//     }
//
//     dollars_decode :: (r: *Json_Reader, out: *s64) -> bool {
//         dollars: float64;
//         if !json_read_float64(r, *dollars) return false;
//         out.* = cast(s64) (dollars * 100.0 + 0.5);
//         return true;
//     }
// }
//
// assert(to_json(Price.{ 1250 }) == "{\"cents\":12.5}");
// price, _ := from_json(Price, "{\"cents\": 3.25}");
// assert(price.cents == 325);
// ```
json_encode :: (w: *Json_Writer, value: *$T) {
    #insert -> string {
        return generate_encoder(T);
    };
}

// Reads a `T` into `out` from the reader `r`; false after recording an error. See [json_encode].
//
// ```jai
// Price :: struct {
//     cents: s64; @Json(with="dollars")
//
//     dollars_encode :: (w: *Json_Writer, value: *s64) {
//         json_write_float64(w, cast(float64) value.* / 100.0);
//     }
//
//     dollars_decode :: (r: *Json_Reader, out: *s64) -> bool {
//         dollars: float64;
//         if !json_read_float64(r, *dollars) return false;
//         out.* = cast(s64) (dollars * 100.0 + 0.5);
//         return true;
//     }
// }
//
// price, error := from_json(Price, "{\"cents\": 3.25}");
// assert(error.kind == .NONE && price.cents == 325);
// ```
json_decode :: (r: *Json_Reader, out: *$T) -> bool {
    #insert -> string {
        return generate_decoder(T);
    };
}

#load "value.jai";
#load "number.jai";
#load "pow5.jai";
#load "pow10.jai";
#load "stack.jai";
#load "writer.jai";
#load "reader.jai";
#load "index.jai";
#load "../../internal/derive-notes/notes.jai";
#load "../../internal/derive-core/core.jai";
#load "generate.jai";
#load "variant.jai";
#load "query.jai";

#scope_module

// An internally tagged variant's case: an object of the struct's fields with the tag first
// (encoding), or an object that has a member `tag_key` to ignore (decoding).
json_encode_tagged :: (w: *Json_Writer, value: *$T, $tag_key: string, tag: string) {
    #insert -> string {
        return generate_encoder(T, tag_key);
    };
}

// A variant read or written as its own procedure, in the style its field's notes give it.
json_encode_styled :: (w: *Json_Writer, value: *$T, $style: Enum_Style) {
    #insert -> string {
        return generate_encoder(T, "", style);
    };
}

json_decode_styled :: (r: *Json_Reader, out: *$T, $style: Enum_Style) -> bool {
    #insert -> string {
        return generate_decoder(T, "", style);
    };
}

json_decode_tagged :: (r: *Json_Reader, out: *$T, $tag_key: string) -> bool {
    #insert -> string {
        return generate_decoder(T, tag_key);
    };
}

// Adds one to a member of `index_counters`. A `#run` leaves them alone: a variable it changes makes
// every later `#run` of the build run again instead of being answered from the module cache.
count_text :: inline (counter: *int) {
    if !#compile_time counter.* += 1;
}

free_json_fields :: (value: *$T, defaults: *T) {
    #insert -> string {
        return generate_freer(T);
    };
}

// The smallest text, in bytes, that `.AUTO` gives a structural index.
INDEX_MIN_SIZE :: 256;

// Vector scans are on everywhere but the browser engine, which has no vector registers.
VECTOR_SCANS :: OS != .WASM;

index_counters: Json_Index_Stats;

#import "Basic";
#import "String";
#import "Compiler";
Reflect :: #import "Extensions/Reflect";
#import "Hash_Table";
#import "Extensions/SIMD";
Text :: #import "Extensions/Text";

#scope_export

#load "tree.jai";
