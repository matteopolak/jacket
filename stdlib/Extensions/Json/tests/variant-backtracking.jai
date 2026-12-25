// Ours: trying the cases of nested untagged variants does work that grows with the square of the
// depth, not by a power of it, and the message of a refused document stays short. The decodes of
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
    v: Variant(L, R); @json(untagged)
}

L :: struct {
    next: *Node;
    a: int;
}

R :: struct {
    next: *Node;
    b: int; @json(with=counted)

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

main :: () {
    text := nested(DEPTH, "null");
    value, error := from_json(Node, text);

    assert(error.kind == .NONE, error.message);
    assert(decodes <= DEPTH * DEPTH, "% decodes", decodes);
    check_depth(value);
    free_json(*value);

    tree, tree_error := from_json(Json_Value, text);

    assert(tree_error.kind == .NONE);
    decodes = 0;
    value, error = from_json(Node, *tree);
    assert(error.kind == .NONE, error.message);
    assert(decodes <= DEPTH * DEPTH, "% decodes", decodes);
    check_depth(value);
    free_json(*value);
    free_json(*tree);

    // The innermost value matches neither case, so every level above it fails too.
    decodes = 0;
    _, error = from_json(Node, nested(DEPTH, "7"));

    assert(error.kind == .TYPE, "%", error.kind);
    assert(decodes <= DEPTH * DEPTH, "% decodes", decodes);
    assert(begins_with(error.message, "no variant of `Variant(L, R)` matched: `L`: "), error.message);
    assert(contains(error.message, "; `R`: "), error.message);
    assert(error.message.count < 1000, "% bytes", error.message.count);

    print("ok\n");
}

//= exit 0
