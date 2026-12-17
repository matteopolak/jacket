// test: only(.LINUX,.MACOS)
// Trailing arguments the caller marks optional and that are pointers default to null; one with a required argument after it does not.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

optional_argument :: (function: *B.Declaration, argument: *B.Declaration, data: *void) -> bool {
    return argument.name == "buffer" || argument.name == "count" || argument.name == "overlapped" || argument.name == "size";
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-optional-arguments.h", #filepath));
    defer array_free(options.source_files);
    options.optional_argument = optional_argument;
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "count: *u32 = null, overlapped: *Overlapped = null)"), "trailing optional pointers take null");
    assert(contains(text, "fetch :: (buffer: *void, size: u32, count"), "an argument before a required one has no default");
    assert(contains(text, "flagged :: (overlapped: *Overlapped, flags: u32)"), "an optional argument before a required one has no default");
    assert(contains(text, "sized :: (count: *u32, size: u32)"), "an optional argument that is not a pointer has no default");
    assert(contains(text, "plain :: (buffer: *void, size: u32, overlapped: *Overlapped = null)"), "only the trailing run takes null");
}

// Ours: generator output for optional arguments
//= exit 0
