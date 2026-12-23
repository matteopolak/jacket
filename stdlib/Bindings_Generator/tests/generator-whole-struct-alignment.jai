// test: only(.LINUX,.MACOS)
// A record that C aligns as a whole is passed differently on Arm from the Jai struct written for it, whose
// alignment sits on a member, so the generator names the functions that take one by value.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

warnings: String_Builder;

record :: (message: string, data: *void, info: Log_Info) {
    if contains(message, "by value") print_to_builder(*warnings, "%\n", message);
}

warnings_for :: (triple: string) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-whole-struct-alignment.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-target", triple);
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.strip_flags = 0; // Keep the functions: no library provides them.
    free_buffers(*warnings);

    new_context := context;
    new_context.logger = record;

    push_context new_context {
        builder := B.generate_bindings(options);

        free_buffers(*builder);
    }

    return builder_to_string(*warnings);
}

main :: () {
    arm64 := warnings_for("aarch64-linux-gnu");

    print("%", arm64);
    assert(contains(arm64, "take_whole") && contains(arm64, "`Whole`"), "a 16-byte aligned record on arm64");
    assert(!contains(arm64, "take_member"), "a member's alignment is written as it is");
    assert(!contains(arm64, "take_pair") && !contains(arm64, "take_words"), "no more than its members on arm64");
    assert(!contains(arm64, "take_large"), "arm64 passes a larger record by reference");
    assert(!contains(arm64, "take_holder"), "the member carries the alignment in C too");
    assert(!contains(arm64, "take_pointer") && !contains(arm64, "make_whole"), "only values that are passed");

    assert(contains(arm64, "`On_Whole` takes `Whole`"), "a callback type");
    assert(contains(arm64, "`handler` takes `Whole`"), "a callback argument");

    arm32 := warnings_for("armv7-linux-gnueabihf");

    print("%", arm32);
    assert(contains(arm32, "take_words") && contains(arm32, "`visit` takes `Words`"), "an 8-byte aligned record on arm");

    x64 := warnings_for("x86_64-linux-gnu");

    assert(x64.count == 0, "x86-64 places arguments by their size");
}

// Ours: the generator's report of records whose alignment Jai cannot state
//= exit 0
