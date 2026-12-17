#import "Basic";
#import "String";

main :: () {
    index, found := last_index_of_string("jai/bin/jai/x", "jai/");

    assert(found && index == 8);

    // One result is enough for a caller that only tests the index.
    assert(last_index_of_string("a/b/c", "/") == 3);
    assert(last_index_of_string("banana", "ana") == 3);

    index, found = last_index_of_string("abc", "z");
    assert(!found && index == -1);
    index, found = last_index_of_string("abc", "");
    assert(!found && index == -1);
    print("ok\n");
}

// Cites: [@nafonso/netrix, build.jai:67]
//= stdout
//| ok
