// test: only(.LINUX,.MACOS)
// The macro a header's include guard defines is not bound, whatever it is named; a default value set under
// an `#ifndef` later in the header is, and so is a macro with a value that an `#ifndef` of its own name opens the header for.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-include-guards.h", #filepath));
    array_add(*options.source_files, tprint("%driven/generator-include-guards-defined.h", #filepath));
    array_add(*options.source_files, tprint("%driven/generator-include-guards-valued.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "GUARDED_VALUE :: 5"), "a guarded header's macro is bound");
    assert(contains(text, "OPTIONAL_LIMIT :: 64"), "a default set under #ifndef is bound");
    assert(contains(text, "DEFINED_VALUE :: 6"), "a header guarded with #if !defined is bound");
    assert(contains(text, "MODE_MASK ::"), "a macro with a value is not a guard, though it follows an #ifndef of its name");
    assert(!contains(text, "GUARDED_5627135585666179"), "the #ifndef guard is not bound");
    assert(!contains(text, "DEFINED_GUARD_42"), "the #if !defined guard is not bound");
}

// Ours: generator output for include guards
//= exit 0
