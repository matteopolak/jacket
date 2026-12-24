// Appends each of `args` to `builder` with nothing between them, written the way values print inside an array, so strings come out in quotes.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 2:38:36], [@jblow-stream-2022-09-11-compiler-ez-claps, 0:49:52], [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 2:28:37]
print_sequence_to_builder :: (builder: *String_Builder, args: ..Any) {
    style := formatter_style();

    for item: args {
        nesting: Print_Nesting;

        render_item(builder, item, true, false, style, *nesting);
        if builder.failed return;
    }
}

// Prints `length` bytes at `a` in hex, each written with `format_string`, then a newline. Handy for a quick look at a buffer.
//
// ```jai
// data := u8.[1, 171, 255];
// print_bytes(data.data, 3);
// ```
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 2:38:36], [@jblow-stream-2022-09-11-compiler-ez-claps, 0:49:10], [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:40:43]
print_bytes :: (a: *void, length: int, format_string := "% ") {
    assert(length >= 0 && (a != null || length == 0));
    bytes := cast(*u8) a;
    for index: 0..length - 1 print(format_string, formatInt(bytes[index], base = 16));
    print("\n");
}

// Copies the first `length` bytes of `input` to `s` and removes them from `input`. Returns `false`,
// changing nothing, when `input` has fewer than `length` bytes or `length` is negative.
//
// ```jai
// input := "abcdef";
// bytes: [3] u8;
// assert(consume_u8_and_length(*input, bytes.data, 3) && input == "def" && bytes[2] == #char "c");
// assert(!consume_u8_and_length(*input, bytes.data, 4));
// ```
// Sources: [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 2:00:04], [@loochio/jeng7, src/game.jai:1224], [@loochio/jeng5, src/level.jai:51]
consume_u8_and_length :: (input: *string, s: *u8, length: s64) -> bool {
    assert(input != null);
    if length < 0 || length > input.count return false;
    if length == 0 return true;

    assert(s != null);
    memcpy(s, input.data, length);

    input.* = advance(input.*, length);

    return true;
}
