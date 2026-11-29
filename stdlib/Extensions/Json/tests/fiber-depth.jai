// test: skip_on(.WASM, reason = "Extensions/Io needs fibers, which wasm cannot run (no stack switching)")

// A document nested to the default `max_depth` reads, copies and frees inside a fiber on its
// default stack, also in a build without optimizations. Reading a Json_Value recurses once per
// level, so a bloated frame there overflows the stack.
//
//     jaic stdlib/Extensions/Json/tests/fiber-depth.jai -interp

#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Json";
    #import "Extensions/Testing";
    Io :: #import "Extensions/Io";

    nested :: (open: string, close: string, levels: s64) -> string {
        b: String_Builder;
        for 1..levels append(*b, open);

        append(*b, "1");
        for 1..levels append(*b, close);

        return builder_to_string(*b);
    }

    Outcome :: struct {
        array_ok: bool;
        object_ok: bool;
        too_deep_rejected: bool;
    }

    outcome: Outcome;

    // Reads arrays and objects 255 levels deep (a scalar fills the 256th) and one level past the
    // limit, which is refused.
    read_in_fiber :: () {
        array_text := nested("[", "]", 255);

        defer free(array_text);

        array, array_error := from_json(Json_Value, array_text);

        outcome.array_ok = array_error.kind == .NONE && array.kind == .ARRAY;
        free_json(*array);

        object_text := nested("{\"a\":", "}", 255);

        defer free(object_text);

        object, object_error := from_json(Json_Value, object_text);

        outcome.object_ok = object_error.kind == .NONE && object.kind == .OBJECT;
        free_json(*object);

        deep_text := nested("[", "]", 300);

        defer free(deep_text);

        deep, deep_error := from_json(Json_Value, deep_text);

        outcome.too_deep_rejected = deep_error.kind == .LIMIT;
        free_json(*deep);
        free_json(*deep_error);
    }

    default_depth_in_a_fiber :: (t: *Test) {
        Io.io_run(read_in_fiber);

        expect(outcome.array_ok);
        expect(outcome.object_ok);
        expect(outcome.too_deep_rejected);
    } @test
}
