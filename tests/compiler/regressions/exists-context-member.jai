// `#exists` takes a member chain that starts at `context`: it asks whether the Context has the
// member, as a program does before it uses one another module may add.
#import "Basic";

#add_context added_here: int;

#if #exists(context.added_here) {
    SEEN_AT_FILE_SCOPE :: true;
} else {
    SEEN_AT_FILE_SCOPE :: false;
}

main :: () {
    assert(SEEN_AT_FILE_SCOPE);
    assert(#exists(context.allocator));
    assert(#exists(context.allocator.proc));
    assert(#exists(context.added_here));
    assert(!#exists(context.never_added));
    assert(!#exists(context.allocator.never_a_member));

    #if #exists(context.never_added) {
        context.never_added = 1;
    }
}
