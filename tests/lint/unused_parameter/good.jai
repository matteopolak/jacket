#import "Basic";

// Taken as a value: the signature is fixed by its caller.
on_event :: (code: int, data: *void) {
    print("event %\n", code);
}

// Marked as deliberately unused.
draw :: (x: int, _y: int) {
    print("%\n", x);
}

// Overloads share a shape.
describe :: (value: int, width: int) {
    print("% (%)\n", value, width);
}

describe :: (value: string, width: int) {
    print("%\n", value);
}

// The argument settles `T`.
size_of_value :: (value: $T) -> s64 {
    return size_of(T);
}

// A stub.
later :: (count: int) {}

// Platform variants behind `#if` share one signature.
#if OS == .WINDOWS {
    kill_timer :: (window: int) {
        print("windows\n");
    }
} else {
    kill_timer :: (window: int) {
        print("elsewhere\n");
    }
}

// A variant whose twin lives in another file, which this build does not load but this file names.
#if false {
    #load "backend_other.jai";
}

backend_step :: (count: int, scale: int) -> int {
    return count;
}

// A nested helper whose twin, in the other file's version of this procedure, uses `row`.
fill_slots :: (slots: int) -> int {
    slot_index :: (row: int, col: int) -> int {
        return col;
    }

    return slot_index(1, slots);
}

// The members `using` brings in are uses of the parameter.
Lexer :: struct {
    text: string;
    cursor: int;
}

peek :: (using lexer: *Lexer) -> u8 {
    return text[cursor];
}

skip :: (using lexer: *Lexer) {
    cursor += 1;
}

length :: (using lexer: Lexer) -> int {
    return text.count;
}

position :: (using,only(cursor) lexer: *Lexer) -> int {
    return cursor;
}

main :: () {
    lexer := Lexer.{ "ab", 0 };

    print("%\n", peek(*lexer));
    skip(*lexer);
    print("%\n", length(lexer));
    print("%\n", position(*lexer));
    print("%\n", fill_slots(3));
    kill_timer(1);
    print("%\n", backend_step(1, 2));
    handler := on_event;

    handler(1, null);
    draw(1, 2);
    describe(1, 4);
    describe("x", 4);
    later(3);
    print("%\n", size_of_value(1.0));
}
