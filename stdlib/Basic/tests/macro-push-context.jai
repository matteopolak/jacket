#import "Basic";

#add_context scope_marker: s64 = 7;

push_copy :: () #expand {
    copied := context;
    `push_context,defer_pop copied;
}

main :: () {
    context.scope_marker = 55;

    {
        push_copy();
        assert(context.scope_marker == 55);
        context.scope_marker = 91;
        assert(context.scope_marker == 91);
    }

    assert(context.scope_marker == 55);
    print("ok\n");
}

// Cites: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 2:25:05]
//= stdout
//| ok
//= stderr
