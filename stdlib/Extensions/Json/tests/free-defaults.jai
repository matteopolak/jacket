// Releasing a value frees what the decoder allocated and never a default the text left out.
#import "Basic";
#import "Extensions/Json";
#import "Extensions/Testing";

Inner :: struct {
    name := "guest"; @Json(default)
    number: s32; @Json(default)
}

Names :: struct {
    names: [2] string = .["x", "y"]; @Json(default)
}

Grid :: struct {
    grid: [2][2] string = .[.["a", "b"], .["c", "d"]]; @Json(default)
}

People :: struct {
    people: [2] Inner = .[.{ name = "q" }, .{ name = "r" }]; @Json(default)
    number: s32; @Json(default)
}

Holder :: struct {
    inner := Inner.{ name = "zed" }; @Json(default)
    number: s32; @Json(default)
}

Deep :: struct {
    holder := Holder.{ inner = .{ name = "deep" } }; @Json(default)
    number: s32; @Json(default)
}

// Decodes, releases, and checks the message and that the defaults are back. The runner's allocator reports a bad free or a leak.
round :: ($T: Type, text: string, message := "", options := Json_Options.{}) {
    value, error := from_json(T, text, options);

    expect_equal(error.message, message, text);
    free_json(*value);

    fresh: T;

    expect_equal(value, fresh, text);
}

fixed_arrays :: () {
    round(Names, "{}");
    round(Names, "{\"names\":[\"k\",\"l\"]}");
    round(Names, "{\"names\":[\"k\",5]}", "invalid type: expected a string, found a number");
    round(Grid, "{}");
    round(Grid, "{\"grid\":[[\"k\",\"l\"],[\"m\",\"n\"]]}");
    round(Grid, "{\"grid\":[[\"k\",\"l\"],[\"m\",5]]}", "invalid type: expected a string, found a number");
    round(People, "{}");
    round(People, "{\"people\":[{},{\"name\":\"k\"}]}");
    round(People, "{\"people\":[{\"name\":\"k\"},5]}", "invalid type: expected an object, found a number");
} @Test

nested_structs :: () {
    round(Holder, "{\"inner\":{}}");
    round(Holder, "{\"inner\":{\"name\":\"k\"}}");
    round(Deep, "{\"holder\":{\"inner\":{\"name\":\"k\"}}}");
} @Test

// The field that fails comes after one that kept its default.
later_failures :: () {
    message := "invalid type: expected an integer, found a string";

    round(Holder, "{\"inner\":{}, \"number\":\"x\"}", message);
    round(People, "{\"people\":[{},{\"name\":\"k\"}], \"number\":\"x\"}", message);
    round(Deep, "{\"holder\":{\"inner\":{}}, \"number\":\"x\"}", message);
    round(Deep, "{\"holder\":{\"inner\":{\"name\":\"k\"}, \"number\":\"x\"}}", message);
} @Test

repeated_keys :: () {
    round(Holder, "{\"inner\":{}, \"inner\":{\"name\":\"k\"}, \"inner\":{}}", options = .{ duplicate_keys = .LAST });
    round(People, "{\"people\":[{},{\"name\":\"k\"}], \"people\":[{\"name\":\"l\"},{}]}", options = .{ duplicate_keys = .LAST });
} @Test
