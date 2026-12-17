// test: only(.LINUX,.MACOS)
// With `infer_integer_enums`, an integer typedef whose name says it holds a kind of value stands for the macros under
// the prefix the name gives: `id` before `_t`, or `Flags`, is dropped and the words are written in capitals, so
// `clockid_t` has `CLOCK_*` and `NmWindowFlags` has `NM_WINDOW_*`, wherever the macros are. `clockid_t` wins `CLOCK_*`
// from `clock_t`. A prefix that two typedefs stand for is nobody's, and the group is reported. A value that does not
// fit the type is no member, and a name that only names a thing (`nm_time_t`) or has a single library word
// (`SoloFlags`) has no values.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

notes: [..] string;

capture :: (message: string, data: *void, info: Log_Info) {
    if contains(message, "note:") array_add(*notes, copy_string(message));
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-integer-enums-names.h", #filepath));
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
    assert(contains(text, "clockid_t :: enum s32 {"), "the identifier typedef is an enum");
    assert(contains(text, "\n MONOTONIC :: cast(s32) (1);") && contains(text, "\n CLOCK_MONOTONIC :: MONOTONIC;"), "a member drops the prefix and the macro's name is an alias");
    assert(contains(text, "clock_t :: s64;"), "`clock_t` is not an enum");
    assert(!contains(text, "BIG :: cast"), "a value that does not fit the type is no member");
    assert(contains(text, "\nCLOCK_BIG :: "), "such a macro stays a constant");
    assert(!contains(text, "PER_SEC :: cast"), "another prefix is not a member");
    assert(contains(text, "NmWindowFlags :: enum_flags u32 {"), "camel case words give the prefix, and bits make flags");
    assert(contains(text, "\n SHOWN :: cast(u32) (0x1);") && contains(text, "\n NM_WINDOW_SHOWN :: SHOWN;"), "a member of it");
    assert(contains(text, "clock: clockid_t") && contains(text, "window: NmWindowFlags"), "records take the enums");
    assert(contains(text, "XyThingFlags :: s32;") && contains(text, "Xy_Thing_Flag :: s32;"), "typedefs of the same prefix stay integers");
    assert(!contains(text, "XY_THING_A :: A"), "and the macros are not members");
    assert(contains(text, "nm_time_t :: s64;") && contains(text, "SoloFlags :: s32;"), "a typedef without a kind of value has none");
    assert(notes.count == 1 && contains(notes[0], "XY_THING_") && contains(notes[0], "`XyThingFlags`") && contains(notes[0], "`Xy_Thing_Flag`"), "both claims are reported");
}

// Ours: generator output for integer enums names
//= exit 0
