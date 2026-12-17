// test: only(.LINUX,.MACOS)
// A cast in a macro applies to the value right after it, so a shift or sum that follows works on the widened value.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-cast-shift.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "LEVEL_MASK :: (cast(u64) U16_MAX) << 32"), "the cast closes before the shift");
    assert(contains(text, "WIDE_SUM :: (cast(u64) (3)) + 1"), "the cast closes before the sum");
    assert(contains(text, "PLAIN_CAST :: cast(u64) U16_MAX"), "a cast alone stays unparenthesized");
}

// Ours: generator output for cast shift
//= exit 0
