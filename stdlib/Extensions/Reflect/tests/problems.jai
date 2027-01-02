// Ours: what is wrong with a note is said in `problems`, by field.

#scope_file

Reflect :: #import "Extensions/Reflect";
#import "Basic";
#import "String";

Scale :: enum {
    LINEAR;
    LOGARITHMIC;
}

Sides :: enum_flags {
    LEFT;
    RIGHT;
}

Point :: struct {
    x: s32; @Positional
    y: s32; @Positional
}

Slider :: struct {
    min: float; @Required @Positional
    max: float; @Required @Positional
    step: float = 0.1; @Range(0, 10)
    scale: Scale;
    sides: Sides;
    names: [] string;
    label: string; @Example("Volume")
    ticks: u8;
    offset: s8;
    at: Point;
    loud: bool; @Excludes("quiet")
    quiet: bool;
    unit: string; @Needs("label") @OneOf("db", "pct")
}

expect :: (note: string, message: string, loc := #caller_location) {
    reading := Reflect.read_note(.[note], Slider,, temp);

    for reading.problems if it.message == message return;

    print("%: `%` gave:\n", loc.line_number, note);
    for reading.problems print("  %\n", it.message);

    assert(false);
}

#scope_export

note_problems :: () {
    expect("Slider(0, 1, stp=0.5)", "unknown field `stp`, did you mean `step`?");
    expect("Slider(0, 1, colour=3)", "unknown field `colour`; the fields are min, max, step, scale, sides, names, label, ticks, offset, at, loud, quiet, unit");
    expect("Slider(0)", "`max` is missing");
    expect("Slider(0, 1, 2)", "unknown field `2`; the fields are min, max, step, scale, sides, names, label, ticks, offset, at, loud, quiet, unit");
    expect("Slider(0, max=1, 2)", "`2`: a value without a name cannot follow a named argument");
    expect("Slider(0, 1, max=2)", "`max` is given twice");
    expect("Slider(0, 1, ticks=256)", "`256` does not fit `ticks`, a 8-bit unsigned integer");
    expect("Slider(0, 1, ticks=-1)", "`-1` does not fit `ticks`, a 8-bit unsigned integer");
    expect("Slider(0, 1, offset=128)", "`128` does not fit `offset`, a 8-bit signed integer");
    expect("Slider(0, 1, ticks=1.5)", "`ticks` takes a whole number, not `1.5`");
    expect("Slider(zero, 1)", "`min` takes a number, not `zero`");
    expect("Slider(\"0\", 1)", "`min` is not a string, write it without quotes");
    expect("Slider(0, 1, label=Volume)", "`label` is a string, write `\"Volume\"`");
    expect("Slider(0, 1, label=\"\\q\")", "`label` in `\"\\q\"`: unknown string escape");
    expect("Slider(0, 1, label)", "`label` needs a value, write `label=\"Volume\"`");
    expect("Slider(0, 1, ticks)", "`ticks` needs a value, write `ticks=…`");
    expect("Slider(0, 1, scale=LOGARITMIC)", "unknown value `LOGARITMIC` for `scale`, did you mean `LOGARITHMIC`?");
    expect("Slider(0, 1, scale=.LINEAR)", "`.LINEAR` is written without the dot, as `LINEAR`");
    expect("Slider(0, 1, sides=LEFT)", "`sides` is a list, write `sides(LEFT)`");
    expect("Slider(0, 1, at(1, z=2))", "in `at(...)`: unknown field `z`; the fields are x, y");
    expect("Slider(0, 1, step(2))", "`step` takes one value, write `step=0`");
    expect("Slider(0, 1, step=11)", "`step` is 0 to 10, not `11`");
    expect("Slider(0, 1, unit=\"db\")", "`unit` needs `label`");
    expect("Slider(0, 1, label=\"a\", unit=\"hz\")", "`unit` is one of db, pct, not `hz`");
    expect("Slider(0, 1, loud, quiet)", "`loud` cannot be given with `quiet`");
    expect("Slider(0, 1", "a `(` is not closed");
    expect("Slider=1", "`@Slider=1` is written `@Slider` or `@Slider(...)`");
    expect("Slider(0,, 1)", "an argument is missing before `,`");
    expect("Slider(0 1)", "expected `,` or `)` before `1)`");

    twice := Reflect.read_note(.["Slider(0,1)", "slider(0,2)"], Slider,, temp);

    assert(twice.problems.count == 1 && twice.problems[0].message == "the note is given twice");
} @Test

// A note one letter from the one read is named, for the caller to warn about.
note_misspelled :: () {
    reading := Reflect.read_note(.["Slidr(0, 1)", "Other"], Slider,, temp);
    assert(!reading.found && reading.similar == "Slidr");

    fine := Reflect.read_note(.["Allocator"], Slider,, temp);
    assert(!fine.similar);
} @Test

#scope_file

Tag :: struct {
    name: string; @Positional
} @Repeatable @On(NUMBERZ)

#scope_export

// What is wrong with the note struct is on every reading, as `read_note` has it.
note_struct_problems :: () {
    readings := Reflect.read_notes(.["Tag(\"a\")", "Tag(\"b\")"], Tag,, temp);

    assert(readings.count == 2);

    for readings {
        assert(it.problems.count > 0 && contains(it.problems[0].message, "NUMBERZ"));
    }

    single := Reflect.read_note(.["Tag(\"a\")"], Tag,, temp);

    assert(single.problems[0].message == readings[0].problems[0].message);
} @Test
