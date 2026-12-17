// test: only(.LINUX,.MACOS)
// A listed member that cannot be laid over its target stops generation instead of being skipped.
#import "Basic";
B :: #import "Bindings_Generator";

generates :: (record: string, member: string, type: string, over: string) -> bool {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-member-overlay.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;

    array_add(*options.member_overlays, .{ record = record, member = member, type = type, over = over });
    defer array_free(options.member_overlays);

    builder, ok := B.generate_bindings(options);

    free_buffers(*builder);

    return ok;
}

main :: () {
    assert(generates("small", "pair", "u16", "a"), "a member that fits is added");
    assert(generates("overlapped", "whole", "u64", "low"), "a member over a half of a union fits the struct that holds it");
    assert(!generates("missing", "pair", "u16", "a"), "a record that does not exist is an error");
    assert(!generates("small", "pair", "u16", "missing"), "a member that does not exist is an error");
    assert(!generates("small", "a", "u16", "b"), "a member that already exists is an error");
    assert(!generates("small", "pair", "u32", "a"), "a type that reaches past the record is an error");
    assert(!generates("small", "pair", "u16", "b"), "a type that reaches past the end from the target's offset is an error");
    assert(!generates("overlapped", "whole", "u64", "high"), "a type that reaches past the end of the struct that holds the target is an error");
    assert(!generates("small", "pair", "float32", "a"), "a type that is not an integer is an error");
}

// Ours: generator output for member overlay rejects
//= exit 0
