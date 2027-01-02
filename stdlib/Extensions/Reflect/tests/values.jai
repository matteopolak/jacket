// Ours: a note's values read into the fields of its struct.

#scope_file

Reflect :: #import "Extensions/Reflect";
#import "Basic";

Scale :: enum {
    LINEAR;
    LOGARITHMIC;
}

Sides :: enum_flags {
    LEFT;
    RIGHT;
    TOP;
}

Point :: struct {
    x: s32; @Positional
    y: s32; @Positional
}

Everything :: struct {
    flag: bool;
    byte: u8;
    signed: s16 = -3;
    wide: u64;
    ratio: float;
    precise: float64;
    text: string;
    scale: Scale;
    sides: Sides;
    names: [] string;
    sizes: [] u32;
    at: Point;
    snake_case_name: int;
    loud: bool; @Alias("verbose")
    step: float = 0.1;
} @Note("All")

read :: (note: string) -> Reflect.Reading(Everything) {
    reading := Reflect.read_note(.[note], Everything,, temp);

    for reading.problems print("%: %\n", note, it.message);

    assert(reading.found && !reading.problems.count);

    return reading;
}

#scope_export

note_values :: () {
    {
        reading := read("All");
        assert(reading.given.count == 0 && reading.value.signed == -3 && reading.value.step == 0.1);
    }

    {
        v := read("all(flag, byte=0xff, signed=-32768, wide=18446744073709551615, ratio=1, precise=-2.5e3)").value;
        assert(v.flag && v.byte == 255 && v.signed == -32768 && v.wide == 0xffff_ffff_ffff_ffff);
        assert(v.ratio == 1 && v.precise == -2500);
    }

    {
        v := read("ALL( text = \"a, b) \\\"c\\\"\" , scale=LOGARITHMIC, sides(LEFT,TOP), names(\"a\",\"b\"), sizes(1, 2, 3) )").value;
        assert(v.text == "a, b) \"c\"" && v.scale == .LOGARITHMIC && v.sides == .LEFT | .TOP);
        assert(v.names.count == 2 && v.names[1] == "b" && v.sizes.count == 3 && v.sizes[2] == 3);
    }

    {
        v := read("All(at(1, y=2), SnakeCaseName=4, verbose, flag=false)").value;
        assert(v.at.x == 1 && v.at.y == 2 && v.snake_case_name == 4 && v.loud && !v.flag);
    }

    {
        reading := Reflect.read_note(.["Allocator", "other(1)"], Everything,, temp);
        assert(!reading.found && !reading.problems.count);
    }
} @Test

Rest :: struct {
    name: string; @Positional
    words: [] string; @Positional
}

// A positional list takes the values left, in place of its default, and nothing is left behind.
note_positional_list :: () {
    Defaulted :: struct {
        words: [] u8 = .[7, 8]; @Positional
    }

    reading := Reflect.read_note(.["Rest(\"a\", \"b\", \"c\")"], Rest);

    assert(reading.value.name == "a" && reading.value.words.count == 2 && reading.value.words[1] == "c");

    free(reading.value.words.data);
    array_free(reading.given);

    numbers := Reflect.read_note(.["Defaulted(1, 2, 3)"], Defaulted,, temp);

    assert(numbers.value.words.count == 3 && numbers.value.words[0] == 1);
} @Test
