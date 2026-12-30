// Calls `context.assertion_failed` with the formatted `message` and returns what it returns. `assert` calls this; call it
// yourself only to report a failed check of your own.
// Sources: [@tracemyers/ack, engine_logging_and_validation.jai:34], [@ostef/modules, Common/module.jai:142], [@fda0/treasure, src/baker/baker_main.jai:245]
assert_helper :: (message := "", args: ..Any, loc := #caller_location) -> bool #no_debug {
    return context.assertion_failed(loc, tprint(message, ..args));
} @Cold

#if ENABLE_ASSERT {
    // Stops the program with a message when `arg` is false. `message` can hold `%` markers filled from `args`, the same way
    // `print` does. The failure goes through `context.assertion_failed`, which prints the location and a stack trace and exits by
    // default.
    //
    // Asserts are compiled out when Basic is imported with `ENABLE_ASSERT = false`, and the arguments are not evaluated then.
    //
    // ```jai,no_run
    // count := 3;
    // assert(count > 0, "count must be positive, got %", count);
    // ```
    // Sources: [@jblow-stream-2023-07-20-compiler-situation, 1:56:37], [@jblow-2022-01-20-game-engine-programming-animation-file-format, 0:55:05], [@jblow-stream-2021-07-02-making-thing, 0:36:28]
    assert :: (arg: bool, message: string, args: ..Any, loc := #caller_location) #no_debug #expand {
        if !arg assert_helper(message, ..args, loc = loc);
    } @AssertsArgument

    // Like the first overload, with no message.
    // Sources: [@jblow-stream-2023-07-20-compiler-situation, 1:56:37], [@jblow-2022-01-20-game-engine-programming-animation-file-format, 0:55:05], [@jblow-stream-2021-07-02-making-thing, 0:36:28]
    assert :: (arg: bool, loc := #caller_location) #no_debug #expand {
        if !arg context.assertion_failed(loc, "");
    } @AssertsArgument
} else {
    // Does nothing: asserts are compiled out, and the arguments are not evaluated.
    // Sources: [@jblow-stream-2023-07-20-compiler-situation, 1:56:37], [@jblow-2022-01-20-game-engine-programming-animation-file-format, 0:55:05], [@jblow-stream-2021-07-02-making-thing, 0:36:28]
    assert :: (#discard arg: bool, #discard message := "", #discard args: ..Any, #discard loc := #caller_location) #expand {} @AssertsArgument
}

#scope_module
// Like `assert`, with a message written as it is, not formatted. What every program links (the allocators) and what most
// use (arrays) checks with this, so that a program that prints nothing is not built with the formatting code.
assert_text :: (arg: bool, message: string, loc := #caller_location) #no_debug #expand {
    #if ENABLE_ASSERT if !arg context.assertion_failed(loc, message);
} @AssertsArgument
#scope_export

// Writes the formatted text to standard output, or standard error when requested.
// Returns the number of bytes written. Formatting uses the same argument grammar
// and active print style as the string-builder interface.
//
// ```
// print("% + % = %\n", 1, 2, 1 + 2);
// ```
//
// - format_string: the text and insertion markers
// - args: the values to print, in order
// - to_standard_error: select standard error instead of standard output
// Sources: [@jblow-stream-2025-03-17-documentholio, 0:24:18], [@jblow-stream-2022-02-24-compilermas, 0:14:31], [@jblow-stream-2021-07-21-discussion-about-notes, 1:24:13]
print :: (format_string: string, args: ..Any, to_standard_error := false) -> bytes_printed: s64 {
    builder: String_Builder;
    defer free_buffers(*builder);
    if !print_to_builder(*builder, format_string, ..args) return 0;
    return write_builder(*builder, to_standard_error = to_standard_error);
} @PrintLike

// The same as `print` for a text with no insertion markers, no escaped percent (byte 31, what `\%`
// lexes to) and no values: the text is written as it is, and none of the formatting code is built
// into the program. Any other format, or one not known at compile time, takes the general `print`.
//
// ```
// print("done\n");
// ```
// Sources: [@jblow-stream-2025-03-17-documentholio, 0:24:18], [@jblow-stream-2022-02-24-compilermas, 0:14:31], [@jblow-stream-2021-07-21-discussion-about-notes, 1:24:13]
print :: ($format_string: string, to_standard_error := false) -> bytes_printed: s64 #modify {
    for 0..format_string.count - 1 {
        if format_string[it] == #char "%" || format_string[it] == 31 return false;
    }

    return true;
} {
    write_string(format_string, to_standard_error);
    return format_string.count;
}

// Tells whether `T` is an integer type, and if so whether it is signed and how many bits wide.
//
// ```jai
// is_integer, is_signed, bits := is_integer_type(s16);
// assert(is_integer && is_signed && bits == 16);
// assert(!is_integer_type(float32));
// ```
// Sources: [@kooparse/ui_builder, src/module.jai:1548], [@gmoshkin/dotfiles, jai/tmux-util.jai:1045]
is_integer_type :: ($T: Type) -> (is_integer: bool, is_signed: bool, bits: u8) {
    info := type_info(T);
    if info.type != .INTEGER return false, false, 0;
    integer := cast(*Type_Info_Integer) info;
    return true, integer.signed, cast(u8) (info.runtime_size * 8);
}

// The smaller of `a` and `b`. Works on any type with `<`.
//
// ```jai
// assert(min(3, 7) == 3);
// assert(min(2.5, -1.0) == -1.0);
// ```
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:50:42], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:04:11], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:45]
min :: (a: $T, b: T) -> T {
    if a < b return a;
    return b;
} @UseResult

// The larger of `a` and `b`. Works on any type with `>`.
//
// ```jai
// assert(max(3, 7) == 7);
// ```
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:08:11], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:12:21], [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:31:27]
max :: (a: $T, b: T) -> T {
    if a > b return a;
    return b;
} @UseResult

// The smallest of all the arguments. `T` must be a number, pointer or enum.
//
// ```jai
// assert(min(9, 4, 6, 8) == 4);
// ```
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:50:42], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:04:11], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:45]
min :: inline (a: $T, x: ..T) -> T #modify {
    return IsScalar(T), "min requires a scalar type";
} {
    result := a;
    for value: x if value < result result = value;
    return result;
} @UseResult

// The largest of all the arguments. `T` must be a number, pointer or enum.
//
// ```jai
// assert(max(9, 4, 6, 8) == 9);
// ```
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:08:11], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:12:21], [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:31:27]
max :: inline (a: $T, x: ..T) -> T #modify {
    return IsScalar(T), "max requires a scalar type";
} {
    result := a;
    for value: x if result < value result = value;
    return result;
} @UseResult

// `x` limited to the range from `a` to `b`. Bring `a` and `b` in the right order yourself: with `a > b` the result is `a`.
//
// ```jai
// assert(clamp(15, 0, 10) == 10);
// assert(clamp(-5, 0, 10) == 0);
// assert(clamp(4, 0, 10) == 4);
// ```
// Sources: [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 0:49:40], [@dinkelspiel/lavender, src/compositor/config.jai:150], [@frading/jai-2-029-nan-handling, repro_full.jai:64]
clamp :: (x: $T, a: T, b: T) -> T #modify {
    return IsScalar(T), "clamp requires a scalar type";
} {
    return min(max(x, a), b);
} @UseResult

// Exchanges the values `a` and `b` point to.
//
// ```jai
// x := 1;
// y := 2;
// swap(*x, *y);
// assert(x == 2 && y == 1);
// ```
// Sources: [@mimhufford/adventofcode, 2015/13.jai:43], [@jai-toolbox/math, module.jai:105], [@fda0/mati-engine, base_string.jai:23]
swap :: inline (a: *$T, b: *T) {
    t := a.*;
    a.* = b.*;
    b.* = t;
}

// The older name of [swap].
// Sources: [@ostef/vk-engine, Source/Renderer/shader.jai:312]
Swap :: swap #deprecated;

// The capital for an ASCII lower case letter `c`; any other byte is returned as it is, so non-ASCII text is
// not changed.
//
// ```jai
// assert(to_upper(#char "a") == #char "A");
// assert(to_upper(#char "1") == #char "1");
// ```
// Sources: [@gabrielmfern/forbear, build.jai:312], [@ivo-balbaert/the_way_to_jai, examples/19/19.2_bytes.jai:5], [@onelivesleft/jai-string, Strings/Strings.jai:1006]
to_upper :: (c: u8) -> u8 {
    if c >= #char "a" && c <= #char "z" return c - 32;
    return c;
} @UseResult

// The lower case letter for an ASCII capital `c`; any other byte is returned as it is.
//
// ```jai
// assert(to_lower(#char "Q") == #char "q");
// ```
// Sources: [@exercism/jai, exercises/shared/generator/formatting.jai:13], [@ivo-balbaert/the_way_to_jai, examples/19/19.2_bytes.jai:6], [@isomorphic-tech/fuzzy-match-jai, Fuzzy_Match/fuzzy_match.jai:240]
to_lower :: (c: u8) -> u8 {
    if c >= #char "A" && c <= #char "Z" return c + 32;
    return c;
} @UseResult

// Whether `c` is an ASCII letter. Bytes of UTF-8 text above 127 are not letters.
//
// ```jai
// assert(is_alpha(#char "x") && !is_alpha(#char "7") && !is_alpha(#char "_"));
// ```
// Sources: [@orangelightning219/jai-format, tests/tests.jai:166], [@rluba/stubborn, run.jai:181], [@giopat/kiwix-syncher, modules/config_parser/tokenizer.jai:36]
is_alpha :: (c: u8) -> bool {
    x := to_lower(c);
    return x >= #char "a" && x <= #char "z";
} @UseResult

// Whether `c` is an ASCII digit, `0` to `9`.
//
// ```jai
// assert(is_digit(#char "7") && !is_digit(#char "x"));
// ```
// Sources: [@mimhufford/adventofcode, 2022/07.jai:45], [@gabrielmfern/forbear, build.jai:303], [@socatlolmeow/toml.jai, modules/Toml/module.jai:124]
is_digit :: (c: u8) -> bool {
    return c >= #char "0" && c <= #char "9";
} @UseResult

// Whether `c` is an ASCII letter or digit, or an underscore: whether it can appear in an identifier.
//
// ```jai
// assert(is_alnum(#char "a") && is_alnum(#char "9") && is_alnum(#char "_"));
// assert(!is_alnum(#char "-"));
// ```
// Sources: [@c4llv07e/jai_projects, exhaustive_xml.jai:40], [@segcore/jai-protobuf, generator.jai:1499], [@ivo-balbaert/the_way_to_jai, examples/19/19.2_bytes.jai:10]
is_alnum :: (c: u8) -> bool {
    return is_alpha(c) || is_digit(c) || c == #char "_";
} @UseResult

// Whether `c` is white space: a space, tab, line feed, vertical tab, form feed or carriage return.
//
// ```jai
// assert(is_space(#char " ") && is_space(#char "\n") && !is_space(#char "a"));
// ```
// Sources: [@drshapeless/xml-parser, lexer.jai:87], [@gabrielmfern/count-lines, count-lines.jai:104], [@socatlolmeow/toml.jai, modules/Toml/module.jai:437]
is_space :: (c: u8) -> bool {
    return c == #char " " || (c >= #char "\t" && c <= #char "\r");
} @UseResult

// Whether `c` is a printable ASCII character, from the space to `~`.
//
// ```jai
// assert(is_print(#char "~") && !is_print(10));
// ```
// Sources: [@ostef/modules, Common/string_builder.jai:107], [@acoto87/jai-modules, strings/module.jai:37], [@smari/cavy, src/config.jai:100]
is_print :: (c: u8) -> bool {
    return c >= 32 && c <= #char "~";
}

// Removes the first `amount` bytes (one by default) from the string `s` points to. `amount` must not be
// negative or more than the length of the string, or an assert fails.
//
// ```jai
// text := "hello";
// advance(*text, 2);
// assert(text == "llo");
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 0:59:00], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:36], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:25:54]
advance :: inline (s: *string, amount: s64 = 1) {
    s.* = advance(s.*, amount);
}

// The string `s` without its first `amount` bytes (one by default), pointing into the same memory.
// `amount` must not be negative or more than the length of `s`, or an assert fails.
//
// ```jai
// assert(advance("hello", 2) == "llo");
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 0:59:00], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:36], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:25:54]
advance :: inline (s: string, amount: s64 = 1) -> string {
    assert(amount >= 0 && amount <= s.count);
    return .{ s.count - amount, s.data + amount };
}
