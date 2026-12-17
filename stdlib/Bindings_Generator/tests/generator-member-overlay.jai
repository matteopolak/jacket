// test: only(.LINUX,.MACOS)
// A listed member is added to the record next to the member it lies over, as an overlay of the same bytes.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";
Overlays :: #import "Extensions/Member_Overlays";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-member-overlay.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;

    array_add(*Overlays.member_overlays, .{ record = "overlapped", member = "whole", type = "u64", over = "low" });
    array_add(*Overlays.member_overlays, .{ record = "small", member = "pair", type = "s16", over = "a" });
    defer Overlays.clear_member_overlays();

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "#overlay (low) whole: u64"), "the member is laid over the one it names, inside the anonymous struct that holds it");
    assert(contains(text, "#overlay (a) pair: s16"), "a member of a plain record is added to it");
}

// Ours: generator output for member overlay
//= exit 0
