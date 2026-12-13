// Json_Value: a parsed document of unknown shape, and the procedures that build and read one.

// What a [Json_Value] holds.
//
// ```jai
// value, _ := from_json(Json_Value, "[1]");
// assert(value.kind == .ARRAY);
// assert(at(*value, 0).kind == .NUMBER);
// free(*value);
// ```
Json_Kind :: enum u8 {
    NULL;
    BOOL;
    NUMBER;
    STRING;
    ARRAY;
    OBJECT;
}

// One JSON value. Only the fields of its kind are used:
//   BOOL    boolean
//   NUMBER  text, the number as written (exact for integers of any size; see as_s64)
//   STRING  text, the contents with escapes resolved
//   ARRAY   items
//   OBJECT  members, in document order (duplicate keys are kept; get finds the last)
// Everything a Json_Value owns comes from context.allocator; free releases it.
//
// ```jai
// doc := json_object();
// set(*doc, "name", json_string("Ada"));
// tags := json_array();
// push(*tags, json_int(1));
// set(*doc, "tags", tags);
//
// text := to_json(doc);
// assert(text == "{\"name\":\"Ada\",\"tags\":[1]}");
// free(text);
// free(*doc);
// ```
Json_Value :: struct {
    kind: Json_Kind;
    boolean: bool;
    text: string;
    items: [..] Json_Value;
    members: [..] Json_Member;
}

// One `key: value` of an object.
//
// ```jai
// object, _ := from_json(Json_Value, "{\"a\": 1}");
// member := object.members[0];
// assert(member.key == "a" && member.value.kind == .NUMBER);
// free(*object);
// ```
Json_Member :: struct {
    key: string;
    value: Json_Value;
}

// A JSON `null`.
//
// ```jai
// assert(json_null().kind == .NULL);
// ```
json_null :: () -> Json_Value {
    return .{};
}

// A JSON `true` or `false`.
//
// ```jai
// value := json_bool(true);
// flag, ok := as_bool(*value);
// assert(ok && flag);
// ```
json_bool :: (value: bool) -> Json_Value {
    result: Json_Value;
    result.kind = .BOOL;
    result.boolean = value;

    return result;
}

// A JSON number from a signed integer.
//
// ```jai
// value := json_int(-7);
// n, ok := as_s64(*value);
// assert(ok && n == -7);
// free(*value);
// ```
json_int :: (value: s64) -> Json_Value {
    result: Json_Value;
    result.kind = .NUMBER;
    result.text = sprint("%", value);

    return result;
}

// A JSON number from an unsigned integer.
//
// ```jai
// value := json_uint(18446744073709551615);
// n, ok := as_u64(*value);
// assert(ok && n == 18446744073709551615);
// free(*value);
// ```
json_uint :: (value: u64) -> Json_Value {
    result: Json_Value;
    result.kind = .NUMBER;
    result.text = sprint("%", value);

    return result;
}

// NaN and infinities have no JSON spelling and become null.
//
// ```jai
// assert(json_float(1.5).text == "1.5");
// zero := 0.0;
// assert(json_float(zero / zero).kind == .NULL);
// ```
json_float :: (value: float64) -> Json_Value {
    result: Json_Value;
    result.kind = .NUMBER;

    builder: String_Builder;

    append_float64(*builder, value);
    result.text = builder_to_string(*builder);

    if result.text == "null" {
        free(result.text);
        result.text = "";
        result.kind = .NULL;
    }

    return result;
}

// A JSON string. The string is copied.
//
// ```jai
// v := json_string("hi");
// text, ok := as_string(*v);
// assert(ok && text == "hi");
// free(*v);
// ```
json_string :: (value: string) -> Json_Value {
    result: Json_Value;
    result.kind = .STRING;
    result.text = copy_string(value);

    return result;
}

// An empty JSON array; fill it with [push].
//
// ```jai
// list := json_array();
// assert(list.kind == .ARRAY && count(*list) == 0);
// ```
json_array :: () -> Json_Value {
    result: Json_Value;
    result.kind = .ARRAY;

    return result;
}

// An empty JSON object; fill it with [set].
//
// ```jai
// object := json_object();
// assert(object.kind == .OBJECT && count(*object) == 0);
// ```
json_object :: () -> Json_Value {
    result: Json_Value;
    result.kind = .OBJECT;

    return result;
}

// Appends to an array; `array` takes ownership of `item`.
//
// ```jai
// list := json_array();
// push(*list, json_bool(true));
// assert(count(*list) == 1);
// free(*list);
// ```
push :: (array: *Json_Value, item: Json_Value) {
    assert(array.kind == .ARRAY, "push needs an array");

    array_add(*array.items, item);
}

// Sets a member of an object, replacing the last member with that key; `object` takes
// ownership of `value` and copies `key`.
//
// - key: the member name.
// - value: moved into `object`, which owns it from then on.
//
// ```jai
// object := json_object();
// set(*object, "n", json_int(1));
// set(*object, "n", json_int(2));
// assert(count(*object) == 1);
// free(*object);
// ```
set :: (object: *Json_Value, key: string, value: Json_Value) {
    assert(object.kind == .OBJECT, "set needs an object");

    existing := get(object, key);

    if existing {
        free(existing);
        existing.* = value;

        return;
    }

    member: Json_Member;
    member.key = copy_string(key);
    member.value = value;
    array_add(*object.members, member);
}

// Removes the members of an object named `key` and frees them, keeping the order of the rest. A
// key that a document repeated has every copy removed, so [get] finds nothing afterwards.
// The result is whether there was anything to remove; anything but an object has nothing.
//
// - key: the member name.
//
// ```jai
// object, _ := from_json(Json_Value, "{\"a\": 1, \"b\": 2}");
// assert(erase(*object, "a"));
// assert(!erase(*object, "a"));
// assert(get(*object, "a") == null && count(*object) == 1);
// free(*object);
// ```
erase :: (object: *Json_Value, key: string) -> bool {
    if object.kind != .OBJECT return false;

    kept := 0;

    for *member: object.members {
        if member.key == key {
            if member.key.count free(member.key);

            free(*member.value, Json_Decoded);

            continue;
        }

        if kept != it_index object.members[kept] = member.*;

        kept += 1;
    }

    removed := kept != object.members.count;

    object.members.count = kept;

    return removed;
}

// The member `key` of an object (the last one, if the key repeats), or null.
//
// ```jai
// object, _ := from_json(Json_Value, "{\"n\": 5}");
// n := get(*object, "n");
// value, ok := as_s64(n);
// assert(ok && value == 5);
// assert(get(*object, "missing") == null);
// free(*object);
// ```
get :: (object: *Json_Value, key: string) -> *Json_Value {
    if object.kind != .OBJECT return null;

    i := object.members.count - 1;

    while i >= 0 {
        if object.members[i].key == key return *object.members[i].value;

        i -= 1;
    }

    return null;
}

// Element `index` of an array, or null.
//
// ```jai
// list, _ := from_json(Json_Value, "[10, 20]");
// second, _ := as_s64(at(*list, 1));
// assert(second == 20);
// assert(at(*list, 2) == null);
// free(*list);
// ```
at :: (array: *Json_Value, index: int) -> *Json_Value {
    if array.kind != .ARRAY || index < 0 || index >= array.items.count return null;

    return *array.items[index];
}

// How many elements an array has, or members an object has; 0 for anything else.
//
// ```jai
// list, _ := from_json(Json_Value, "[1, 2, 3]");
// assert(count(*list) == 3);
// free(*list);
// ```
count :: (value: *Json_Value) -> int {
    if value.kind == .ARRAY return value.items.count;
    if value.kind == .OBJECT return value.members.count;

    return 0;
}

// A number that is written as an integer and fits. False for anything else.
//
// ```jai
// n, _ := from_json(Json_Value, "42");
// value, ok := as_s64(*n);
// assert(ok && value == 42);
//
// fraction, _ := from_json(Json_Value, "4.5");
// _, ok = as_s64(*fraction);
// assert(!ok);
// free(*n);
// free(*fraction);
// ```
as_s64 :: (value: *Json_Value) -> s64, bool {
    if value.kind != .NUMBER return 0, false;

    negative, magnitude, ok := parse_integer_token(value.text);

    if !ok return 0, false;

    if negative {
        if magnitude > 0x8000_0000_0000_0000 return 0, false;

        return cast,no_check(s64) (~magnitude + 1), true;
    }

    if magnitude > 0x7fff_ffff_ffff_ffff return 0, false;

    return cast,no_check(s64) magnitude, true;
}

// The same as [as_s64], for an unsigned integer.
//
// ```jai
// n, _ := from_json(Json_Value, "18446744073709551615");
// value, ok := as_u64(*n);
// assert(ok && value == 18446744073709551615);
// negative, _ := from_json(Json_Value, "-1");
// _, ok = as_u64(*negative);
// assert(!ok);
// free(*n);
// free(*negative);
// ```
as_u64 :: (value: *Json_Value) -> u64, bool {
    if value.kind != .NUMBER return 0, false;

    negative, magnitude, ok := parse_integer_token(value.text);

    if !ok || (negative && magnitude != 0) return 0, false;

    return magnitude, true;
}

// Any number, rounded to the nearest float64. False if it is not a number or is too large.
//
// ```jai
// n, _ := from_json(Json_Value, "4.5");
// value, ok := as_float64(*n);
// assert(ok && value == 4.5);
// free(*n);
// ```
as_float64 :: (value: *Json_Value) -> float64, bool {
    if value.kind != .NUMBER return 0, false;

    result, overflow := float64_from_token(value.text);

    if overflow return 0, false;

    return result, true;
}

// The boolean and true, or false and false when the value is not a boolean.
//
// ```jai
// value, _ := from_json(Json_Value, "true");
// flag, ok := as_bool(*value);
// assert(ok && flag);
// number, _ := from_json(Json_Value, "1");
// _, ok = as_bool(*number);
// assert(!ok);
// free(*number);
// ```
as_bool :: (value: *Json_Value) -> bool, bool {
    if value.kind != .BOOL return false, false;

    return value.boolean, true;
}

// The text and true, or "" and false when the value is not a string. The text belongs to the value.
//
// ```jai
// value, _ := from_json(Json_Value, "\"hi\"");
// text, ok := as_string(*value);
// assert(ok && text == "hi");
// free(*value);
// ```
as_string :: (value: *Json_Value) -> string, bool {
    if value.kind != .STRING return "", false;

    return value.text, true;
}

// Releases everything `value` owns and leaves it null.
//
// ```jai
// value, _ := from_json(Json_Value, "[1, 2]");
// free(*value);
// assert(value.kind == .NULL);
// ```
free :: (value: *Json_Value) {
    if value.kind == .STRING || value.kind == .NUMBER {
        if value.text.count free(value.text);
    }

    for *item: value.items free(item);

    array_free(value.items);

    for *member: value.members {
        if member.key.count free(member.key);

        free(*member.value, Json_Decoded);
    }

    array_free(value.members);

    value.* = .{};
}
