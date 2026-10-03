// test: only(.LINUX,.MACOS)
// An Objective-C type with protocol qualifiers or type arguments, such as `id<Protocol>`, `Root<Protocol> *` and
// `List<id<Protocol>> *`, is bound as the type it qualifies.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-objc-qualified.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "objective-c");
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(!builder.failed, "the qualified types bind");
    assert(contains(text, "QualifiedHolder :: struct"), "the interface is written");
    assert(contains(text, "first :: (self: *QualifiedHolder) -> id"), "id<Protocol> is id");
    assert(contains(text, "second :: (self: *QualifiedHolder) -> *QualifiedRoot"), "Root<Protocol> * is a pointer to Root");
    assert(contains(text, "items :: (self: *QualifiedUser) -> *QualifiedList"), "List<id<Protocol>> * is a pointer to List");
}
