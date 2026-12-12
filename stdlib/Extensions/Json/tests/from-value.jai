// from_json on a Json_Value: decoding a parsed tree gives the value, the error kind, the message and
// the path that decoding its text gives, for every kind of field and for the options.
#import "Basic";
#import "Hash_Table";
#import "Extensions/Json";
#import "Extensions/Variant";

Color :: enum {
    RED;
    GREEN;
}

Point :: struct {
    x: s32;
    y: s32;
}

Circle :: struct {
    radius: s32;
}

Rect :: struct {
    width: s32;
    height: s32;
}

Shape :: Variant(Circle, Rect);

Scalar :: Variant(s64, string, Color);

Strict :: struct @json(deny_unknown_fields) {
    id: s32;
}

Doc :: struct @json(rename_all=camelCase) {
    id: u8;
    ratio: float32 = 1; @json(default)
    name: string;
    flag: bool; @json(default)
    color: Color; @json(default)
    point: Point; @json(default)
    tags: [] string; @json(default)
    coords: [3] float32; @json(default)
    list: [..] Point; @json(default)
    note: *Point; @json(default,skip_serializing_if=null)
    extras: Json_Value; @json(default,skip_serializing_if=null)
    maybe: Json_Maybe(s32);
    counts: Table(string, s32); @json(default)
    shape: Shape; @json(default)
    scalar: Scalar; @json(default)
    strict: Strict; @json(default)
    start_index: s32 = 4; @json(default,alias=first)
}

// A list of nodes that nests as deep as its text does.
Chain :: struct {
    value: s32;
    next: *Chain; @json(default,skip_serializing_if=null)
}

Flags :: enum_flags u8 {
    A;
    B;
    C;
}

Notes :: struct @json(rename_all=camelCase) {
    tags: [] string; @json(default,skip_serializing_if=empty)
    flags: Flags; @json(default)
    odd_name: s32; @json(default,rename=strange)
    price: s64; @json(with=dollars)
    extras: Json_Value; @json(default,skip_serializing_if=null)

    dollars_encode :: (w: *Json_Writer, value: *s64) {
        json_write_float64(w, cast(float64) value.* / 100.0);
    }

    dollars_decode :: (r: *Json_Reader, out: *s64) -> bool {
        dollars: float64;

        if !json_read_float64(r, *dollars) return false;

        out.* = cast(s64) (dollars * 100.0 + 0.5);

        return true;
    }
}

raw :: (bytes: [] u8) -> string {
    return string.{ bytes.count, bytes.data };
}

failures := 0;

// The tree to_json_value builds is the one parsing to_json's text gives.
same_tree :: (value: $T) {
    tree := to_json_value(value);
    text := to_json(value,, temp);
    parsed, parse_error := from_json(Json_Value, text);

    check(parse_error.kind == .NONE, tprint("% is not JSON", text));

    built := to_json(tree,, temp);
    reparsed := to_json(parsed,, temp);

    check(built == reparsed, tprint("tree differs for %: % against %", text, built, reparsed));
    free(*tree, Json_Decoded);
    free(*parsed, Json_Decoded);
}

// `{"value":1,"next":{"value":1,"next":...}}`, `levels` objects deep.
chain_text :: (levels: int) -> string {
    builder: String_Builder;

    for 1..levels append(*builder, "{\"value\":1,\"next\":");

    append(*builder, "null");

    for 1..levels append(*builder, "}");

    return builder_to_string(*builder,, temp);
}

check :: (condition: bool, what: string) {
    if condition return;

    print("FAIL: %\n", what);
    failures += 1;
}

// Decodes `text` directly and through a parsed tree, and requires the same outcome.
same :: ($T: Type, text: string, options := Json_Options.{}) {
    tree, parse_error := from_json(Json_Value, text);

    if parse_error.kind != .NONE {
        print("FAIL: % is not JSON\n", text);
        failures += 1;

        return;
    }

    defer free(*tree, Json_Decoded);

    direct, direct_error := from_json(T, text, options);
    through, through_error := from_json(T, *tree, options);

    if direct_error.kind != through_error.kind || direct_error.message != through_error.message || direct_error.path != through_error.path {
        print("FAIL: % errors differ\n  text: % at %\n  tree: % at %\n", text, direct_error.message, direct_error.path, through_error.message, through_error.path);
        failures += 1;

        return;
    }

    if direct_error.kind != .NONE return;

    defer free(*direct, Json_Decoded);
    defer free(*through, Json_Decoded);

    left := to_json(direct,, temp);
    right := to_json(through,, temp);

    if left != right {
        print("FAIL: % values differ\n  text: %\n  tree: %\n", text, left, right);
        failures += 1;
    }
}

main :: () {
    // Valid documents.
    same(Doc, "{\"id\":7,\"name\":\"a\",\"maybe\":null}");
    same(Doc, "{\"id\":7,\"name\":\"a\\n\\u00e9\",\"maybe\":-3,\"ratio\":0.25,\"flag\":true,\"color\":\"GREEN\",\"point\":{\"x\":1,\"y\":-2},\"tags\":[\"p\",\"q\"],\"coords\":[1,2.5,3e2],\"list\":[{\"x\":1,\"y\":2},{\"x\":3,\"y\":4}],\"note\":{\"x\":9,\"y\":8},\"extras\":{\"a\":[1,{\"b\":null}],\"c\":\"d\"},\"counts\":{\"one\":1,\"two\":2},\"shape\":{\"rect\":{\"width\":2,\"height\":3}},\"scalar\":\"GREEN\",\"strict\":{\"id\":5},\"first\":9}");
    same(Doc, "{\"id\":7,\"name\":\"\",\"maybe\":1,\"note\":null,\"shape\":{\"circle\":{\"radius\":1}},\"scalar\":12,\"extras\":null}");
    same(Doc, "{\"id\":7,\"name\":\"a\",\"maybe\":1,\"scalar\":\"text\"}");
    same(Doc, "{\"id\":7,\"name\":\"a\",\"maybe\":1,\"unknown\":[1,2,{}]}");

    // Wrong shapes, with their paths.
    same(Doc, "[]");
    same(Doc, "5");
    same(Doc, "null");
    same(Doc, "{\"name\":\"a\",\"maybe\":1}");
    same(Doc, "{\"id\":300,\"name\":\"a\",\"maybe\":1}");
    same(Doc, "{\"id\":-1,\"name\":\"a\",\"maybe\":1}");
    same(Doc, "{\"id\":1.5,\"name\":\"a\",\"maybe\":1}");
    same(Doc, "{\"id\":\"x\",\"name\":\"a\",\"maybe\":1}");
    same(Doc, "{\"id\":1,\"name\":5,\"maybe\":1}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":\"x\"}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"ratio\":1e999}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"flag\":\"yes\"}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"color\":\"BLUE\"}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"color\":1}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"point\":{\"x\":1}}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"point\":{\"x\":1,\"y\":true}}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"tags\":[\"a\",2]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"coords\":[1,2]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"coords\":[1,2,3,4]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"list\":[{\"x\":1,\"y\":2},{\"x\":\"3\",\"y\":4}]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"note\":[]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"counts\":{\"a\":1,\"b\":\"c\"}}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"shape\":{\"circle\":{\"radius\":\"a\"}}}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"shape\":{\"hex\":{}}}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"scalar\":2.5}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"scalar\":[]}");
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"strict\":{\"id\":1,\"more\":2}}");
    same(Doc, "{\"id\":1,\"id\":2,\"name\":\"a\",\"maybe\":1}");

    // Top-level types that are not structs.
    same([] s64, "[1,2,3]");
    same([] s64, "[1,\"2\"]");
    same(string, "\"text\"");
    same(string, "5");
    same(Json_Value, "{\"a\":[1,2,{\"b\":true}]}");
    same(Table(string, [] s32), "{\"a\":[1],\"b\":[]}");
    same(Json_Maybe(s32), "null");
    same(Shape, "{\"circle\":{\"radius\":2}}");
    same(Scalar, "7");

    // Options.
    strict := Json_Options.{ deny_unknown_fields = true };

    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"unknown\":1}", strict);

    defaults := Json_Options.{ missing_fields_default = true };

    same(Doc, "{}", defaults);

    last := Json_Options.{ duplicate_keys = .LAST };

    same(Doc, "{\"id\":1,\"id\":2,\"name\":\"a\",\"maybe\":1}", last);

    shallow := Json_Options.{ max_depth = 3 };

    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"extras\":[[[[1]]]]}", shallow);
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"unknown\":[[[[1]]]]}", shallow);
    same(Doc, "{\"id\":1,\"name\":\"a\",\"maybe\":1,\"list\":[{\"x\":1,\"y\":1}]}", shallow);

    // Nesting deeper than the reader's inline frames spills to the heap and still decodes, in the
    // same way as text, within the depth limit and past it.
    deep := Json_Options.{ max_depth = 300 };

    same(Chain, chain_text(100), deep);
    same(Chain, chain_text(40), deep);
    same(Chain, chain_text(100), shallow);

    tree_chain, _ := from_json(Json_Value, chain_text(100));
    chain, chain_error := from_json(Chain, *tree_chain, deep);

    check(chain_error.kind == .NONE, "a chain deeper than the inline frames decodes");

    levels := 0;
    link := *chain;

    while link {
        levels += 1;
        link = link.next;
    }

    check(levels == 100, tprint("the chain has % levels, not 100", levels));
    free(*chain, Json_Decoded);
    free(*tree_chain, Json_Decoded);

    // Borrowing: the strings are the tree's own.
    tree, _ := from_json(Json_Value, "{\"id\":1,\"name\":\"borrowed\",\"maybe\":null}");
    borrowed, borrow_error := from_json(Doc, *tree, Json_Options.{ borrow = true });

    check(borrow_error.kind == .NONE, "borrowed decode");
    check(borrowed.name == "borrowed" && borrowed.name.data == json_get(*tree, "name").text.data, "borrowed strings point into the tree");
    free(*tree, Json_Decoded);

    // The result does not depend on the tree: free it first.
    tree, _ = from_json(Json_Value, "{\"id\":1,\"name\":\"owned\",\"maybe\":2,\"extras\":{\"k\":[1,2]},\"tags\":[\"x\"]}");
    owned, owned_error := from_json(Doc, *tree);

    free(*tree, Json_Decoded);
    check(owned_error.kind == .NONE && owned.name == "owned" && owned.tags[0] == "x", "owned decode");
    check(json_count(json_get(*owned.extras, "k")) == 2, "extras are copied");
    free(*owned, Json_Decoded);

    // to_json_value: encoding into a tree and decoding it again gives the value back.
    source, source_error := from_json(Doc, "{\"id\":7,\"name\":\"a\",\"maybe\":-3,\"ratio\":0.25,\"point\":{\"x\":1,\"y\":-2},\"list\":[{\"x\":1,\"y\":2}],\"note\":{\"x\":9,\"y\":8},\"extras\":{\"a\":[1,null]},\"counts\":{\"one\":1},\"shape\":{\"rect\":{\"width\":2,\"height\":3}},\"scalar\":\"GREEN\"}");

    check(source_error.kind == .NONE, "source document");

    encoded := to_json_value(source);
    text := to_json(source,, temp);

    back, back_error := from_json(Doc, *encoded);

    check(back_error.kind == .NONE && to_json(back,, temp) == text, "a tree encoded from a value decodes to it");
    free(*back, Json_Decoded);
    free(*encoded, Json_Decoded);

    same_tree(source);
    free(*source, Json_Decoded);

    // The tree is what parsing the text gives, for every kind of value and note.
    same_tree(s64.[1, -2, 9223372036854775807]);
    same_tree(u64.[0, 18446744073709551615]);
    same_tree(float32.[0.1, -2.5, 3.4e38]);
    same_tree(float64.[0.1, 1.0e300, -0.0]);
    zero: float64 = 0;
    nan := zero / zero;
    one: float32 = 1;
    infinity := one / cast(float32) zero;

    same_tree(float64.[nan, 1]);
    same_tree(float32.[infinity, -infinity]);
    same_tree(true);
    same_tree("plain");
    same_tree("quotes \" backslash \\ newline \n tab \t unicode é€😀");
    same_tree(raw(u8.[110, 117, 108, 0, 98, 101, 108, 108, 7, 31, 127]));
    same_tree(raw(u8.[98, 97, 100, 255, 98, 121, 116, 101, 115, 0xc3, 32, 0xe2, 0x82]));
    same_tree(Color.GREEN);
    same_tree(Json_Maybe(s32).{ state = .NULL });
    same_tree(Json_Maybe(string).{ state = .SET, value = "x" });
    same_tree(Json_Maybe(s32).{});
    same_tree(Shape.{});

    shape := variant(Shape, Rect.{ 2, 3 });

    same_tree(shape);

    scalar := variant(Scalar, "text");

    same_tree(scalar);

    scalar = variant(Scalar, Color.GREEN);
    same_tree(scalar);

    scalar = variant(Scalar, cast(s64) 12);
    same_tree(scalar);

    counts: Table(string, s32);

    table_set(*counts, "one", 1);
    table_set(*counts, "tw\"o", 2);
    same_tree(counts);
    deinit(*counts);

    notes: Notes;

    same_tree(notes);

    notes.tags = .["a", "b"];
    notes.flags = .A | .C;
    notes.odd_name = 4;
    notes.price = 1250;
    notes.extras = json_array();
    json_push(*notes.extras, json_int(5));
    json_push(*notes.extras, json_string("six \xff"));
    same_tree(notes);
    free(*notes.extras, Json_Decoded);

    // Json_Value inside a tree is copied.
    holder, _ := from_json(Json_Value, "{\"k\":[1,{\"z\":\"v\"}],\"n\":null}");
    copied := to_json_value(holder);

    free(*holder, Json_Decoded);
    check(to_json(copied,, temp) == "{\"k\":[1,{\"z\":\"v\"}],\"n\":null}", "a Json_Value is copied into the tree");
    free(*copied, Json_Decoded);

    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}
