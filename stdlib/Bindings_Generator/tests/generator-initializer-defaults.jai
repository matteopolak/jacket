// test: only(.LINUX,.MACOS)
// With `member_defaults_from_initializer_macros`, the members of a record take the values of the macro a header
// writes for its initializer: a nested record takes its own macro's values, and members the macro leaves zero stay
// without a default. The macros are not bound.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-initializer-defaults.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.member_defaults_from_initializer_macros = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "count: s32 = cast(s32) (7);"), "a member takes the value of the initializer");
    assert(contains(text, "name: Inner = .{null, 99}"), "a record member takes its own record's values");
    assert(contains(text, "mode: Mode = ") && contains(text, "Fast"), "an enum member takes the enumerator");
    assert(contains(text, "tiny: Tiny = .{null, cast(u8) (5)}"), "an unsigned value in a record is written as its member's type");
    assert(contains(text, "holder: Holder = .{Tiny.{null, cast(u8) (5)}}"), "so is one in a record nested in the default");
    assert(!contains(text, "scale: float64 ="), "a zero is no default");
    assert(!contains(text, "user: *void ="), "NULL is no default");
    assert(!contains(text, "a: s32 ="), "a record without a macro has no defaults");
    assert(!contains(text, "CONFIG_INIT ::"), "the initializer macro is not bound");
}

// Ours: generator output for initializer defaults
//= exit 0
