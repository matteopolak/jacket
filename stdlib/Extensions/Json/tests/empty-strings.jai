// Empty strings and keys own no memory, so building and freeing a tree leaves nothing allocated.
#scope_file
#import "Basic";
#import "Extensions/Testing";
Json :: #import "Extensions/Json";

#scope_export

empty_strings_and_keys_do_not_allocate :: () {
    tally: Tally;

    {
        push_allocator(tally_proc, *tally);

        object := Json.json_object();

        Json.set(*object, "", Json.json_string(""));
        Json.set(*object, "name", Json.json_string(""));
        list := Json.json_array();

        Json.push(*list, Json.json_string(""));
        Json.set(*object, "list", list);
        Json.free_json(*object);
    }

    // Nothing was left: no stray allocation for the empty strings and keys.
    expect_equal(tally.outstanding, 0);
} @test
