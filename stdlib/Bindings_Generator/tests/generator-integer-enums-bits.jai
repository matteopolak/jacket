// test: only(.LINUX,.MACOS)
// With `infer_integer_enums`, an integer typedef `XFlags` next to a C enum `XFlagBits` of the same size is that enum,
// written as `enum_flags`, so a member or parameter of the typedef's type takes the bits by name. A typedef with no
// such enum, or of another size, stays an integer.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-integer-enums-bits.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.infer_integer_enums = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "FbQueueFlagBits :: enum_flags u32 {"), "the bits are flags");
    assert(contains(text, "FbQueueFlags :: FbQueueFlagBits;"), "the typedef is that enum");
    assert(contains(text, "queues: FbQueueFlags") && contains(text, "first: FbQueueFlagBits"), "members of either name take it");
    assert(contains(text, "FbSeverityFlagsEXT :: FbSeverityFlagBitsEXT;"), "a vendor suffix follows both names");
    assert(contains(text, "severity: FbSeverityFlagsEXT"), "members of the suffixed typedef take the enum");
    assert(contains(text, "FbOrphanFlags :: FbFlags;"), "a typedef with no bits stays an integer");
    assert(contains(text, "FbWideFlags :: u64;") && contains(text, "FbWideFlagBits :: enum u32 {"), "a typedef of another size stays an integer");
}

// Ours: generator output for integer enums bits
//= exit 0
