// Ours: a case of an untagged variant that the object's keys and kinds of value rule out is not
// decoded, so nested variants read each value once; trying cases never multiplies with the depth,
// and the message of a refused document stays short. The decodes of
// one field are counted, so nothing here depends on time.
//
//     jaic stdlib/Extensions/Json/tests/variant-backtracking.jai -interp

#import "Basic";
#import "String";
#import "Extensions/Json";
#import "Extensions/Variant";

decodes: int;

// `L` is tried first and reads `next` before it finds that it has no `a`.
Node :: struct {
    v: Variant(L, R); @Json(untagged)
}

L :: struct {
    next: *Node;
    a: int;
}

R :: struct {
    next: *Node;
    b: int; @Json(with="counted")

    counted_encode :: (w: *Json_Writer, value: *int) {
        json_write_int(w, value.*);
    }

    counted_decode :: (r: *Json_Reader, out: *int) -> bool {
        decodes += 1;

        n: s64;

        if !json_read_signed(r, *n, -1000, 1000, "int") return false;

        out.* = n;

        return true;
    }
}

Deeper :: struct {
    a: [][][] s64;
}

Either :: struct {
    v: Variant(s64, Deeper); @Json(untagged)
}

DEPTH :: 16;

nested :: (depth: int, leaf: string) -> string {
    builder: String_Builder;

    for 1..depth append(*builder, "{\"v\":{\"next\":");

    append(*builder, leaf);

    for 1..depth append(*builder, ",\"b\":1}}");

    return builder_to_string(*builder,, temp);
}

check_depth :: (value: Node) {
    depth := 0;
    node := *value;

    while node {
        right := get_pointer(*node.v, R);

        assert(right && right.b == 1);
        depth += 1;
        node = right.next;
    }

    assert(depth == DEPTH, "%", depth);
}

// The cases have the same keys, and differ in the kind of a value that comes after `next`.
Chain :: struct {
    v: Variant(Numbered, Named); @Json(untagged)
}

Numbered :: struct {
    next: *Chain;
    x: int;
}

Named :: struct {
    next: *Chain;
    x: string; @Json(with="seen")

    seen_encode :: (w: *Json_Writer, value: *string) {
        json_write_string(w, value.*);
    }

    seen_decode :: (r: *Json_Reader, out: *string) -> bool {
        decodes += 1;

        text, ok := json_read_string(r);

        out.* = text;

        return ok;
    }
}

// `with=` reads what it likes, so only the other case's `int` tells the two apart.
check_by_kind :: () {
    builder: String_Builder;

    for 1..DEPTH append(*builder, "{\"v\":{\"next\":");

    append(*builder, "null");

    for 1..DEPTH append(*builder, ",\"x\":\"s\"}}");

    decodes = 0;
    value, error := from_json(Chain, builder_to_string(*builder,, temp));

    assert(error.kind == .NONE, error.message);
    assert(decodes == DEPTH, "% decodes", decodes);
    free_json(*value);
}

Level :: enum {
    low;
    high;
}

Inner :: struct {
    deep: int;
}

// Every way a member can be read: looking at keys and kinds first must not turn any of them away.
Wide :: struct {
    level: Level;
    numbered: Level; @Json(as_number)
    ratio: float64; @Json(alias("r"))
    flag: bool;
    list: [] int;
    extra: Inner; @Json(flatten)
    maybe: *int;
}

Other :: struct {
    other: int;
}

Choice :: struct {
    v: Variant(Wide, Other); @Json(untagged)
}

check_accepted :: () {
    full := "{\"v\": {\"level\": \"high\", \"numbered\": 1, \"r\": -2, \"flag\": false, \"list\": [], \"deep\": 3, \"maybe\": null, \"unused\": {}}}";
    partial := "{\"v\": {\"flag\": true}}";
    twice := "{\"v\": {\"level\": \"low\", \"level\": \"high\", \"numbered\": 0, \"ratio\": 1, \"flag\": true, \"list\": [1], \"deep\": 0, \"maybe\": 4}}";

    value, error := from_json(Choice, full);

    assert(error.kind == .NONE && get_pointer(*value.v, Wide), error.message);
    free_json(*value);

    value, error = from_json(Choice, partial, .{ missing_fields_default = true });
    assert(error.kind == .NONE && get_pointer(*value.v, Wide), error.message);
    free_json(*value);

    value, error = from_json(Choice, twice, .{ duplicate_keys = .LAST });
    assert(error.kind == .NONE && get_pointer(*value.v, Wide), error.message);
    free_json(*value);
}

main :: () {
    check_accepted();

    text := nested(DEPTH, "null");
    value, error := from_json(Node, text);

    assert(error.kind == .NONE, error.message);
    assert(decodes == DEPTH, "% decodes", decodes);
    check_depth(value);
    free_json(*value);

    tree, tree_error := from_json(Json_Value, text);

    assert(tree_error.kind == .NONE);
    decodes = 0;
    value, error = from_json(Node, *tree);
    assert(error.kind == .NONE, error.message);
    assert(decodes == DEPTH, "% decodes", decodes);
    check_depth(value);
    free_json(*value);
    free_json(*tree);

    check_by_kind();

    // The innermost value matches neither case, so every level above it fails too.
    decodes = 0;
    _, error = from_json(Node, nested(DEPTH, "7"));

    assert(error.kind == .TYPE, "%", error.kind);
    assert(decodes <= DEPTH, "% decodes", decodes);
    assert(begins_with(error.message, "no variant of `Variant(L, R)` matched: `L`: "), error.message);
    assert(contains(error.message, "; `R`: "), error.message);
    assert(error.message.count < 1000, "% bytes", error.message.count);

    // Text that is not JSON, or is nested too deeply, is that, whichever case would have read it,
    // and no other case is tried on it.
    for string.["[1,}", "tru", "\"open", "{\"a\" 1}"] {
        decodes = 0;
        _, error = from_json(Node, nested(DEPTH, it));
        assert(error.kind == .SYNTAX, "% % %", it, error.kind, error.message);
        assert(decodes <= DEPTH, "% decodes", decodes);

        _, plain := from_json(Node, tprint("{\"v\": %}", it));

        assert(plain.kind == .SYNTAX, "% % %", it, plain.kind, plain.message);
    }

    _, error = from_json(Node, nested(DEPTH, "null"), .{ max_depth = DEPTH });
    assert(error.kind == .LIMIT, "% %", error.kind, error.message);

    _, error = from_json(Either, "{\"v\": {\"a\": [[[1]]]}}", .{ max_depth = 2 });
    assert(error.kind == .LIMIT && error.path == "v.a", "% % %", error.kind, error.path, error.message);

    print("ok\n");
}

//= exit 0
