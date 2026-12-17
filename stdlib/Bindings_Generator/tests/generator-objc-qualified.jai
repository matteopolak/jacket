// test: only(.LINUX,.MACOS)
// An Objective-C type with protocol qualifiers or type arguments is bound as the type it qualifies: `Root<Protocol> *`
// is a pointer to Root and `List<id<Protocol>> *` a pointer to List. `id<Protocol>` is a pointer to the protocol, and `id`
// when it names two protocols.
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
    assert(contains(text, "first :: (self: *QualifiedHolder) -> *QualifiedProtocol"), "id<Protocol> is a pointer to the protocol");
    assert(contains(text, "take :: (self: *QualifiedHolder, value: *QualifiedProtocol)"), "a parameter is the same");
    assert(contains(text, "both :: (self: *QualifiedHolder) -> id"), "id<A, B> is id");
    assert(contains(text, "second :: (self: *QualifiedHolder) -> *QualifiedRoot"), "Root<Protocol> * is a pointer to Root");
    assert(contains(text, "items :: (self: *QualifiedUser) -> *QualifiedList"), "List<id<Protocol>> * is a pointer to List");
}

// Ours: generator output for objc qualified
//= exit 0
