// The common verbs next to Basic's: free, error_text, and an error that owns nothing.
#scope_file
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Json";

Point :: struct {
    x: int;
    y: int;
    label: string;
}

#scope_export

free_overloads_resolve_to_the_json_ones :: () {
    point, error := from_json(Point, "{\"x\":1,\"y\":2,\"label\":\"a\"}");

    require(error.kind == .NONE);
    free(*point, Json_Decoded);
    expect_equal(point.label.count, 0);

    tree, tree_error := from_json(Json_Value, "[1,{\"a\":2}]");

    require(tree_error.kind == .NONE);
    free(*tree);
    expect(tree.kind == .NULL);

    again, again_error := from_json(Json_Value, "{\"k\":[true]}");

    require(again_error.kind == .NONE);
    free(*again, Json_Decoded);
    expect(again.kind == .NULL);

    text := to_json(Point.{ 3, 4, "b" });

    free(text);
} @test

an_error_owns_nothing :: () {
    _, error := from_json(Point, "{\"x\": }");

    expect(error.kind == .SYNTAX);
    expect(error.message.count > 0);
    expect(error_text(error).count > 0);

    _, missing := from_json(Point, "{\"x\": 1, \"y\": \"no\"}");

    expect(missing.kind == .TYPE);
    expect_equal(missing.path, "y");
} @test

scan_paths_agree :: () {
    text := "{\"x\":1,\"y\":2,\"label\":\"a\\nb\"}";

    for scan: Json_Scan.[.AUTO, .SCALAR, .VECTOR, .INDEXED] {
        point, error := from_json(Point, text, .{ scan = scan });

        require(error.kind == .NONE);
        expect_equal(point.label, "a\nb");
        free(*point, Json_Decoded);
    }
} @test
