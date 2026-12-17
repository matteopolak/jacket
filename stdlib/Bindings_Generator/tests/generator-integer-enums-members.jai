// test: only(.LINUX,.MACOS)
// With `infer_integer_enums`, a member named for the first letter of its record and a word (`d_type` of `dent`) has the
// macros under the initials (`DT_*`) as its values, whether they are macros or the values of an anonymous C enum. The
// enum has the member's width and every record with that member takes it. A prefix that macros with one value share, that
// two member names stand for, or a value that does not fit the member, or macros of a header of another name leaves the member an integer.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

notes: [..] string;

capture :: (message: string, data: *void, info: Log_Info) {
    if contains(message, "note:") array_add(*notes, copy_string(message));
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-integer-enums-members.h", #filepath));
    array_add(*options.source_files, tprint("%driven/generator-integer-enums-members-flags.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.infer_integer_enums = true;

    text: string;

    push_context {
        context.logger = capture;

        builder := B.generate_bindings(options);

        defer free_buffers(*builder);
        text = builder_to_string(*builder);
    }

    defer free(text);
    print("%\n", text);
    assert(contains(text, "DT :: enum u8 {"), "the macros under the initials are an enum of the member's width");
    assert(contains(text, "\n DIR :: cast(u8) (4);") && contains(text, "\n DT_DIR :: DIR;"), "a member drops the prefix, and the macro's name is an alias");
    assert(contains(text, "d_type: DT;"), "the member takes the enum");
    assert(contains(text, "dent64 :: struct {") && contains(text, " d_type: DT #align 1;"), "so does every other record with that member");
    assert(contains(text, "TK :: enum u8 {") && contains(text, "t_kind: TK "), "an anonymous C enum takes the member's width");
    assert(contains(text, "dd_type: u8"), "a two-letter first word is no record initial");
    assert(contains(text, "p_type: u8") && !contains(text, "PT :: enum"), "macros that share a value are not an enum");
    assert(contains(text, "e_tag: s32") && contains(text, "e_type: s32;") && !contains(text, "ET :: enum"), "two member names for a prefix is nobody's");
    assert(contains(text, "q_size: u8") && !contains(text, "QS :: enum"), "a value that does not fit leaves the member an integer");
    assert(contains(text, "e_flag: s32") && !contains(text, "EF :: enum"), "macros of another header are not the values");
    assert(notes.count == 2 && contains(notes[0], "`PT_*`") && contains(notes[0], "share a value"), "macros that share a value are reported");
    assert(contains(notes[1], "`ET_*`") && contains(notes[1], "`e_tag`") && contains(notes[1], "`e_type`"), "so are the two claims");
}

// Ours: generator output for integer enums members
//= exit 0
