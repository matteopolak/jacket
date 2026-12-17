// test: only(.LINUX,.MACOS)
// With `infer_integer_enums`, integer macros that follow an integer typedef at once, under a prefix whose last word the
// typedef's name holds, are the values of an enum in its place: an `enum_flags` of the typedef's integer type when they
// are bits, and a macro that combines others is a member too. The macros stay constants. Fewer than three macros, macros
// that do not follow the typedef and a prefix the name does not mention make no enum, and the last is reported.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

notes: [..] string;

capture :: (message: string, data: *void, info: Log_Info) {
    if contains(message, "note:") array_add(*notes, copy_string(message));
}

generate :: (infer: bool) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-integer-enums-adjacent.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.infer_integer_enums = infer;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);

    return builder_to_string(*builder);
}

main :: () {
    plain := generate(false);

    defer free(plain);
    assert(contains(plain, "ia_init_flags :: u32;"), "without the option the typedef stays an integer");

    text: string;

    push_context {
        context.logger = capture;
        text = generate(true);
    }

    defer free(text);
    print("%\n", text);
    assert(contains(text, "ia_init_flags :: enum_flags u32 {"), "bits that follow the typedef make it flags");
    assert(!contains(text, "ia_init_flags :: u32;"), "the typedef is not also written as an integer");
    assert(contains(text, "\n TIMER :: cast(u32) (0x1);") && contains(text, "\n IA_INIT_TIMER :: TIMER;"), "a member drops the prefix and the macro's name is an alias");
    assert(contains(text, "\n EVERYTHING :: cast(u32) ("), "a macro of macros is a member");
    assert(contains(text, "\nIA_INIT_TIMER :: 0x1;"), "the macro stays a constant");
    assert(contains(text, "flags: ia_init_flags"), "a record member takes the enum");
    assert(!contains(text, "ia_count :: enum") && contains(text, "ia_count :: s32;"), "a name that does not mention the prefix makes no enum");
    assert(!contains(text, "ia_pair :: enum"), "two macros make no enum");
    assert(!contains(text, "ia_apart :: enum"), "macros that do not follow the typedef make no enum");
    assert(notes.count == 1 && contains(notes[0], "IA_LIMIT_") && contains(notes[0], "ia_count"), "the run after `ia_count` is reported");
}

// Ours: generator output for integer enums adjacent
//= exit 0
