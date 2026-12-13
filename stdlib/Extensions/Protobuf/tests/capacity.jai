// A decoded repeated field holds exactly its occurrences: the decoder counts them before the first
// one is added, so small lists don't get the default capacity of eight.
#scope_file
#import "Basic";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; message Item { string name=1; } message List { repeated Item items=1; repeated string names=2; repeated int64 numbers=3; uint32 tail=4; repeated Item far=300; }");

#scope_export

repeated_fields_get_exact_capacity :: () {
    bytes: [] u8;

    {
        push_allocator(temp);
        value: Api.List;

        array_add(*value.items, .{ name = "a" }, .{ name = "b" }, .{ name = "c" });
        array_add(*value.names, "x");
        array_add(*value.numbers, 1, 300, 70000, -1);
        value.tail = 9;

        write_error: Proto.Protobuf_Error;
        bytes, write_error = Proto.encode(value);
        require(write_error.kind == .NONE);
    }

    for borrow: bool.[false, true] {
        decoded, error := Proto.decode(Api.List, bytes, .{ borrow = borrow });

        defer Proto.free(*decoded, Proto.Protobuf_Decoded);
        print("borrow % items %/% names %/% numbers %/%\n", borrow, decoded.items.count, decoded.items.allocated, decoded.names.count, decoded.names.allocated, decoded.numbers.count, decoded.numbers.allocated);
        require(error.kind == .NONE);
        expect_equal(decoded.items.count, 3);
        expect_equal(decoded.items.allocated, 3);
        expect_equal(decoded.items[2].name, "c");
        expect_equal(decoded.names.allocated, 1);
        expect_equal(decoded.numbers.allocated, 4);
        expect_equal(decoded.numbers[3], -1);
        expect_equal(decoded.tail, 9);
    }
} @test

// Occurrences split by other fields all arrive, and merging more grows the list again.
split_occurrences_all_arrive :: () {
    // items "a", tail 9, items "b": the two items are not next to each other.
    bytes := u8.[10, 3, 10, 1, 97, 32, 9, 10, 3, 10, 1, 98];

    decoded, error := Proto.decode(Api.List, bytes);

    defer Proto.free(*decoded, Proto.Protobuf_Decoded);
    print("items %/%\n", decoded.items.count, decoded.items.allocated);
    require(error.kind == .NONE);
    expect_equal(decoded.items.count, 2);
    expect_equal(decoded.items[1].name, "b");

    more := Proto.merge(*decoded, bytes);

    print("after merge items %/%\n", decoded.items.count, decoded.items.allocated);
    require(more.kind == .NONE);
    expect_equal(decoded.items.count, 4);
    expect_equal(decoded.items[3].name, "b");
} @test

// Multi-byte tags and lengths are read whole when counting: field 300 with items of 300 bytes.
long_tags_and_lengths_are_counted :: () {
    bytes: [] u8;

    {
        push_allocator(temp);
        value: Api.List;
        long: String_Builder;

        for 1..300 append(*long, "z");

        name := builder_to_string(*long);

        for 1..5 array_add(*value.far, .{ name = name });

        write_error: Proto.Protobuf_Error;
        bytes, write_error = Proto.encode(value);
        require(write_error.kind == .NONE);
    }

    // Field 300 is the first field: its two-byte tag starts the message, and the decoder calls the
    // count with the reader just past the tag.
    reader := Proto.Reader.{ bytes = bytes, pos = 2 };
    counted := Proto.count_occurrences(*reader);

    decoded, error := Proto.decode(Api.List, bytes);

    defer Proto.free(*decoded, Proto.Protobuf_Decoded);
    print("counted % far %/%\n", counted, decoded.far.count, decoded.far.allocated);
    require(error.kind == .NONE);
    expect_equal(counted, 5);
    expect_equal(decoded.far.allocated, 5);
    expect_equal(decoded.far[4].name.count, 300);
} @test
