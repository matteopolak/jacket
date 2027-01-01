// Ours: an escape in a note's string means what it means in a string literal.
Reflect :: #import "Extensions/Reflect";
#import "Basic";

#scope_file

Holder :: struct {
    text: string; @Positional
}

// `written` is the string literal's source, quotes and all; `literal` is what the compiler made of it.
same_as_literal :: (written: string, literal: string, loc := #caller_location) {
    reading := Reflect.read_note(.[tprint("Holder(%)", written)], Holder,, temp);

    if reading.problems.count || reading.value.text != literal {
        print("%: % read as `%`\n", loc.line_number, written, reading.value.text);
        for reading.problems print("  %\n", it.message);
        assert(false);
    }
}

#scope_export

note_escapes :: () {
    same_as_literal("\"a\\nb\\tc\\rd\\0e\"", "a\nb\tc\rd\0e");
    same_as_literal("\"\\e\\a\\b\\f\\v\\%\"", "\e\a\b\f\v\%");
    same_as_literal("\"\\\\ \\\" \\'\"", "\\ \" \'");
    same_as_literal("\"\\x41\\xff\\u00e9\\U0001F600\\d065\"", "\x41\xff\u00e9\U0001F600\d065");

    for string.["\"\\q\"", "\"\\x4\"", "\"\\u12\"", "\"\\U1\"", "\"\\d999\"", "\"\\ud800\""] {
        reading := Reflect.read_note(.[tprint("Holder(%)", it)], Holder,, temp);
        assert(reading.problems.count == 1);
    }
} @test
