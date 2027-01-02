// Notes read into structs. Declare what a note takes, and no module parses a note itself.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Scale :: enum {
//     LINEAR;
//     LOGARITHMIC;
// }
//
// Slider :: struct {
//     min: float; @Required @Positional
//     max: float; @Required @Positional
//     step: float = 0.1;
//     scale: Scale = .LINEAR;
// }
//
// Settings :: struct {
//     volume: float; @Slider(0, 1, step=0.05)
// }
//
// SLIDERS :: #run Reflect.member_notes(Settings, Slider); // read while compiling
//
// main :: () {
//     volume := SLIDERS[0];
//     assert(volume.found && volume.value.max == 1 && volume.value.step == 0.05);
// }
// ```
//
// A note is `Name` or `Name(arguments)`. The arguments are separated by commas:
//
// - `value` fills the next field marked `@Positional`; no positional value follows a named one.
// - `name=value` sets a field.
// - `name` alone sets a `bool` field.
// - `name(arguments)` fills a struct, a list or an `enum_flags` field.
//
// Values are `true`, `false`, numbers, strings in quotes with the escapes of a string literal, and
// enum members by their own names. Names of notes and fields are compared without case and `_`.
//
// A note is named after its struct. Fields of the struct can carry:
// `@Required`, `@Positional`, `@Range(low, high)`, `@OneOf(values)`, `@Alias("name")`,
// `@Excludes("field")`, `@Needs("field")` and `@Example("value")`, which messages show.
// The struct itself can carry `@Note("Name")`, `@On(NUMBER, STRING)` (see [Note_Targets]) and
// `@Repeatable`.
//
// Results that need memory (lists, strings with escapes, `given`, problems) use `context.allocator`;
// read with `,, temp` to keep them in temporary storage. A string with no escape is a slice of the
// note's text.

// What a note may be written on, for `@On` on a note struct.
Note_Targets :: enum_flags u16 {
    BOOL;
    INTEGER;
    FLOAT;
    STRING;
    ENUM;
    STRUCT;
    ARRAY;
    POINTER;
    PROCEDURE;
    OTHER;
    NUMBER :: INTEGER | FLOAT;
}

// A field that takes any number and keeps it as written.
Number :: struct {
    text: string;
}

// A field that takes any single value; a quoted string is unquoted.
Literal :: struct {
    text: string;
}

// One thing wrong with a note. `field` is the note struct's field, or "" for the note as a whole.
Problem :: struct {
    field: string;
    message: string;
}

// What [read_note] found. `value` holds the field defaults where the note says nothing.
Reading :: struct(Note_Type: Type) {
    value: Note_Type;
    found: bool; // a note of this name is there
    given: [] string; // the fields the note set
    problems: [] Problem;
    similar: string; // the name of another note there that looks like this one misspelled, or ""
}

// Reads the note described by the struct `N` from `notes`, as found on a member, a struct or a
// declaration. Nothing is reported: a module words its own messages from `problems`.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Column :: struct {
//     name: string; @Positional
//     key: bool;
// }
//
// reading := Reflect.read_note(.["Column(\"user_id\", key)"], Column);
// assert(reading.found && !reading.problems.count);
// assert(reading.value.name == "user_id" && reading.value.key);
// ```
//
// - notes: note texts without their `@`.
read_note :: (notes: [] string, $N: Type) -> Reading(N) {
    SCHEMA :: #run constant_schema(cast(*Type_Info_Struct) type_info(N));
    RULES :: #run struct_rules(cast(*Type_Info_Struct) type_info(N));

    reading: Reading(N);
    info := cast(*Type_Info_Struct) type_info(N);
    given: [..] string;
    problems: [..] Problem;

    for RULES.problems add_problem(*problems, "", "%", it);

    for notes {
        head := note_head(it);

        if !same_name(head, RULES.note.name) {
            if misspells(head, RULES.note.name) reading.similar = head;

            continue;
        }

        if reading.found {
            if !RULES.repeatable add_problem(*problems, "", "the note is given twice");

            break;
        }

        reading.found = true;
        given = read_into(it, info, SCHEMA, cast(*u8) *reading.value, *problems);
    }

    reading.given = given;
    reading.problems = problems;

    return reading;
}

// Every note described by `N` in `notes`, in order, for a `@Repeatable` note struct. What is
// wrong with `N` itself is in the `problems` of each.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Alias :: struct {
//     name: string; @Positional @Required
// } @Repeatable
//
// aliases := Reflect.read_notes(.["Alias(\"a\")", "Alias(\"b\")"], Alias);
// assert(aliases.count == 2 && aliases[1].value.name == "b");
// ```
read_notes :: (notes: [] string, $N: Type) -> [] Reading(N) {
    SCHEMA :: #run constant_schema(cast(*Type_Info_Struct) type_info(N));
    RULES :: #run struct_rules(cast(*Type_Info_Struct) type_info(N));

    readings: [..] Reading(N);
    info := cast(*Type_Info_Struct) type_info(N);

    for notes {
        if !same_name(note_head(it), RULES.note.name) continue;

        reading: Reading(N);
        reading.found = true;
        problems: [..] Problem;
        // Each reading owns its problems, so each gets its own copy.
        for RULES.problems add_problem(*problems, "", "%", it);

        given := read_into(it, info, SCHEMA, cast(*u8) *reading.value, *problems);

        reading.given = given;
        reading.problems = problems;
        array_add(*readings, reading);
    }

    return readings;
}

#load "parse.jai";
#load "bind.jai";
#load "text.jai";
#load "report.jai";
#load "../../internal/lexing/escapes.jai";

#scope_module

// What a note struct's own notes say, with `note.name` filled in, and what is wrong with them.
Checked_Rules :: struct {
    using rules: Struct_Rules;
    problems: [] string;
}

// Reading the rules reads the struct as a note itself, so a caller that knows the type keeps the
// result as a constant.
struct_rules :: (info: *Type_Info_Struct) -> Checked_Rules {
    checked: Checked_Rules;

    if info.notes.count {
        problems: [..] string;
        problems.allocator = temp;
        read := rules_of(info.notes, Struct_Rules, *problems,, temp);

        checked.rules = read;
        checked.problems = problems;
    }

    if !checked.note.name checked.note.name = info.name;

    return checked;
}

// Whether `head` is one letter away from `name`, long enough for that to mean a slip.
misspells :: (head: string, name: string) -> bool {
    if name.count < 4 || !head.count || lowered(head[0]) != lowered(name[0]) return false;

    // One slip changes the length by at most one, and most notes of a program differ by more:
    // the distance takes a table the size of both names, which compile-time code feels.
    difference := letters(head) - letters(name);

    return difference >= -1 && difference <= 1 && edit_distance(head, name) == 1;
}

// Reads one note whose name has matched into the note struct at `target`.
read_into :: (text: string, info: *Type_Info_Struct, schema: Schema, target: *u8, problems: *[..] Problem) -> given: [..] string {
    note, problem := parse_note(text,, temp);

    if problem {
        add_problem(problems, "", "%", problem);
        given: [..] string;

        return given;
    }

    return bind_arguments(info, schema, target, note.arguments, problems);
}

add_problem :: (problems: *[..] Problem, field: string, message: string, args: ..Any) {
    array_add(problems, .{ field, sprint(message, ..args) });
}

#scope_file

#import "Basic";
#import "String";
