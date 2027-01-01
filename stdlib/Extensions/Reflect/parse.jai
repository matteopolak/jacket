// The text of a note, as `Name` or `Name(arguments)`.

// What an [Argument] was written as.
Argument_Form :: enum u8 {
    VALUE; // `x`, `3`, `"text"`: a value without a name
    NAMED; // `name=value`
    CALL; // `name(arguments)`
}

// One argument of a note. `value` is what was written: a quoted string keeps its quotes and escapes.
Argument :: struct {
    form: Argument_Form;
    name: string; // "" for a value without a name
    value: string; // "" for a call
    arguments: [] Argument; // of a call
}

// A note taken apart.
Note :: struct {
    name: string;
    arguments: [] Argument;
}

// Takes a note's text apart, without knowing what its arguments mean. A note is `Name` or
// `Name(arguments)`; arguments are separated by commas and are values, `name=value` or
// `name(arguments)`. The names and values are slices of `text`, and the argument arrays are
// allocated with `context.allocator`. `problem` says what is wrong with text that is no note.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// note, problem := Reflect.parse_note("Skip(empty, cool=1, str=\"hello world\")");
// assert(!problem && note.name == "Skip" && note.arguments.count == 3);
// assert(note.arguments[1].name == "cool" && note.arguments[1].value == "1");
// ```
//
// - text: the note without its `@`.
parse_note :: (text: string) -> note: Note, problem: string {
    note: Note;
    at := 0;

    while at < text.count && is_name_byte(text[at]) at += 1;

    note.name = slice(text, 0, at);

    if !note.name.count return note, "a note starts with its name";
    if at == text.count return note, "";

    if text[at] != #char "(" {
        return note, tprint("`@%` is written `@%` or `@%(...)`", text, note.name, note.name);
    }

    at += 1;
    arguments, problem := parse_arguments(text, *at);

    note.arguments = arguments;

    if !problem && at != text.count problem = "nothing may follow the note's closing `)`";

    return note, problem;
}

// Whether two names of notes or arguments are the same: case and `_` are not looked at, so
// `SkipField`, `skip_field` and `skipField` name one thing.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// assert(Reflect.same_name("SkipField", "skip_field"));
// assert(!Reflect.same_name("Skip", "Skipped"));
// ```
same_name :: (a: string, b: string) -> bool {
    i, j: int;

    while true {
        while i < a.count && a[i] == #char "_" i += 1;
        while j < b.count && b[j] == #char "_" j += 1;

        if i >= a.count || j >= b.count return i >= a.count && j >= b.count;
        if lowered(a[i]) != lowered(b[j]) return false;

        i += 1;
        j += 1;
    }

    return false;
}

#scope_module

lowered :: inline (c: u8) -> u8 {
    return ifx c >= #char "A" && c <= #char "Z" then c + 32 else c;
}

is_name_byte :: inline (c: u8) -> bool {
    return (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || (c >= #char "0" && c <= #char "9") || c == #char "_" || c >= 128;
}

// The name a note starts with.
note_head :: (text: string) -> string {
    at := 0;

    while at < text.count && is_name_byte(text[at]) at += 1;

    return slice(text, 0, at);
}

#scope_file

skip_spaces :: (text: string, at: *int) {
    while at.* < text.count && (text[at.*] == #char " " || text[at.*] == #char "\t") at.* += 1;
}

// A quoted string with its quotes, or the bytes up to the next one that ends a value.
scan_value :: (text: string, at: *int) -> value: string, problem: string {
    start := at.*;

    if at.* < text.count && text[at.*] == #char "\"" {
        at.* += 1;

        while at.* < text.count && text[at.*] != #char "\"" {
            if text[at.*] == #char "\\" at.* += 1;
            at.* += 1;
        }

        if at.* >= text.count return "", "a quoted string is not closed";

        at.* += 1;
    } else {
        while at.* < text.count {
            c := text[at.*];

            if c == #char "," || c == #char "(" || c == #char ")" || c == #char "=" || c == #char "\"" || c == #char " " || c == #char "\t" break;

            at.* += 1;
        }
    }

    return slice(text, start, at.* - start), "";
}

// The arguments from `at` to the `)` that closes them, which is passed over.
parse_arguments :: (text: string, at: *int) -> [] Argument, problem: string {
    arguments: [..] Argument;

    while true {
        skip_spaces(text, at);

        if at.* >= text.count return arguments, "a `(` is not closed";

        if text[at.*] == #char ")" {
            at.* += 1;

            return arguments, "";
        }

        value, problem := scan_value(text, at);

        if problem return arguments, problem;
        if !value.count return arguments, tprint("an argument is missing before `%`", slice(text, at.*, 1));

        argument := Argument.{ value = value };

        skip_spaces(text, at);

        if at.* < text.count && (text[at.*] == #char "=" || text[at.*] == #char "(") {
            if value[0] == #char "\"" return arguments, tprint("% is a string, not a name", value);

            argument.name = value;
            argument.value = "";

            if text[at.*] == #char "=" {
                at.* += 1;
                skip_spaces(text, at);

                argument.form = .NAMED;
                argument.value, problem = scan_value(text, at);

                if problem return arguments, problem;
                if !argument.value.count return arguments, tprint("`%=` has no value", value);
            } else {
                at.* += 1;

                argument.form = .CALL;
                argument.arguments, problem = parse_arguments(text, at);

                if problem return arguments, problem;
            }

            skip_spaces(text, at);
        }

        array_add(*arguments, argument);

        if at.* >= text.count return arguments, "a `(` is not closed";

        if text[at.*] == #char "," at.* += 1;
        else if text[at.*] != #char ")" return arguments, tprint("expected `,` or `)` before `%`", slice(text, at.*, text.count - at.*));
    }

    return arguments, "";
}
