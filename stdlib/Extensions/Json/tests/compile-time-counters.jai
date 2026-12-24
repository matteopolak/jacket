// A text parsed at compile time leaves the counters of `index_stats` alone, so it changes no variable a later `#run` could read.
// Ours: a rule of this library.
#import "Basic";
#import "Extensions/Json";

Values :: struct {
    items: [..] int;
}

parse_large :: () -> int {
    builder: String_Builder;

    append(*builder, "{\"items\": [1");
    for 1..400 print_to_builder(*builder, ", %", it);

    append(*builder, "]}");

    values, error := from_json(Values, builder_to_string(*builder));

    assert(error.kind == .NONE);

    return values.items.count;
}

counted :: () -> int {
    stats := index_stats();
    return stats.parsed + stats.unindexable + stats.sparse + stats.reparsed;
}

main :: () {
    assert(#run parse_large() == 401);
    assert(#run counted() == 0);

    // The program itself counts.
    parse_large();
    assert(counted() > 0);
}

//= exit 0
