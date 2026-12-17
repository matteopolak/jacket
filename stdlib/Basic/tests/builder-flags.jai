// A builder's `flags` report `.INITIALIZED` from its first use to the moment its buffers are freed.
#import "Basic";

is_initialized :: (builder: *String_Builder) -> bool {
    if builder.flags & .INITIALIZED return true;
    return false;
}

main :: () {
    builder: String_Builder;

    assert(!is_initialized(*builder));

    append(*builder, "x");
    assert(is_initialized(*builder));
    assert(builder.initialized);

    free_buffers(*builder);
    assert(!is_initialized(*builder));
    assert(!builder.initialized);

    init_string_builder(*builder);
    assert(is_initialized(*builder));
    free_buffers(*builder);

    print_to_builder(*builder, "%", 1);
    text := builder_to_string(*builder);

    defer free(text);
    assert(text == "1");
    assert(is_initialized(*builder));
    free_buffers(*builder);
    assert(!is_initialized(*builder));
    print("ok\n");
}

// Cites: [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:07:44], [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:07:29]
//= stdout
//| ok
