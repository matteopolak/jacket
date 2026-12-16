// A unit with no imports: constants, a struct, an enum, a global and procedures.
#scope_export

LIMIT :: 64;
RATIO :: 0.75;
GREETING :: "hello";
ENABLED :: true;

Color :: enum u8 {
    RED;
    GREEN;
    BLUE;
}

Point :: struct {
    x: float;
    y: float;
    tag: Color;
}

Table :: struct {
    Entry :: struct {
        key: s64;
        value: float;
    }

    entries: [4] Entry;
    count: s64;
}

origin: Point;
counter: s64 = 7;

add :: (a: s64, b: s64) -> s64 {
    return a + b;
}

length :: (p: Point) -> float {
    return p.x * p.x + p.y * p.y;
}

first :: (t: *Table) -> *Table.Entry {
    return *t.entries[0];
}

twice :: (x: $T) -> T {
    return x + x;
}

alias :: add;

broken :: missing_name + 1;
