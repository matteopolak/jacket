// test: only(.LINUX,.MACOS)
// With `bind_function_like_macros`, a function-like macro is an inline procedure when its body gives the types of its
// parameters: a cast, an argument of a function or of another bound macro, or an operand next to a typed constant or a
// bound macro's result. The result has the type the compiler gives a call, and a comparison is a bool. A macro whose
// types cannot all be read is left out, unless `function_like_macro_types` gives them; `function_like_macro_parameter_types`
// writes another type in place of an inferred one, and the body keeps its cast.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

generate :: (bind: bool, overrides: bool) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-function-macro-types.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.bind_function_like_macros = bind;

    if overrides {
        array_add(*options.function_like_macro_parameter_types, .["Private_Display", "*Display"]);
        array_add(*options.function_like_macro_types, .{ name = "SCREEN_OF", parameters = .["", "s32"] });
        array_add(*options.function_like_macro_types, .{ name = "CLEAR_SCREEN", parameters = .["*Screen_Info"] });
    }

    {
        array_add(*options.function_like_macro_types, .{ name = "KIND_AT", parameters = .["s32", "s32"] });
        array_add(*options.function_like_macro_types, .{ name = "PACK_LINEAR", parameters = .["s32"] });
        array_add(*options.function_like_macro_types, .{ name = "IS_LINEAR_AT", parameters = .["s32", "s32"] });
    }

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    print("%\n", text);

    return text;
}

main :: () {
    plain := generate(false, false);

    assert(!contains(plain, "MAKE_VERSION"), "function-like macros are left out by default");

    text := generate(true, false);

    assert(contains(text, "MAKE_VERSION :: inline (major: u32, minor: u32) -> u32 {\n    return cast(u32) ((major << 22) | minor);\n}"), "casts type the parameters");
    assert(contains(text, "VERSION_MAJOR :: inline (version: u32) -> u32 {"), "a cast parameter");
    assert(contains(text, "NEXT_MAJOR :: inline (version: u32, step: u32) -> u32 {\n    return cast(u32) (VERSION_MAJOR(version) + step);\n}"), "a bound macro types its argument and the operand next to its result");
    assert(contains(text, "IS_VISIBLE :: inline (flags: Flags) -> bool {\n    return (flags & FLAG_VISIBLE) != 0;\n}"), "a typed constant types its operand, and a comparison is a bool");
    assert(contains(text, "OPEN_FOR_READING :: inline (path: *u8) -> *Thing {\n    return open_thing(path, 1);\n}"), "a function types its argument");
    assert(contains(text, "DISPLAY_FD :: inline (display: Private_Display) -> s32 {\n    return display.fd;\n}"), "the result is the member's type");
    assert(contains(text, "PACK_LINEAR :: inline (shift: s32) -> s32 {\n    return cast(s32) (1 << shift);\n}"), "an enumerator is its integer value");
    assert(contains(text, "IS_LINEAR_AT :: inline (bits: s32, shift: s32) -> bool {\n    return KIND_AT(bits, shift) == 1;\n}"), "an enumerator compared with an enum");
    assert(!contains(text, "SCREEN_OF"), "an index gives no type, so the macro and the one that calls it are left out");
    assert(!contains(text, "TWICE"), "an untyped literal gives no type");
    assert(!contains(text, "CLEAR_SCREEN"), "a statement list needs its types given");

    given := generate(true, true);

    assert(contains(given, "DISPLAY_FD :: inline (display: *Display) -> s32 {\n    return (cast(Private_Display) display).fd;\n}"), "a parameter type written in place of the inferred one");
    assert(contains(given, "SCREEN_OF :: inline (display: *Display, index: s32) -> *Screen_Info {\n    return *(cast(Private_Display) display).screens[index];\n}"), "a given parameter type");
    assert(contains(given, "DEFAULT_SCREEN_OF :: inline (display: *Display) -> *Screen_Info {\n    return SCREEN_OF(display, (cast(Private_Display) display).default_screen);\n}"), "a macro that calls a bound one");
    assert(contains(given, "CLEAR_SCREEN :: inline (screen: *Screen_Info) {\n    screen.width = xx 0;\n}"), "a statement list continued over lines, with given types");
}

// Ours: generator output for function macro types
//= exit 0
