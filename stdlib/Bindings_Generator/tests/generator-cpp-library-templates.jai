// test: only(.LINUX,.MACOS)
// The templates of the C++ library are not read into the model: a header that includes them needs only what it names.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

found_pointer: bool;

// The method takes a `std::unique_ptr` by reference, of which only the name, the parameters and the size are read.
check_library_record :: (declaration: *B.Declaration, parent: *B.Declaration) -> B.Declaration_Visit_Result {
    if declaration.kind == .FUNCTION && declaration.name == "keep" {
        for declaration.type.type_of_function.arguments {
            if !it.type.pointer_to || !it.type.pointer_to.type_of_struct || it.type.pointer_to.type_of_struct.name != "unique_ptr" continue;

            record := it.type.pointer_to.type_of_struct;

            assert(record.template_type_params.count == 2);
            assert(record.declarations.count == 0, "% members of std::unique_ptr are read", record.declarations.count);
            found_pointer = true;
        }
    }

    return .RECURSE;
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-cpp-library-templates.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++20");

    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);

    options.generate_library_declarations = false;
    options.add_generator_command = false;
    options.visitor = check_library_record;
    builder, ok := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(ok, "a header that includes the C++ library's templates is read");
    assert(found_pointer);
    text := builder_to_string(*builder);

    defer free(text);
    assert(contains(text, "Button :: struct {"), text);
    assert(contains(text, "width: s32"), text);
    assert(contains(text, "id: u64"), text);
    assert(!contains(text, "std"), "nothing of the C++ library is written:\n%", text);
}

// Ours: generator output for a header that includes the C++ library's templates
//= exit 0
