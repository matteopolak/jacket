// test: only(.LINUX,.MACOS)
// With `infer_integer_enums`, a macro that is only the name of an enumerator, `#define AL_MONO _AL_MONO`, gives it that
// name without the leading underscores, so the enum reads `al_clock_t.AL_MONO` as well as `al_clock_t._AL_MONO`. The
// macros stay constants. A macro with another name, or with another value, is no alias.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-integer-enums-aliases.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.infer_integer_enums = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "al_clock_t :: enum u32 {"), "the typedef keeps the header's enum");
    assert(contains(text, "\n _AL_MONO :: MONO;") && contains(text, "\n AL_MONO :: MONO;"), "the enumerator reads under the macro's name");
    assert(contains(text, "\nAL_MONO :: 6;"), "the macro stays a constant");
    assert(!contains(text, "AL_ELSEWHERE :: HIDDEN"), "a macro of another name is no alias");
    assert(!contains(text, "AL_SEVEN :: SEVEN"), "nor is a macro that is no enumerator");
    assert(contains(text, "clock: al_clock_t"), "records take the enum");
}

// Ours: generator output for integer enums aliases
//= exit 0
