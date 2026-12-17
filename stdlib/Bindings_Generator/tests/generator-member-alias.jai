// test: only(.LINUX,.MACOS)
// A macro naming a member of a record through another one is a member of the record laid over it, so C code's `act.act_handler` works.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-member-alias.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "#overlay (action_u.handler) act_handler: "), "a member of a union is laid over it");
    assert(contains(text, "#overlay (action_u.detailed) act_detailed: "), "each macro is its own member");
    assert(contains(text, "#overlay (stamp.nanos) times_nanos: s64;"), "a member of a nested record keeps its type");
    assert(contains(text, "#assert(offset_of(times, \"times_nanos\") == 16);"), "the alias is checked at the offset of the member it names");
    assert(contains(text, "#assert(offset_of(action, \"act_handler\") == 0);"), "the alias of a union member is at the union");
    assert(contains(text, "#overlay (conf_u.buffer) conf_buffer: *u8 #align 4;"), "in a packed record the alias is as aligned as the record");
    assert(contains(text, "#overlay (mtim) mtime: timestamp;"), "the seconds of a timestamp name the timestamp");
    assert(contains(text, "#assert(offset_of(file_info, \"mtime\") == 8);"), "the timestamp alias is checked at the timestamp");
    assert(!contains(text, "#overlay (mtim.tv_sec)"), "no alias is left over the seconds alone");
    assert(contains(text, "#overlay (born.tv_sec) born_time: s32;"), "the seconds of an unnamed timestamp stay the seconds");
    assert(!contains(text, "#overlay (taken_u.whole) whole"), "a member of that name is kept");
    assert(!contains(text, "unknown_member"), "a path that names no member is not an alias");
    assert(!contains(text, "unknown_record"), "a path from no member is not an alias");
}

// Ours: generator output for member alias
//= exit 0
