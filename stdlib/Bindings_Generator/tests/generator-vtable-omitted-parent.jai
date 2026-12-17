// test: only(.LINUX,.MACOS)
// An interface whose root comes from a header the output leaves out, as a COM interface's IUnknown does, gets the
// root's wrappers under the root's name. A parent written in the same output keeps its wrappers to itself: a
// derived pointer converts to it.
#import "Basic";
#import "String";
W :: #import "Bindings_Generator"(TARGET_OS = .WINDOWS);

main :: () {
    options: W.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-vtable-omitted-parent.hpp", #filepath));
    defer array_free(options.source_files);
    array_add(*options.system_include_paths, tprint("%driven/vtable-system", #filepath));
    defer array_free(options.system_include_paths);
    for argument: string.["-x", "c++", "-target", "x86_64-pc-windows-msvc"] array_add(*options.extra_clang_arguments, argument);

    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder, success := W.generate_bindings(options);

    defer free_buffers(*builder);
    assert(success && !builder.failed, "generation fails");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(!contains(text, "Root :: struct"), "the root from the system header is not written");
    assert(contains(text, "Root_Release :: inline (this: *Device)"), "an interface gets the wrappers of its left-out root");
    assert(contains(text, "Root_Release :: inline (this: *Device1)"), "so does an interface below it");
    assert(contains(text, "Device_Create :: inline (this: *Device,"), "an interface gets wrappers for its own methods");
    assert(!contains(text, "Device_Create :: inline (this: *Device1,"), "a written parent's wrappers take the derived pointer as they are");
}

// Ours: generator output for vtable omitted parent
//= exit 0
