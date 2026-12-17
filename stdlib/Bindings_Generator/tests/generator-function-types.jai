// test: only(.LINUX,.MACOS)
// Function types: a parameter named like a Jai keyword gets a `_` in front, in a function type as in a
// function, and a pointer to a function type named by a typedef is that procedure type, not a pointer to it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-function-types.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "reserved_callback :: #type (_context: *void, size: s32)"), "the callback type's parameter is renamed");
    assert(contains(text, "takes_reserved :: (callback: reserved_callback, _context: *void)"), "the function's parameter is renamed");
    assert(contains(text, "takes_named :: (callback: named_callback)"), "a pointer to a named function type is the procedure type");
}

// Ours: generator output for function types
//= exit 0
