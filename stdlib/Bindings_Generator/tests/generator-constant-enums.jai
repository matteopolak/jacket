// test: only(.LINUX,.MACOS)
// With `typedef_enums_from_constants`, an integer typedef whose values the header declares as `static const`
// constants named for it is an enum of them: `enum_flags` when they are bits, and the constants stay.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-constant-enums.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.typedef_enums_from_constants = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Usage :: enum_flags u64 {"), "constants that are bits make flags");
    assert(contains(text, "Read ::") && contains(text, "Exec ::"), "the members lose the typedef's name");
    assert(contains(text, "Kind :: enum u32 {"), "constants that are not bits make an enum");
    assert(!contains(text, "Handle :: enum"), "a typedef with no constants is not an enum");
    assert(contains(text, "Usage_Read:"), "each constant is still declared under its C name");
}

// Ours: generator output for constant enums
//= exit 0
