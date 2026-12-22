// test: only(.LINUX,.MACOS)
// A header that specializes a template of a system header, as it would `std::hash`, brings in nothing of the system header.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-reopened-namespace.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++17", "-isystem", tprint("%driven/system-namespace", #filepath));
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    messages: String_Builder;

    defer free_buffers(*messages);
    new_context := context;
    new_context.logger = record;
    new_context.logger_data = *messages;
    builder: String_Builder;

    push_context new_context {
        builder = B.generate_bindings(options);
    }

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Handle :: struct"), "the header's own record");
    assert(!contains(text, "is_plain") && !contains(text, "constant"), "the system header's templates");
    logged := builder_to_string(*messages);

    defer free(logged);
    assert(!logged, "the generator complained: %", logged);
}

record :: (message: string, data: *void, info: Log_Info) {
    append(cast(*String_Builder) data, message);
}

// Ours: generator output for a header that reopens a system namespace
//= exit 0
