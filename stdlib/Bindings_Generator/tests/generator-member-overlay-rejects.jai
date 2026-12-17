// test: only(.LINUX,.MACOS)
// A listed member that cannot be laid over its target stops generation instead of being skipped.
#import "Basic";
B :: #import "Bindings_Generator";
Overlays :: #import "Extensions/Member_Overlays";

generates :: (entry: Overlays.Member_Overlay) -> bool {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-member-overlay.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;

    array_add(*Overlays.member_overlays, entry);
    defer Overlays.clear_member_overlays();

    builder, ok := B.generate_bindings(options);

    free_buffers(*builder);

    return ok;
}

main :: () {
    assert(generates(.{ record = "small", member = "pair", type = "u16", over = "a" }), "a member that fits is added");
    assert(generates(.{ record = "overlapped", member = "whole", type = "u64", over = "low" }), "a member over a half of a union fits the struct that holds it");
    assert(!generates(.{ record = "missing", member = "pair", type = "u16", over = "a" }), "a record that does not exist is an error");
    assert(!generates(.{ record = "small", member = "pair", type = "u16", over = "missing" }), "a member that does not exist is an error");
    assert(!generates(.{ record = "small", member = "a", type = "u16", over = "b" }), "a member that already exists is an error");
    assert(!generates(.{ record = "small", member = "pair", type = "u32", over = "a" }), "a type that reaches past the record is an error");
    assert(!generates(.{ record = "small", member = "pair", type = "u16", over = "b" }), "a type that reaches past the end from the target's offset is an error");
    assert(!generates(.{ record = "overlapped", member = "whole", type = "u64", over = "high" }), "a type that reaches past the end of the struct that holds the target is an error");
    assert(!generates(.{ record = "small", member = "pair", type = "float32", over = "a" }), "a type that is not an integer is an error");
}

// Ours: generator output for member overlay rejects
//= exit 0
