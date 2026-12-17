// test: only(.LINUX,.MACOS)
// A C tag first mentioned inside a record belongs to file scope: other declarations name it without the record.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-c-tag-scope.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "tag: shared_tag"), "the tag is named at file scope");
    assert(!contains(text, "holder.shared_tag"), "the tag is not qualified by the record that first mentioned it");
}

// Ours: generator output for c tag scope
//= exit 0
