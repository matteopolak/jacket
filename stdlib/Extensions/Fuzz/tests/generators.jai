// Fuzz generators are deterministic per seed, honour the length bound, and reach edge values.
#import "Basic";
#import "Extensions/Fuzz";

Color :: enum u8 {
    RED;
    GREEN;
    BLUE;
}

Pair :: struct {
    id: s32;
    name: string;
    color: Color;
    weights: [3] float;
}

main :: () {
    r: Rng;

    rng_seed(*r, 7);
    first := gen(*r, s64);

    case_end(*r);
    rng_seed(*r, 7);
    assert(gen(*r, s64) == first);

    r.max_len = 8;
    saw_empty := false;
    saw_invalid_utf8 := false;
    saw_minimum := false;
    saw_maximum := false;
    saw_invalid_enum := false;
    saw_nan := false;

    for seed: 1..4000 {
        rng_seed(*r, cast(u64) seed);
        text := gen(*r, string);

        assert(text.count <= 8 * 4);
        if text.count == 0 saw_empty = true;
        if text.count > 0 && text[0] >= 0xF8 saw_invalid_utf8 = true;

        number := gen(*r, s8);
        if number == -128 saw_minimum = true;
        if number == 127 saw_maximum = true;

        pair := gen(*r, Pair);
        if cast(s64) pair.color > 2 saw_invalid_enum = true;
        for pair.weights if it != it saw_nan = true;

        view := gen(*r, [] u16);

        assert(view.count <= 8);
        case_end(*r);
    }

    assert(saw_empty && saw_invalid_utf8 && saw_minimum && saw_maximum && saw_invalid_enum && saw_nan);

    // The bound holds when it is shorter than the usual short lengths, as a minimizer makes it.
    for bound: 0..2 {
        r.max_len = bound;

        for seed: 1..200 {
            rng_seed(*r, cast(u64) seed);
            assert(gen(*r, [] u16).count <= bound);
            case_end(*r);
        }
    }

    r.max_len = 8;

    // Pointers are filled only when the target allows them, and then are never null by default.
    rng_seed(*r, 3);
    assert(gen(*r, *s64) == null);
    r.pointers = true;
    pointer := gen(*r, *s64);

    assert(pointer != null);
    case_end(*r);

    // Input mode reads choices from bytes; past the end every choice is zero.
    bytes: [4] u8 = .[1, 2, 3, 4];
    input: Rng;
    input.from_input = true;
    input.data = bytes.data;
    input.size = 4;
    assert(take(*input, 2) == 0x0201 && take(*input, 8) == 0x0403);
    assert(below(*input, 10) == 0 && gen(*input, s32) == 0);

    assert(can_fill(type_info(Pair)) && !can_fill(type_info(Any)));
    assert(has_pointer(type_info(*s64)) && !has_pointer(type_info(Pair)));
    check_unions();
    print("ok\n");
}

Text_Or_Words :: union {
    text: string;
    words: [2] u64;
}

Tag :: enum u8 {
    NUMBER :: 3;
    TEXT;
}

Tagged :: union kind: Tag {
    .NUMBER,, number: s64;
    .TEXT,, text: string;
}

// A union holds one of its members, whole: a string in it is never made of another member's bytes.
check_unions :: () {
    r: Rng;
    r.max_len = 8;
    strings := 0;
    numbers := 0;

    for seed: 1..400 {
        rng_seed(*r, cast(u64) seed);
        value := gen(*r, Text_Or_Words);
        // Either the string, or two words that are no string: a null pointer or a count no string has.
        if value.text.count >= 0 && value.text.count <= 8 * 4 && value.text.data strings += 1;

        tagged := gen(*r, Tagged);
        if tagged.kind == .TEXT assert(tagged.text.count >= 0 && tagged.text.count <= 8 * 4);
        else {
            assert(tagged.kind == .NUMBER);
            numbers += 1;
        }

        case_end(*r);
    }

    assert(strings > 50 && numbers > 50);
}

//= stdout
//| ok
