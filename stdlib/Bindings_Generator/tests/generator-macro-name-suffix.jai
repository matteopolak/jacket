// test: only(.LINUX,.MACOS)
// A macro is not an include guard because its name ends in `_H` or `_INCLUDED`: the key code `KEY_H` is
// bound beside `KEY_G` and `KEY_I`. A name like that with no value but `1` is a flag of the build, as `HAVE_STRING_H`
// is, and is not.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-name-suffix.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "KEY_G ::") && contains(text, "KEY_I ::"), "the neighbours of the key are bound");
    assert(contains(text, "KEY_H :: 0x68"), "a macro whose name ends in _H is bound when nothing guards the header with it");
    assert(!contains(text, "HAVE_STRING_H") && !contains(text, "HAVE_MATH_H"), "a feature flag named like a guard is not bound");
    assert(contains(text, "PAGE_INCLUDED :: 7"), "a macro whose name ends in _INCLUDED is bound when nothing guards the header with it");
}

// Ours: generator output for macro name suffix
//= exit 0
