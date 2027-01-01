// Ours: the tag key of a tagged variant is a key like any other when it is repeated: an error by
// default, and with `duplicate_keys = .LAST` the last one names the case. A refused document
// leaves nothing behind.
//
//     jaic stdlib/Extensions/Json/tests/variant-tags.jai -interp

#import "Basic";
#import "Extensions/Json";
#import "Extensions/Variant";
CT :: #import "Extensions/Testing";

A :: struct @Json(default) {
    x: int;
    name: string;
}

B :: struct @Json(default) {
    y: int;
    name: string;
}

Internal :: struct {
    v: Variant(A, B, void); @Json(tag="kind")
}

Adjacent :: struct {
    v: Variant(A, B, void); @Json(tag="t", content="c")
}

refused :: ($T: Type, text: string, loc := #caller_location) {
    tally: CT.Tally;
    kind: Json_Error_Kind;

    {
        push_allocator(CT.tally_proc, *tally);

        _, error := from_json(T, text);

        kind = error.kind;
    }

    assert(kind == .DUPLICATE_FIELD, "% at line %: %", text, loc.line_number, kind);
    assert(tally.outstanding == 0, "% at line %: % blocks left", text, loc.line_number, tally.outstanding);
}

last :: ($T: Type, text: string, expected: string, loc := #caller_location) {
    value, error := from_json(T, text, .{ duplicate_keys = .LAST });

    assert(error.kind == .NONE, "% at line %: %", text, loc.line_number, error.message);

    written := to_json(value);

    assert(written == expected, "% at line %: %", text, loc.line_number, written);
    free(written);
    free_json(*value);
}

main :: () {
    refused(Internal, "{\"v\": {\"kind\": \"a\", \"name\": \"n\", \"kind\": \"b\"}}");
    refused(Internal, "{\"v\": {\"kind\": \"a\", \"name\": \"n\", \"kind\": \"a\"}}");
    refused(Internal, "{\"v\": {\"kind\": \"none\", \"kind\": \"a\"}}");
    refused(Adjacent, "{\"v\": {\"t\": \"a\", \"c\": {\"name\": \"n\"}, \"t\": \"b\"}}");
    refused(Adjacent, "{\"v\": {\"t\": \"none\", \"t\": \"none\"}}");

    last(Internal, "{\"v\": {\"kind\": \"a\", \"y\": 2, \"kind\": \"b\"}}", "{\"v\":{\"kind\":\"b\",\"y\":2,\"name\":\"\"}}");
    last(Internal, "{\"v\": {\"kind\": \"a\", \"kind\": \"none\"}}", "{\"v\":{\"kind\":\"none\"}}");
    last(Adjacent, "{\"v\": {\"t\": \"a\", \"c\": {\"y\": 3}, \"t\": \"b\"}}", "{\"v\":{\"t\":\"b\",\"c\":{\"y\":3,\"name\":\"\"}}}");

    print("ok\n");
}

//= exit 0
