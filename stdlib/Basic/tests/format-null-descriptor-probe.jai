// test: should_fail("a null type descriptor has no type name")
// An explicit null type descriptor is invalid and faults when printed.
// Keep descriptor validation; this is distinct from a default Type value.
#import "Basic";

main :: () {
    builder: String_Builder;

    defer free_buffers(*builder);
    print_type_to_builder(*builder, null);
    print("%\n", builder_to_string(*builder,, temp));
    print("%\n", type_to_string(null));
}

// Ours: how jaic faults on invalid arguments at run time
//= stdout
//= stderr
