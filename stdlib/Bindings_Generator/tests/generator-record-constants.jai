// test: only(.LINUX,.MACOS)
// A constant of a record type keeps its value, with the members the header names, arrays, and another constant as value.
#import "Basic";
#import "String";
#import "Bindings_Generator";

main :: () {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-record-constants.hpp", #filepath));
    for argument: string.["-x", "c++"] array_add(*options.extra_clang_arguments, argument);

    options.add_generator_command = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.log_stripped_declarations = false;
    builder, success := generate_bindings(options);

    assert(success && !builder.failed);
    text := builder_to_string(*builder);

    print("%\n", text);
    assert(contains(text, "CLSID_Compiler: CLSID : .{1944202643, 59086, 18419, .[181, 191, 240, 102, 79, 57, 193, 176]};"));
    assert(contains(text, "CLSID_Newest: GUID : CLSID_Compiler;"));
    assert(contains(text, "Opaque: Color : .{blue = 7, _context = (1 + 2)};"));
    assert(contains(text, "Thin: Border : .{Color.{1, 2, 3, 4}, 0.5, .[6, 8, 0, 0]};"));
}

// Ours: generator output for constants of record types
//= exit 0
