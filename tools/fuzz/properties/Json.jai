#import "Extensions/Utf8";

// A record with every kind of field the typed decoder handles.
Json_Record :: struct {
    id: s64;
    small: u8;
    ratio: float64;
    name: string;
    flag: bool;
    tags: [..] string;
    next: *Json_Record;
}

NUMBER_TEXTS :: string.["0", "-0", "1e999", "-1e999", "1E-999", "0.1e1", "123456789012345678901234567890", "1.7976931348623157e308", "5e-324", "0.000001", "1e2", "-1.5E+3"];
DAMAGE_BYTES :: "{}[],:\"\\ \n";

// One random value as text: nested arrays and objects with awkward strings and numbers.
json_random_into :: (r: *Rng, builder: *String_Builder, depth: int) {
    choice := below(r, ifx depth > 0 then 9 else 7);

    if choice == {
        case 0; append(builder, "null");
        case 1; append(builder, ifx chance(r, 2) then "true" else "false");
        case 2; print_to_builder(builder, "%", gen(r, s64));
        case 3; print_to_builder(builder, "%", gen(r, u64));
        case 4; append(builder, NUMBER_TEXTS[below(r, NUMBER_TEXTS.count)]);
        case 5; print_to_builder(builder, "%", gen(r, float64));
        case 6; Target.append_json_string(builder, gen(r, string));
        case 7;
            append(builder, "[");

            for 0..below(r, 4) - 1 {
                if it > 0 append(builder, ",");
                json_random_into(r, builder, depth - 1);
            }

            append(builder, "]");
        case;
            append(builder, "{");

            for 0..below(r, 4) - 1 {
                if it > 0 append(builder, ",");
                Target.append_json_string(builder, ifx chance(r, 3) then gen(r, string) else "key");
                append(builder, ":");
                json_random_into(r, builder, depth - 1);
            }

            append(builder, "}");
    }
}

json_random_text :: (r: *Rng, depth: int) -> string {
    builder: String_Builder;
    json_random_into(r, *builder, depth);

    return builder_to_string(*builder,, temp);
}

// Flips, drops and inserts bytes so a valid document becomes nearly valid.
json_damage :: (r: *Rng, text: string) -> string {
    bytes: [..] u8;
    bytes.allocator = temp;
    array_add(*bytes, ..cast([] u8) text);

    for 1..1 + below(r, 3) {
        if bytes.count == 0 break;

        at := below(r, bytes.count);
        what := below(r, 4);

        if what == 0 bytes[at] ^= cast(u8) (1 << cast(u8) below(r, 8));
        else if what == 1 array_ordered_remove_by_index(*bytes, at);
        else if what == 2 array_insert_at(*bytes, DAMAGE_BYTES[below(r, DAMAGE_BYTES.count)], at);
        else bytes.count = at;
    }

    return string.{ bytes.count, bytes.data };
}

json_some_text :: (r: *Rng) -> string {
    if chance(r, 3) return gen(r, string);

    text := json_random_text(r, 3);
    if chance(r, 2) return json_damage(r, text);

    return text;
}

// The vector index and the scalar reader agree on every text, valid or not.
fuzz_json_simd_agrees :: (r: *Rng) {
    text := json_some_text(r);

    saved_simd := Target.json_use_simd;
    saved_min := Target.json_index_min_size;

    defer Target.json_use_simd = saved_simd;
    defer Target.json_index_min_size = saved_min;
    Target.json_index_min_size = 0;

    Target.json_use_simd = false;
    scalar, scalar_error := Target.from_json(Target.Json_Value, text);

    defer Target.free_json(*scalar);
    defer Target.free_json(*scalar_error);

    Target.json_use_simd = true;
    vector, vector_error := Target.from_json(Target.Json_Value, text);

    defer Target.free_json(*vector);
    defer Target.free_json(*vector_error);

    assert(scalar_error.kind == vector_error.kind, "simd and scalar agree on failure");
    assert(scalar_error.offset == vector_error.offset && scalar_error.message == vector_error.message, "simd and scalar agree on the error");

    if scalar_error.kind != .NONE return;

    assert(Target.to_json(scalar,, temp) == Target.to_json(vector,, temp), "simd and scalar agree on the value");
}

// An accepted document prints, and what it prints reads back as the same document, compact or pretty.
fuzz_json_tree_round_trip :: (r: *Rng) {
    text := ifx chance(r, 4) then gen(r, string) else json_random_text(r, 3);

    value, error := Target.from_json(Target.Json_Value, text);

    defer Target.free_json(*value);
    defer Target.free_json(*error);
    if error.kind != .NONE return;

    compact := Target.to_json(value,, temp);
    pretty := Target.to_json(value, true,, temp);

    again, again_error := Target.from_json(Target.Json_Value, compact);

    defer Target.free_json(*again);
    defer Target.free_json(*again_error);

    assert(again_error.kind == .NONE, "printed document parses");
    assert(Target.to_json(again,, temp) == compact, "compact round trip");

    from_pretty, pretty_error := Target.from_json(Target.Json_Value, pretty);

    defer Target.free_json(*from_pretty);
    defer Target.free_json(*pretty_error);

    assert(pretty_error.kind == .NONE, "pretty document parses");
    assert(Target.to_json(from_pretty,, temp) == compact, "pretty round trip");
}

// A string survives encoding and decoding unless it holds malformed UTF-8.
fuzz_json_string_round_trip :: (r: *Rng) {
    input := gen(r, string);

    encoded := Target.to_json(input);

    defer free(encoded);
    decoded, error := Target.from_json(string, encoded);

    defer Target.free_json(*decoded);
    defer Target.free_json(*error);

    assert(error.kind == .NONE, "encoded string parses");
    assert(decoded == input || !is_valid(input), "string round trip");
}

// Typed decoding of arbitrary and damaged documents never crashes, and an accepted value encodes to a fixed point.
fuzz_json_typed :: (r: *Rng) {
    text: string;
    kind := below(r, 3);

    if kind == 0 text = gen(r, string);
    else {
        builder: String_Builder;

        append(*builder, "{\"id\":");
        json_random_into(r, *builder, 1);
        append(*builder, ",\"small\":");
        json_random_into(r, *builder, 0);
        append(*builder, ",\"ratio\":");
        json_random_into(r, *builder, 0);
        append(*builder, ",\"name\":");
        json_random_into(r, *builder, 0);
        append(*builder, ",\"tags\":");
        json_random_into(r, *builder, 2);
        append(*builder, ",\"next\":");
        json_random_into(r, *builder, 3);
        append(*builder, "}");
        text = builder_to_string(*builder,, temp);
        if kind == 2 text = json_damage(r, text);
    }

    options: Target.Json_Options;
    options.max_depth = 16;
    options.duplicate_keys = ifx chance(r, 2) then .LAST else .ERROR;
    options.deny_unknown_fields = chance(r, 2);
    options.missing_fields_default = chance(r, 2);

    record, error := Target.from_json(Json_Record, text, options);

    defer Target.free_json(*record);
    defer Target.free_json(*error);
    if error.kind != .NONE return;

    encoded := Target.to_json(record,, temp);
    back, back_error := Target.from_json(Json_Record, encoded, options);

    defer Target.free_json(*back);
    defer Target.free_json(*back_error);

    assert(back_error.kind == .NONE, "encoded record decodes");
    assert(Target.to_json(back,, temp) == encoded, "record encoding is a fixed point");
}
